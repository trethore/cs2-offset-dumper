#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use anyhow::{Context, Result};
use dumper::analysis::linux::{ElfModule, ExecutableSegment, GameDump, InterfaceEntry, ModuleReport, Registrations};
use dumper::analysis::shared::model::AnalysisResult;
use memflow::mem::phys_mem::PhysicalMemoryView;
use memflow::{connector::FileIoMemory, prelude::v1::*};
use serde_json::Value;
use std::fs;
use std::io::Cursor;
use std::path::PathBuf;
use std::process::{Command, Output};
use tempfile::TempDir;

const CLIENT: &str = "libclient.so";
const ENGINE: &str = "libengine2.so";
const BUILD_KEY: &str = "dwBuildNumber";
const FIXTURE_PLAYER: &str = "FixturePlayer";
const NETWORK_VARS: &str = "NetworkVarNames";
const FIXTURE: &str = "libfixture.so";
const ENTITY_SYSTEM: &str = "dwGameEntitySystem";
const UNAVAILABLE: &str = "unavailable";
const CLIENT_BASE: u64 = 0x1000;
const ENGINE_BASE: u64 = 0x2000;
const SCHEMA_BASE: u64 = 0x3000;
const SOUND_BASE: u64 = 0x19000;
const SOUND: &str = "libsoundsystem.so";
const INPUT_BASE: u64 = 0x18000;
const CODE_SIZE: u64 = 0x100;
const DATA_START: u64 = 0x100;
const SECOND_CODE: u64 = 0x800;
const MODULE_SIZE: u64 = 0x1000;
const INSTANCE: u64 = 0x200;
const BUTTON_SLOT: u64 = 0x400;
const BUTTON_STATE: u64 = 0x4b0;
const ENTITY_SLOT: u64 = 0x408;
const GLOBAL_VARS: &str = "dwGlobalVars";
const GLOBAL_SLOT: u64 = 0x418;
const ENTITY_LIST_SLOT: u64 = 0x410;
const ENTITY_LIST: &str = "dwEntityList";
const NEXT_BUTTON: usize = 0x1508;
const BUTTON: u64 = 0x1480;
const POOL_COUNT: usize = 0x456c;
const CLIENT_STATE_CODE: u64 = 0xb00;
const CLIENT_STATE_END: u64 = 0xd00;
const PREDICTION_RVA: u64 = 0xa80;
const FIELD_OFFSET: u64 = 24;

fn module(name: &str, base: u64, interface: &str) -> ElfModule {
	ElfModule {
		name: name.to_owned(),
		base,
		executable_segments: vec![
			ExecutableSegment {
				rva: 0,
				size: CODE_SIZE,
			},
			ExecutableSegment {
				rva: SECOND_CODE,
				size: CODE_SIZE,
			},
		],
		data_segments: vec![DATA_START..SECOND_CODE, SECOND_CODE + CODE_SIZE..MODULE_SIZE],
		create_interface_rva: None,
		registrations: Some(Registrations::Read {
			entries: vec![InterfaceEntry {
				name: interface.to_owned(),
				callback_rva: Some(0),
				instance_rva: Some(INSTANCE),
			}],
		}),
	}
}
fn dump(edit: impl FnOnce(&mut [u8])) -> Result<Value> {
	let (dir, _, _) = inspect_fixture(edit)?;
	read_json(&dir, "linux_game.json")
}

fn read_json(dir: &TempDir, file: &str) -> Result<Value> {
	Ok(serde_json::from_slice(&fs::read(dir.path().join(file))?)?)
}

