//! Read-only analysis of the native x86-64 game ABI. Missing signatures and
//! unrecognized layouts are reported independently rather than guessed.
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;

use super::{ElfModule, ModuleReport, Registrations};
use crate::analysis::ButtonMap;
use anyhow::{Context, Result, ensure};
use memflow::prelude::v1::{MemoryView, PartialResultExt, Pod};
use serde::Serialize;

mod client;
mod schemas;
pub use schemas::Scope;

const CLIENT: &str = "libclient.so";
const INPUT: &str = "libinputsystem.so";
const ENGINE: &str = "libengine2.so";
const SCHEMA: &str = "libschemasystem.so";
const SOUND: &str = "libsoundsystem.so";
const MATCHMAKING: &str = "libmatchmaking.so";
pub type GameOffsets = BTreeMap<&'static str, BTreeMap<&'static str, Finding<u64>>>;
pub type Scopes = BTreeMap<String, Finding<Scope>>;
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
	/// RVAs relative to the named ELF. dwGameEntitySystem, dwInputSystem and dwButtonList are
	/// pointer slots; dwPrediction, dwSoundSystem, dwGameTypes and dwSchemaSystem
	/// are direct interface objects. dwCSGOInput is the direct input object.
	pub offsets: GameOffsets,
	pub schemas: Finding<Scopes>,
}

impl GameDump {
	pub fn inspect(mem: &mut impl MemoryView, report: &ModuleReport) -> Self {
		let client: Result<&ElfModule> = module(report, CLIENT);
		let scans: Result<client::Slots> = client.and_then(|m| client::scan(mem, m));
		let buttons: Result<ButtonMap> = button_list(mem, report, &scans);
		let head: Result<u64> = slot(&scans, |s| s.buttons);
		let entity: Result<u64> = entity_slot(mem, report, &scans);
		let schema: Result<u64> = instance(report, SCHEMA, "SchemaSystem_001");
		let schemas: Finding<Scopes> = schemas::read(mem, &schema, report).into();
		let input_slot: Result<u64> = module(report, INPUT)
			.and_then(|m| client::input_slot(mem, m, instance(report, INPUT, "InputSystemVersion001")?));
		let mut offsets: GameOffsets = BTreeMap::from([
			(
				CLIENT,
				BTreeMap::from([
					("dwCSGOInput", slot(&scans, |s| s.input).into()),
					("dwButtonList", head.into()),
					("dwGameEntitySystem", entity.into()),
				]),
			),
			(INPUT, BTreeMap::from([("dwInputSystem", input_slot.into())])),
			(SCHEMA, BTreeMap::from([("dwSchemaSystem", schema.into())])),
		]);
		for (module, key, interface) in [
			(CLIENT, "dwPrediction", "Source2ClientPrediction001"),
			(SOUND, "dwSoundSystem", "SoundSystem001"),
			(MATCHMAKING, "dwGameTypes", "GameTypes001"),
		] {
			offsets
				.entry(module)
				.or_default()
				.insert(key, instance(report, module, interface).into());
		}

		Self {
			buttons: buttons.into(),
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

fn slot(scans: &Result<client::Slots>, pick: impl FnOnce(&client::Slots) -> Option<u64>) -> Result<u64> {
	pick(scans.as_ref().map_err(|e| anyhow::anyhow!("{e:#}"))?).context("missing or ambiguous client signature")
}
fn button_list(mem: &mut impl MemoryView, report: &ModuleReport, scans: &Result<client::Slots>) -> Result<ButtonMap> {
	let module: &ElfModule = module(report, CLIENT)?;
	client::buttons(mem, module, slot(scans, |s| s.buttons)?)
}
fn entity_slot(mem: &mut impl MemoryView, report: &ModuleReport, scans: &Result<client::Slots>) -> Result<u64> {
	const ENTITY_MEMBER: u64 = 0x50;
	let rva: u64 = slot(scans, |s| s.entity)?;
	let client: &ElfModule = module(report, CLIENT)?;
	let engine: &ElfModule = module(report, ENGINE)?;
	let service: u64 = instance(report, ENGINE, "GameResourceServiceClientV001")?;
	let member: u64 = at(service, ENTITY_MEMBER)?;
	let object: u64 = get(mem, data_address(engine, member, size_of::<u64>())?, 0)?;
	let client_object: u64 = get(mem, data_address(client, rva, size_of::<u64>())?, 0)?;
	ensure!(object != 0, "game entity system is not initialized");
	ensure!(
		object == client_object,
		"client entity lookup disagrees with engine resource service"
	);
	Ok(rva)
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
