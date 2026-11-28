use std::collections::HashSet;
use std::ops::Range;

use anyhow::{Context, Result, ensure};
use memflow::prelude::v1::{MemoryView, PartialResultExt};
use serde::Serialize;

use super::ExecutableSegment;

// The supported x86-64 factory saves its arguments, loads the list head into
// RBX with a RIP-relative MOV, and tests it for null. Match from function entry.
const HEAD_LOAD_PREFIX: &[u8] = b"\x55\x48\x89\xe5\x41\x55\x49\x89\xf5\x41\x54\x53\x48\x83\xec\x08\x48\x8b\x1d";
const NULL_TEST: &[u8] = b"\x48\x85\xdb\x74";
const RIP_END: usize = HEAD_LOAD_PREFIX.len() + size_of::<i32>();
const ENTRY_BYTES: usize = RIP_END + NULL_TEST.len();
const MAX_NODES: usize = 1024;
const MAX_NAME: usize = 128;
const NODE_WORDS: usize = 3;
const NEXT: usize = 2;
const STATIC_GETTER_LEN: usize = 8;

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Registrations {
	Read { entries: Vec<InterfaceEntry> },
	Unavailable { reason: String },
}

#[derive(Serialize)]
pub struct InterfaceEntry {
	pub name: String,
	pub callback_rva: u64,
	/// Only present for a getter that returns a module-local address directly.
	pub instance_rva: Option<u64>,
}

pub(super) struct Image<'a> {
	pub base: u64,
	pub data: &'a [Range<u64>],
	pub code: &'a [ExecutableSegment],
}

impl Image<'_> {
	fn address(&self, rva: u64) -> Result<u64> {
		self.base.checked_add(rva).context("module address overflow")
	}
	fn code_address(&self, rva: u64, len: usize) -> Result<u64> {
		ensure!(
			self.code.iter().any(|s| rva
				.checked_sub(s.rva)
				.is_some_and(|off| s.size.saturating_sub(off) >= len as u64)),
			"callback outside executable segments"
		);
		self.address(rva)
	}
	fn available(&self, address: u64) -> Result<u64> {
		let offset: u64 = address.checked_sub(self.base).context("pointer below module base")?;
		let range: &Range<u64> = self
			.data
			.iter()
			.find(|r| r.contains(&offset))
			.context("pointer outside module data")?;
		Ok(range.end - offset)
	}
	fn check(&self, address: u64, len: usize) -> Result<()> {
		ensure!(self.available(address)? >= len as u64, "read crosses segment boundary");
		Ok(())
	}
}

pub(super) fn inspect(mem: &mut impl MemoryView, image: &Image<'_>, rva: u64) -> Registrations {
	match read_list(mem, image, rva) {
		Ok(entries) => Registrations::Read { entries },
		Err(err) => Registrations::Unavailable {
			reason: err.to_string(),
		},
	}
}

fn read_list(mem: &mut impl MemoryView, image: &Image<'_>, rva: u64) -> Result<Vec<InterfaceEntry>> {
	let factory: u64 = image.code_address(rva, ENTRY_BYTES)?;
	let bytes: [u8; ENTRY_BYTES] = mem.read(factory.into()).data()?;
	let recognized: bool = bytes.starts_with(HEAD_LOAD_PREFIX) && bytes.ends_with(NULL_TEST);
	ensure!(recognized, "unrecognized CreateInterface implementation");
	let slot: u64 = rip_target(factory, RIP_END, &bytes[HEAD_LOAD_PREFIX.len()..RIP_END])?;
	image.check(slot, size_of::<u64>())?;
	let mut ptr: u64 = mem.read(slot.into()).data()?;
	let mut seen: HashSet<u64> = HashSet::new();
	let mut entries: Vec<InterfaceEntry> = Vec::new();
	while ptr != 0 {
		ensure!(entries.len() < MAX_NODES, "registration limit exceeded");
		ensure!(seen.insert(ptr), "cyclic registration list");
		image.check(ptr, size_of::<[u64; NODE_WORDS]>())?;
		let node: [u64; NODE_WORDS] = mem.read(ptr.into()).data()?;
		let callback_rva: u64 = node[0].checked_sub(image.base).context("invalid callback address")?;
		image.code_address(callback_rva, 1)?;
		entries.push(InterfaceEntry {
			name: read_name(mem, image, node[1])?,
			callback_rva,
			instance_rva: static_instance(mem, image, callback_rva),
		});
		ptr = node[NEXT];
	}
	Ok(entries)
}

fn read_name(mem: &mut impl MemoryView, image: &Image<'_>, address: u64) -> Result<String> {
	let len: usize = image.available(address)?.min(MAX_NAME as u64) as usize;
	let bytes: Vec<u8> = mem.read_raw(address.into(), len).data()?;
	let end: usize = bytes
		.iter()
		.position(|&b| b == 0)
		.context("unterminated interface name")?;
	let valid: bool = end > 0 && bytes[..end].iter().all(u8::is_ascii_graphic);
	ensure!(valid, "invalid interface name");
	Ok(String::from_utf8(bytes[..end].to_vec())?)
}

fn static_instance(mem: &mut impl MemoryView, image: &Image<'_>, rva: u64) -> Option<u64> {
	let callback: u64 = image.code_address(rva, STATIC_GETTER_LEN).ok()?;
	let bytes: [u8; STATIC_GETTER_LEN] = mem.read(callback.into()).data().ok()?;
	// lea rax,[rip+disp32]; ret. Do not execute arbitrary constructors.
	let disp: &[u8] = bytes.strip_prefix(b"\x48\x8d\x05")?.strip_suffix(b"\xc3")?;
	let target: u64 = rip_target(callback, STATIC_GETTER_LEN - 1, disp).ok()?;
	image.check(target, 1).ok()?;
	target.checked_sub(image.base)
}

fn rip_target(start: u64, end: usize, disp: &[u8]) -> Result<u64> {
	let delta: i32 = i32::from_le_bytes(disp.try_into()?);
	start
		.checked_add(end as u64)
		.and_then(|ip| ip.checked_add_signed(i64::from(delta)))
		.context("invalid RIP-relative address")
}