fn inspect_fixture(edit: impl FnOnce(&mut [u8])) -> Result<(TempDir, GameDump, ModuleReport)> {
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
	const NETWORK_SERVICE: u64 = 0x300;
	let mut engine: ElfModule = module(ENGINE, ENGINE_BASE, "GameResourceServiceClientV001");
	if let Some(Registrations::Read { entries }) = &mut engine.registrations {
		entries.push(InterfaceEntry {
			name: "NetworkClientService_001".to_owned(),
			callback_rva: Some(0),
			instance_rva: Some(NETWORK_SERVICE),
		});
	}
	let mut client: ElfModule = module(CLIENT, CLIENT_BASE, "Source2ClientPrediction001");
	if let Some(Registrations::Read { entries }) = &mut client.registrations {
		entries[0].instance_rva = Some(PREDICTION_RVA);
	}
	client.executable_segments.push(ExecutableSegment {
		rva: CLIENT_STATE_CODE,
		size: CLIENT_STATE_END - CLIENT_STATE_CODE,
	});
	client.data_segments = vec![
		DATA_START..SECOND_CODE,
		SECOND_CODE + CODE_SIZE..CLIENT_STATE_CODE,
		CLIENT_STATE_END..MODULE_SIZE,
	];
	let report: ModuleReport = ModuleReport {
		skipped: vec![],
		modules: vec![
			client,
			module(SOUND, SOUND_BASE, "SoundSystem001"),
			module("libinputsystem.so", INPUT_BASE, "InputSystemVersion001"),
			engine,
			module("libschemasystem.so", SCHEMA_BASE, "SchemaSystem_001"),
		],
	};
	let game: GameDump = GameDump::inspect(&mut mem, &report);
	game.write(dir.path())?;
	Ok((dir, game, report))
}

#[test]
fn reads_native_game_data() -> Result<()> {
	let result: Value = dump(|_| {})?;
	assert_eq!(result["buttons"]["found"]["jump"], BUTTON_STATE);
	let offsets: &Value = &result["offsets"][CLIENT];
	assert_eq!(offsets["dwButtonList"]["found"], BUTTON_SLOT);
	assert_eq!(offsets[ENTITY_SYSTEM]["found"], ENTITY_SLOT);
	assert_eq!(offsets[ENTITY_LIST]["found"], ENTITY_LIST_SLOT);
	assert_eq!(offsets[GLOBAL_VARS]["found"], GLOBAL_SLOT);
	assert_eq!(offsets["dwCSGOInput"]["found"], INSTANCE);
	assert_eq!(
		result["offsets"]["libinputsystem.so"]["dwInputSystem"]["found"],
		BUTTON_SLOT
	);
	assert_eq!(result["offsets"][ENGINE][BUILD_KEY]["found"], DATA_START);
	let scopes: &Value = &result["schemas"]["found"];
	assert!(scopes["!GlobalTypes"]["found"]["classes"].is_object());
	let scope: &Value = &scopes[FIXTURE]["found"];
	let class: &Value = &scope["classes"][FIXTURE_PLAYER];
	assert_eq!(class["parent"], "Entity");
	assert_eq!(scope["classes"]["Entity"]["parent"], "Root");
	assert_eq!(scope["classes"]["Root"]["parent"], Value::Null);
	assert_eq!(class["fields"][0]["type_name"], "int32");
	assert_eq!(class["fields"][0]["offset"], FIELD_OFFSET);
	assert_eq!(class["metadata"][0], "MNotSaved");
	let values: &Value = &class["metadata_values"];
	assert_eq!(values[0]["NetworkChangeCallback"]["name"], "OnScoreChanged");
	assert_eq!(values[1][NETWORK_VARS]["name"], "score");
	assert_eq!(values[1][NETWORK_VARS]["type_name"], "unsignedint");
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
	assert!(result["schemas"]["found"][FIXTURE][UNAVAILABLE].is_string());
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
		result["offsets"][ENGINE][BUILD_KEY][UNAVAILABLE]
			.as_str()
			.context("expected rejection")?
			.contains("ambiguous")
	);
	Ok(())
}

