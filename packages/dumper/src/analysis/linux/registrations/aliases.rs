//! Some factories compare a short list of literal names instead of walking InterfaceReg.
//! All four equality paths below converge on one module-local object.
use super::{Image, InterfaceEntry, read_name, rip_target};
use anyhow::{Context, Result, ensure};
use memflow::prelude::v1::{MemoryView, PartialResultExt};

pub(super) const PREFIX: &[u8] = b"\x55\x48\x89\xf5\x48\x89\xfe\x53\x48\x89\xfb";
const FACTORY_LEN: usize = 0x90;
const LEA_NAME: &[u8] = b"\x48\x8d\x3d";
// Include the short branch destinations, success/failure status writes, and shared epilogue.
const BRANCHES: &[&[u8]] = &[
	b"\x85\xc0\x74\x41",
	b"\x85\xc0\x74\x2e",
	b"\x85\xc0\x74\x1b",
	b"\x85\xc0\x75\x28",
];
const SUCCESS: &[u8] = b"\x0f\x1f\x84\x00\x00\x00\x00\x00\x48\x85\xed\x74\x07\xc7\x45\x00\x00\x00\x00\x00\x48\x8d\x05";
const RETURN: &[u8] = b"\x48\x83\xc4\x08\x5b\x5d\xc3\x66\x0f\x1f\x44\x00\x00\x48\x85\xed\x74\x07\xc7\x45\x00\x01\x00\x00\x00\x31\xc0\xeb\xe3";

struct Decoder<'a> {
	bytes: &'a [u8],
	end: u64,
}

impl Decoder<'_> {
	fn expect(&mut self, opcode: &[u8]) -> Result<()> {
		self.bytes = self.bytes.strip_prefix(opcode).context("unrecognized alias factory")?;
		Ok(())
	}

	fn target(&mut self) -> Result<u64> {
		let (disp, rest) = self
			.bytes
			.split_first_chunk::<{ size_of::<i32>() }>()
			.context("missing displacement")?;
		self.bytes = rest;
		let next: u64 = self.end - rest.len() as u64;
		rip_target(next, 0, disp)
	}
}

pub(super) fn entries(mem: &mut impl MemoryView, image: &Image<'_>, rva: u64) -> Result<Vec<InterfaceEntry>> {
	let start: u64 = image.code_address(rva, FACTORY_LEN)?;
	let bytes: [u8; FACTORY_LEN] = mem.read(start.into()).data()?;
	let mut code: Decoder<'_> = Decoder {
		bytes: &bytes,
		end: start.checked_add(FACTORY_LEN as u64).context("factory overflow")?,
	};
	code.expect(PREFIX)?;
	let mut names: Vec<String> = Vec::new();
	let mut comparator: Option<u64> = None;
	for branch in BRANCHES {
		code.expect(LEA_NAME)?;
		names.push(read_name(mem, image, code.target()?)?);
		let setup: &[u8] = if comparator.is_none() {
			b"\x48\x83\xec\x08"
		} else {
			b"\x48\x89\xde"
		};
		code.expect(setup)?;
		code.expect(b"\xe8")?;
		let call: u64 = code.target()?;
		ensure!(call == *comparator.get_or_insert(call), "alias comparisons disagree");
		code.expect(branch)?;
	}
	code.expect(SUCCESS)?;
	let object: u64 = code.target()?;
	image.check(object, 1)?;
	code.expect(RETURN)?;
	Ok(names
		.into_iter()
		.map(|name| InterfaceEntry {
			name,
			callback_rva: None,
			instance_rva: Some(object - image.base),
		})
		.collect())
}
