//! Read-only analysis of the native x86-64 game ABI. Missing signatures and
//! unrecognized layouts are reported independently rather than guessed.
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;

use crate::analysis::shared::model::ButtonMap;
use anyhow::{Context, Result, ensure};
pub use interfaces::{InterfaceEntry, Registrations};
use memchr::memmem;
use memflow::prelude::v1::{MemoryView, PartialResultExt, Pod};
pub use modules::{ElfModule, ExecutableSegment, ModuleReport, SkippedModule, inspect};
use serde::Serialize;

mod buttons;
mod client;
mod client_state;
mod engine;
mod export;
mod globals;
mod interfaces;
mod modules;
mod offsets;
mod schemas;
mod sensitivity;
mod view;
pub use schemas::Scope;

const CLIENT: &str = "libclient.so";
const INPUT: &str = "libinputsystem.so";
const ENGINE: &str = "libengine2.so";
const SCHEMA: &str = "libschemasystem.so";
const SOUND: &str = "libsoundsystem.so";
const MATCHMAKING: &str = "libmatchmaking.so";
pub type GameOffsets = BTreeMap<&'static str, offsets::ModuleOffsets>;
pub type Scopes = BTreeMap<String, Finding<Scope>>;
const MAX_CODE: u64 = 0x1000_0000;
const NAME_BYTES: usize = 256;

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Finding<T> {
	Found(T),
	Unavailable(String),
}
impl<T> From<Result<T>> for Finding<T> {
	fn from(value: Result<T>) -> Self {
		match value {
			Ok(value) => Self::Found(value),
			Err(err) => Self::Unavailable(format!("{err:#}")),
		}
	}
}

#[derive(Serialize)]
pub struct GameDump {
	pub buttons: Finding<ButtonMap>,
	pub build_number: Option<u32>,
	/// Module-relative addresses and object-relative field displacements, grouped by module.
	pub offsets: GameOffsets,
	pub schemas: Finding<Scopes>,
}

impl GameDump {
	pub fn inspect(mem: &mut impl MemoryView, report: &ModuleReport) -> Self {
		let client: Result<&ElfModule> = module(report, CLIENT);
		let prediction: Option<u64> = instance(report, CLIENT, "Source2ClientPrediction001").ok();
		let scans: Result<client::Slots> = client.and_then(|m| client::scan(mem, m, prediction));
		let buttons: Result<ButtonMap> = buttons::inspect(mem, report, &scans);
		let client_offsets: offsets::ModuleOffsets = offsets::client_offsets(mem, report, scans);
		let schema: Result<u64> = instance(report, SCHEMA, "SchemaSystem_001");
		let schemas: Finding<Scopes> = schemas::read(mem, &schema, report).into();
		let (offsets, build_number) = offsets::collect(mem, report, client_offsets, schema);

		Self {
			buttons: buttons.into(),
			build_number,
			offsets,
			schemas,
		}
	}
	pub fn write(&self, dir: &Path) -> Result<()> {
		fs::create_dir_all(dir)?;
		let mut out: BufWriter<File> = BufWriter::new(File::create(dir.join("linux_game.json"))?);
		serde_json::to_writer_pretty(&mut out, self)?;
		out.flush()?;
		Ok(())
	}
}

fn module<'a>(report: &'a ModuleReport, name: &str) -> Result<&'a ElfModule> {
	report
		.modules
		.iter()
		.find(|m| m.name == name)
		.with_context(|| format!("{name} not loaded"))
}
fn instance(report: &ModuleReport, name: &str, interface: &str) -> Result<u64> {
	let module: &ElfModule = module(report, name)?;
	let Some(Registrations::Read { entries }) = &module.registrations else {
		anyhow::bail!("no interface registrations for {name}");
	};
	entries
		.iter()
		.find(|e| e.name == interface)
		.and_then(|e| e.instance_rva)
		.with_context(|| format!("no verified static instance for {interface}"))
}
fn at(base: u64, offset: u64) -> Result<u64> {
	base.checked_add(offset).context("address overflow")
}
fn data_address(module: &ElfModule, rva: u64, size: usize) -> Result<u64> {
	let end: u64 = at(rva, size as u64)?;
	ensure!(
		module
			.data_segments
			.iter()
			.any(|seg| seg.start <= rva && end <= seg.end),
		"RVA outside module data"
	);
	at(module.base, rva)
}
fn get<T: Pod>(mem: &mut impl MemoryView, ptr: u64, off: u64) -> Result<T> {
	ensure!(ptr != 0, "unexpected null pointer");
	Ok(mem.read(at(ptr, off)?.into()).data()?)
}
fn name(mem: &mut impl MemoryView, ptr: u64) -> Result<String> {
	ensure!(ptr != 0, "null name");
	let bytes: Vec<u8> = mem.read_raw(ptr.into(), NAME_BYTES).data()?;
	let end: usize = bytes.iter().position(|&b| b == 0).context("unterminated name")?;
	ensure!(end != 0, "empty name");
	Ok(String::from_utf8(bytes[..end].to_vec())?)
}

fn unique<T: Ord + Copy>(slots: BTreeSet<T>) -> Option<T> {
	if slots.len() == 1 { slots.first().copied() } else { None }
}
fn targets(bytes: &[u8], rva: u64, opcode: &[u8], tail: &[u8], out: &mut BTreeSet<u64>) {
	for end in memmem::find_iter(bytes, tail) {
		if let Some(target) = rip_target(bytes, rva, end, opcode) {
			out.insert(target);
		}
	}
}
fn rip_target(bytes: &[u8], rva: u64, end: usize, opcode: &[u8]) -> Option<u64> {
	let disp: usize = end.checked_sub(size_of::<i32>())?;
	if !bytes[..disp].ends_with(opcode) {
		return None;
	}
	let offset: i32 = i32::from_le_bytes(bytes[disp..end].try_into().ok()?);
	rva.checked_add(end as u64)?.checked_add_signed(i64::from(offset))
}

// Under the Itanium C++ ABI the two words before a primary vtable address
// point are the offset-to-top and type_info pointer, respectively.
fn has_primary_type(mem: &mut impl MemoryView, module: &ElfModule, vptr: u64, type_name: &[u8]) -> Result<bool> {
	const PTR: u64 = size_of::<u64>() as u64;
	const VTABLE_HEADER: u64 = 0x10;
	let vtable: u64 = vptr
		.checked_sub(module.base)
		.and_then(|o| o.checked_sub(VTABLE_HEADER))
		.context("not a module vtable")?;
	let header: u64 = data_address(module, vtable, VTABLE_HEADER as usize)?;
	if get::<i64>(mem, header, 0)? != 0 {
		return Ok(false);
	}
	let info: u64 = get(mem, header, PTR)?;
	let info_rva: u64 = info.checked_sub(module.base).context("external type_info")?;
	let info: u64 = data_address(module, info_rva, VTABLE_HEADER as usize)?;
	let string: u64 = get(mem, info, PTR)?;
	let name_rva: u64 = string.checked_sub(module.base).context("external RTTI name")?;
	let bytes: Vec<u8> = mem
		.read_raw(data_address(module, name_rva, type_name.len())?.into(), type_name.len())
		.data()?;
	Ok(bytes == type_name)
}