#[test]
fn shared_exports_keep_native_module_names_and_values() -> Result<()> {
	let (dir, game, report) = inspect_fixture(|_| {})?;
	let result: AnalysisResult = game.into_analysis(&report)?;
	dumper::output::Output::new(&["json".to_owned(), "rs".to_owned()], 1, dir.path(), &result)?.dump_all()?;
	assert_eq!(read_json(&dir, "buttons.json")?[CLIENT]["jump"], BUTTON_STATE);
	assert_eq!(
		read_json(&dir, "interfaces.json")?[CLIENT]["Source2ClientPrediction001"],
		PREDICTION_RVA
	);
	let offsets: Value = read_json(&dir, "offsets.json")?;
	assert_eq!(offsets[ENGINE][BUILD_KEY], DATA_START);
	const ANGLE_FIELD: u64 = 0x148;
	const MATRIX: u64 = 0xe00;
	const INDEX_FIELD: u64 = 0x128;
	const SOUND_FIELD: u64 = 0x38;
	assert_eq!(offsets[CLIENT]["dwViewAngles"], INSTANCE + ANGLE_FIELD);
	assert_eq!(offsets[CLIENT]["dwViewMatrix"], MATRIX);
	assert_eq!(offsets[CLIENT]["dwGameEntitySystem_highestEntityIndex"], INDEX_FIELD);
	assert_eq!(offsets[SOUND]["dwSoundSystem_engineViewData"], SOUND_FIELD);
	const FIXTURE_BUILD: u32 = 12345;
	assert_eq!(read_json(&dir, "info.json")?["build_number"], FIXTURE_BUILD);
	let schema: Value = read_json(&dir, "libfixture_so.json")?;
	assert_eq!(
		schema[FIXTURE]["classes"][FIXTURE_PLAYER]["fields"]["score"],
		FIELD_OFFSET
	);
	let values: &Value = &schema[FIXTURE]["classes"][FIXTURE_PLAYER]["metadata"];
	assert_eq!(values[0]["type"], "NetworkChangeCallback");
	assert_eq!(values[0]["name"], "OnScoreChanged");
	assert_eq!(values[1]["type"], NETWORK_VARS);
	assert_eq!(values[1]["type_name"], "unsignedint");
	assert!(dir.path().join("_GlobalTypes.rs").is_file());
	assert!(fs::read_to_string(dir.path().join("buttons.rs"))?.contains("// Module: libclient.so"));
	Ok(())
}

#[test]
fn stale_entity_list_slot_does_not_hide_entity_system() -> Result<()> {
	let result: Value = dump(|bytes| {
		let addr: usize = (CLIENT_BASE + ENTITY_LIST_SLOT) as usize;
		bytes[addr..addr + size_of::<u64>()].copy_from_slice(&BUTTON.to_le_bytes());
	})?;
	let offsets: &Value = &result["offsets"][CLIENT];
	assert!(
		offsets[ENTITY_LIST][UNAVAILABLE]
			.as_str()
			.context("expected entity slot mismatch")?
			.contains("disagrees")
	);
	assert_eq!(offsets[ENTITY_SYSTEM]["found"], ENTITY_SLOT);
	Ok(())
}

#[test]
fn wrong_clock_callback_rejects_only_the_global_vars_slot() -> Result<()> {
	const CLOCK_CALLBACK: usize = 0x1458;
	let result: Value = dump(|bytes| {
		bytes[CLOCK_CALLBACK..CLOCK_CALLBACK + size_of::<u64>()].copy_from_slice(&CLIENT_BASE.to_le_bytes());
	})?;
	let offsets: &Value = &result["offsets"][CLIENT];
	assert!(offsets[GLOBAL_VARS][UNAVAILABLE].is_string());
	assert_eq!(offsets[ENTITY_LIST]["found"], ENTITY_LIST_SLOT);
	Ok(())
}

#[test]
fn ambiguous_global_setters_do_not_select_the_initialized_slot() -> Result<()> {
	const FIRST_SETTER: usize = 0x1080;
	const SECOND_SETTER: usize = 0x10b0;
	const SETTER_SIZE: usize = 19;
	let result: Value = dump(|bytes| {
		bytes.copy_within(FIRST_SETTER..FIRST_SETTER + SETTER_SIZE, SECOND_SETTER);
	})?;
	assert!(
		result["offsets"][CLIENT][GLOBAL_VARS][UNAVAILABLE]
			.as_str()
			.context("expected setter rejection")?
			.contains("ambiguous")
	);
	Ok(())
}

