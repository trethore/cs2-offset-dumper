#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use anyhow::{Context, Result};
use dumper::analysis::linux::{
	ElfModule, ExecutableSegment, InterfaceEntry, ModuleReport, Registrations, game::GameDump,
};
use memflow::mem::phys_mem::PhysicalMemoryView;
use memflow::{connector::FileIoMemory, prelude::v1::*};
use serde_json::Value;
use std::fs;
use std::io::Cursor;
use std::iter::once;
use std::path::PathBuf;
use std::process::{Command, Output};
use tempfile::TempDir;

const CLIENT: &str = "libclient.so";
const ENTITY_SYSTEM: &str = "dwGameEntitySystem";
const UNAVAILABLE: &str = "unavailable";
const CLIENT_BASE: u64 = 0x1000;
const ENGINE_BASE: u64 = 0x2000;
const SCHEMA_BASE: u64 = 0x3000;
const INPUT_BASE: u64 = 0x18000;
const CODE_SIZE: u64 = 0x80;
const DATA_START: u64 = 0x100;
const MODULE_SIZE: u64 = 0x1000;
const INSTANCE: u64 = 0x200;
const BUTTON_SLOT: u64 = 0x400;
const BUTTON_STATE: u64 = 0x4b0;
const ENTITY_SLOT: u64 = 0x408;
const NEXT_BUTTON: usize = 0x1508;
const BUTTON: u64 = 0x1480;
const POOL_COUNT: usize = 0x456c;
const FIELD_OFFSET: u64 = 24;

fn module(name: &str, base: u64, interface: &str) -> ElfModule {
	ElfModule {
		name: name.to_owned(),
		base,
		executable_segments: vec![ExecutableSegment {
			rva: 0,
			size: CODE_SIZE,
		}],
		data_segments: once(DATA_START..MODULE_SIZE).collect(),
		create_interface_rva: None,
		registrations: Some(Registrations::Read {
			entries: vec![InterfaceEntry {
				name: interface.to_owned(),
				callback_rva: 0,
				instance_rva: Some(INSTANCE),
			}],
		}),
	}
}
fn dump(edit: impl FnOnce(&mut [u8])) -> Result<Value> {
	let dir: TempDir = TempDir::new()?;
	let file: PathBuf = dir.path().join("image.bin");
	let build: Output = Command::new("cc")
		.args([
			"-static",
			"-nostdlib",
			"-Wl,--build-id=none,-Ttext=0,--oformat=binary",
			concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/linux_game.s"),
			"-o",
		])
		.arg(&file)
		.output()?;
	anyhow::ensure!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
	let mut bytes: Vec<u8> = fs::read(file)?;
	edit(&mut bytes);
	let len: u64 = bytes.len() as u64;
	let mut mem: PhysicalMemoryView<FileIoMemory<Cursor<Vec<u8>>>> =
		FileIoMemory::with_size(Cursor::new(bytes), len)?.into_phys_view();
	let report: ModuleReport = ModuleReport {
		skipped: vec![],
		modules: vec![
			module(CLIENT, CLIENT_BASE, "Source2ClientPrediction001"),
			module("libinputsystem.so", INPUT_BASE, "InputSystemVersion001"),
			module("libengine2.so", ENGINE_BASE, "GameResourceServiceClientV001"),
			module("libschemasystem.so", SCHEMA_BASE, "SchemaSystem_001"),
		],
	};
	GameDump::inspect(&mut mem, &report).write(dir.path())?;
	Ok(serde_json::from_slice(&fs::read(dir.path().join("linux_game.json"))?)?)
}

#[test]
fn reads_native_game_data() -> Result<()> {
	let result: Value = dump(|_| {})?;
	assert_eq!(result["buttons"]["found"]["jump"], BUTTON_STATE);
	let offsets: &Value = &result["offsets"][CLIENT];
	assert_eq!(offsets["dwButtonList"]["found"], BUTTON_SLOT);
	assert_eq!(offsets[ENTITY_SYSTEM]["found"], ENTITY_SLOT);
	assert_eq!(offsets["dwCSGOInput"]["found"], INSTANCE);
	assert_eq!(
		result["offsets"]["libinputsystem.so"]["dwInputSystem"]["found"],
		BUTTON_SLOT
	);
	assert_eq!(result["offsets"]["libengine2.so"]["dwBuildNumber"]["found"], DATA_START);
	let scopes: &Value = &result["schemas"]["found"];
	assert!(scopes["!GlobalTypes"]["found"]["classes"].is_object());
	let scope: &Value = &scopes["libfixture.so"]["found"];
	let class: &Value = &scope["classes"]["FixturePlayer"];
	assert_eq!(class["parent"], "Entity");
	assert_eq!(class["fields"][0]["type_name"], "int32");
	assert_eq!(class["fields"][0]["offset"], FIELD_OFFSET);
	assert_eq!(class["metadata"][0], "MNotSaved");
	assert_eq!(scope["enums"]["State"]["members"][0]["value"], -1);
	Ok(())
}
#[test]
fn malformed_list_and_pool_do_not_hide_independent_results() -> Result<()> {
	let result: Value = dump(|bytes| {
		bytes[NEXT_BUTTON..NEXT_BUTTON + size_of::<u64>()].copy_from_slice(&BUTTON.to_le_bytes());
		bytes[POOL_COUNT] = 0;
	})?;
	assert!(
		result["buttons"][UNAVAILABLE]
			.as_str()
			.context("expected button failure")?
			.contains("cyclic")
	);
	assert!(result["schemas"]["found"]["libfixture.so"][UNAVAILABLE].is_string());
	assert_eq!(result["offsets"][CLIENT][ENTITY_SYSTEM]["found"], ENTITY_SLOT);
	Ok(())
}

#[test]
fn ambiguous_button_getters_do_not_select_the_first_match() -> Result<()> {
	const SECOND_GETTER: usize = 0x1040;
	const GETTER_LEN: usize = 24;
	let result: Value = dump(|bytes| {
		// The copied RIP displacement refers to a different slot at this address.
		let start: usize = CLIENT_BASE as usize;
		bytes.copy_within(start..start + GETTER_LEN, SECOND_GETTER);
	})?;
	let offsets: &Value = &result["offsets"][CLIENT];
	assert!(
		offsets["dwButtonList"][UNAVAILABLE]
			.as_str()
			.context("expected rejection")?
			.contains("ambiguous")
	);
	assert_eq!(offsets[ENTITY_SYSTEM]["found"], ENTITY_SLOT);
	Ok(())
}

#[test]
fn ambiguous_engine_build_number_is_unavailable() -> Result<()> {
	let result: Value = dump(|bytes| {
		const STORE_AND_LEA_LEN: usize = 21;
		const SECOND_STORE: usize = 32;
		let start: usize = ENGINE_BASE as usize;
		bytes.copy_within(start..start + STORE_AND_LEA_LEN, start + SECOND_STORE);
	})?;
	assert!(
		result["offsets"]["libengine2.so"]["dwBuildNumber"][UNAVAILABLE]
			.as_str()
			.context("expected rejection")?
			.contains("ambiguous")
	);
	Ok(())
}