const NET_CLIENT: &str = "dwNetworkGameClient";
const CLIENT_TICK: &str = "dwNetworkGameClient_clientTickCount";
const SERVER_TICK: &str = "dwNetworkGameClient_serverTickCount";
const MAX_CLIENTS: &str = "dwNetworkGameClient_maxClients";
const SIGNON: &str = "dwNetworkGameClient_signOnState";
const NET_SLOT: u64 = 0x428;
const CLIENT_TICK_DISP: u64 = 0x130;
const SERVER_TICK_DISP: u64 = 0x148;
const SIGNON_DISP: u64 = 0x110;
const MAX_CLIENTS_DISP: u64 = 0x114;

#[test]
fn network_exports_distinguish_the_slot_from_object_displacements() -> Result<()> {
	let (_, game, report) = inspect_fixture(|_| {})?;
	let analysis: AnalysisResult = game.into_analysis(&report)?;

	for (key, expected) in [
		(NET_CLIENT, NET_SLOT),
		(CLIENT_TICK, CLIENT_TICK_DISP),
		(SERVER_TICK, SERVER_TICK_DISP),
		(MAX_CLIENTS, MAX_CLIENTS_DISP),
		(SIGNON, SIGNON_DISP),
	] {
		assert_eq!(analysis.offsets[ENGINE][key], expected, "{key}");
	}
	Ok(())
}

#[test]
fn missing_network_client_and_bad_tick_load_preserve_independent_findings() -> Result<()> {
	const CLIENT_LOAD: usize = 0x2090;
	let result: Value = dump(|bytes| {
		let slot: usize = (ENGINE_BASE + NET_SLOT) as usize;
		bytes[slot..slot + size_of::<u64>()].fill(0);
		bytes[CLIENT_LOAD] = 0;
	})?;
	let offsets: &Value = &result["offsets"][ENGINE];
	assert!(offsets[NET_CLIENT][UNAVAILABLE].is_string());
	assert!(offsets[CLIENT_TICK][UNAVAILABLE].is_string());
	assert_eq!(offsets[SERVER_TICK]["found"], SERVER_TICK_DISP);
	assert_eq!(offsets[MAX_CLIENTS]["found"], MAX_CLIENTS_DISP);
	Ok(())
}

#[test]
fn conflicting_signon_loads_do_not_hide_other_network_offsets() -> Result<()> {
	const DECOY: usize = 0x2070;
	const MOV: u8 = 0x8b;
	let result: Value = dump(|bytes| bytes[DECOY] = MOV)?;
	let offsets: &Value = &result["offsets"][ENGINE];
	assert!(
		offsets[SIGNON][UNAVAILABLE]
			.as_str()
			.context("expected ambiguous sign-on finding")?
			.contains("ambiguous")
	);
	assert_eq!(offsets[NET_CLIENT]["found"], NET_SLOT);
	assert_eq!(offsets[CLIENT_TICK]["found"], CLIENT_TICK_DISP);
	Ok(())
}

const WIDTH: &str = "dwWindowWidth";
const HEIGHT: &str = "dwWindowHeight";
const RULES: &str = "dwGameRules";
const SENSITIVITY: &str = "dwSensitivity";
const SENSITIVITY_VALUE: &str = "dwSensitivity_sensitivity";
const WIDTH_RVA: u64 = 0x158;
const HEIGHT_RVA: u64 = 0x140;
const RULES_SLOT: u64 = 0x600;
const SENSITIVITY_SLOT: u64 = 0x690;
const VALUE_FIELD: u64 = 0x38;

#[test]
fn exports_window_values_rules_slot_and_named_sensitivity() -> Result<()> {
	let (_, game, report) = inspect_fixture(|_| {})?;
	let result: AnalysisResult = game.into_analysis(&report)?;
	assert_eq!(result.offsets[ENGINE][WIDTH], WIDTH_RVA);
	assert_eq!(result.offsets[ENGINE][HEIGHT], HEIGHT_RVA);
	assert_eq!(result.offsets[CLIENT][RULES], RULES_SLOT);
	assert_eq!(result.offsets[CLIENT][SENSITIVITY], SENSITIVITY_SLOT);
	assert_eq!(result.offsets[CLIENT][SENSITIVITY_VALUE], VALUE_FIELD);
	Ok(())
}

#[test]
fn wrong_runtime_types_do_not_hide_window_dimensions() -> Result<()> {
	const RULES_TYPE_NAME: usize = 0x1638;
	const CONVAR_NAME: usize = 0x16d4;
	let result: Value = dump(|bytes| {
		bytes[RULES_TYPE_NAME] = 0;
		bytes[CONVAR_NAME] = 0;
	})?;
	let offsets: &Value = &result["offsets"];
	assert!(offsets[CLIENT][RULES][UNAVAILABLE].is_string());
	assert!(offsets[CLIENT][SENSITIVITY][UNAVAILABLE].is_string());
	assert!(offsets[CLIENT][SENSITIVITY_VALUE][UNAVAILABLE].is_string());
	assert_eq!(offsets[ENGINE][WIDTH]["found"], WIDTH_RVA);
	Ok(())
}

#[test]
fn ambiguous_window_getter_does_not_hide_client_data() -> Result<()> {
	const GETTER: usize = 0x2024;
	const SECOND_GETTER: usize = 0x2000;
	const GETTER_SIZE: usize = 23;
	let result: Value = dump(|bytes| bytes.copy_within(GETTER..GETTER + GETTER_SIZE, SECOND_GETTER))?;
	let offsets: &Value = &result["offsets"];
	assert!(offsets[ENGINE][WIDTH][UNAVAILABLE].is_string());
	assert!(offsets[ENGINE][HEIGHT][UNAVAILABLE].is_string());
	assert_eq!(offsets[CLIENT][RULES]["found"], RULES_SLOT);
	Ok(())
}

const LOCAL_CONTROLLER: &str = "dwLocalPlayerController";
const VIEW_RENDER: &str = "dwViewRender";
const DELTA_TICK: &str = "dwNetworkGameClient_deltaTick";
const BACKGROUND_MAP: &str = "dwNetworkGameClient_isBackgroundMap";
const LOCAL_PLAYER: &str = "dwNetworkGameClient_localPlayer";
const CONTROLLER_SLOT: u64 = 0x900;
const RENDERER_SLOT: u64 = 0x908;
const DELTA_MEMBER: u64 = 0x160;
const BACKGROUND_MEMBER: u64 = 0x164;
const LOCAL_MEMBER: u64 = 0x170;

#[test]
fn exports_typed_client_slots_and_network_member_displacements() -> Result<()> {
	let (_, game, report) = inspect_fixture(|_| {})?;
	let result: AnalysisResult = game.into_analysis(&report)?;
	for (module, key, value) in [
		(CLIENT, LOCAL_CONTROLLER, CONTROLLER_SLOT),
		(CLIENT, VIEW_RENDER, RENDERER_SLOT),
		(ENGINE, DELTA_TICK, DELTA_MEMBER),
		(ENGINE, BACKGROUND_MAP, BACKGROUND_MEMBER),
		(ENGINE, LOCAL_PLAYER, LOCAL_MEMBER),
	] {
		assert_eq!(result.offsets[module][key], value, "{key}");
	}
	Ok(())
}

#[test]
fn ambiguous_controller_and_member_load_leave_other_results_intact() -> Result<()> {
	const DECOY_SLOT: usize = 0x1910;
	const LOCAL_USE: usize = 0x2850;
	const DUPLICATE: usize = 0x2890;
	const DISPATCH_SIZE: usize = 24;
	const LOCAL_DISPLACEMENT: usize = 10;
	let result: Value = dump(|bytes| {
		let controller: usize = (CLIENT_BASE + CONTROLLER_SLOT) as usize;
		bytes.copy_within(controller..controller + size_of::<u64>(), DECOY_SLOT);
		bytes.copy_within(LOCAL_USE..LOCAL_USE + DISPATCH_SIZE, DUPLICATE);
		bytes[DUPLICATE + LOCAL_DISPLACEMENT] ^= 1;
	})?;
	let offsets: &Value = &result["offsets"];
	assert!(offsets[CLIENT][LOCAL_CONTROLLER][UNAVAILABLE].is_string());
	assert!(offsets[ENGINE][LOCAL_PLAYER][UNAVAILABLE].is_string());
	assert_eq!(offsets[CLIENT][VIEW_RENDER]["found"], RENDERER_SLOT);
	assert_eq!(offsets[ENGINE][DELTA_TICK]["found"], DELTA_MEMBER);
	Ok(())
}

const GLOW: &str = "dwGlowManager";
const PAWN: &str = "dwLocalPlayerPawn";
const PLANTED: &str = "dwPlantedC4";
const WEAPON: &str = "dwWeaponC4";
const RESERVATION: &str = "dwServerConfirmedReservation";
const GLOW_SLOT: u64 = 0xa00;
const PLANTED_HEAD: u64 = 0xa08;
const WEAPON_STORAGE: u64 = 0xa10;
const RESERVATION_SLOT: u64 = 0xa18;
const PAWN_MEMBER: u64 = 0x58;

#[test]
fn exports_client_slots_even_when_mode_specific_state_is_empty() -> Result<()> {
	let (_, game, report) = inspect_fixture(|_| {})?;
	let result: AnalysisResult = game.into_analysis(&report)?;
	for (key, rva) in [
		(GLOW, GLOW_SLOT),
		(PAWN, PREDICTION_RVA + PAWN_MEMBER),
		(PLANTED, PLANTED_HEAD),
		(WEAPON, WEAPON_STORAGE),
		(RESERVATION, RESERVATION_SLOT),
	] {
		assert_eq!(result.offsets[CLIENT][key], rva, "{key}");
	}
	Ok(())
}

#[test]
fn mismatched_client_producers_and_types_are_not_exported() -> Result<()> {
	const WEAPON_APPEND: usize = 0x1b20;
	const HEAD_INSERT: usize = 0x1b60;
	const PAWN_SAVE: usize = 0x1ba0;
	const RESERVATION_NAME: usize = 0x1d28;
	let result: Value = dump(|bytes| {
		for offset in [WEAPON_APPEND, HEAD_INSERT, PAWN_SAVE, RESERVATION_NAME] {
			bytes[offset] = 0;
		}
	})?;
	let offsets: &Value = &result["offsets"][CLIENT];
	for key in [PLANTED, WEAPON, PAWN, RESERVATION] {
		assert!(offsets[key][UNAVAILABLE].is_string(), "{key}");
	}
	assert_eq!(offsets[GLOW]["found"], GLOW_SLOT);
	Ok(())
}

#[test]
fn reject_wrong_live_planted_type_and_disagreeing_weapon_uses() -> Result<()> {
	const WEAPON_RIP_DISP: usize = 0x1b23;
	let result: Value = dump(|bytes| {
		// Leave both instruction sequences intact but give the append a different target.
		bytes[WEAPON_RIP_DISP] ^= 1;
		let glow: usize = (CLIENT_BASE + GLOW_SLOT) as usize;
		let planted: usize = (CLIENT_BASE + PLANTED_HEAD) as usize;
		bytes.copy_within(glow..glow + size_of::<u64>(), planted);
	})?;
	let offsets: &Value = &result["offsets"][CLIENT];
	assert!(offsets[PLANTED][UNAVAILABLE].is_string());
	assert!(offsets[WEAPON][UNAVAILABLE].is_string());
	assert_eq!(offsets[RESERVATION]["found"], RESERVATION_SLOT);
	Ok(())
}
