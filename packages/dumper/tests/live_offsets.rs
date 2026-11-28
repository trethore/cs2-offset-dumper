#![cfg(windows)]

use std::fs;
use std::path::Path;
const MAP_NAME_OFFSET: u64 = 0x180;
const STRING_LIMIT: usize = 128;
use std::sync::Once;

use serde_json::Value;

use simplelog::*;

use anyhow::Result;
use log::debug;
use memflow::prelude::v1::*;

#[test]
#[ignore = "requires running CS2 and previously dumped output"]
fn build_number() -> Result<()> {
	let mut process = setup()?;

	let engine_base = process.module_by_name("engine2.dll")?.base;

	let offset = read_offset("engine2.dll", "dwBuildNumber").unwrap();

	let build_number: u32 = process.read(engine_base + offset).data_part()?;

	debug!("build number: {}", build_number);

	Ok(())
}

#[test]
#[ignore = "requires running CS2 and previously dumped output"]
fn global_vars() -> Result<()> {
	let mut process = setup()?;

	let client_base = process.module_by_name("client.dll")?.base;

	let offset = read_offset("client.dll", "dwGlobalVars").unwrap();

	let global_vars: u64 = process.read(client_base + offset).data_part()?;

	let map_name_addr = process
		.read_addr64((global_vars + MAP_NAME_OFFSET).into())
		.data_part()?;

	let map_name = process.read_utf8(map_name_addr, STRING_LIMIT).data_part()?;

	debug!("[global vars] map name: \"{}\"", map_name);

	Ok(())
}

#[test]
#[ignore = "requires running CS2 and previously dumped output"]
fn local_controller() -> Result<()> {
	let mut process = setup()?;

	let client_base = process.module_by_name("client.dll")?.base;

	let local_controller_offset = read_offset("client.dll", "dwLocalPlayerController").unwrap();

	let player_name_offset = read_class_field("client.dll", "CBasePlayerController", "m_iszPlayerName").unwrap();

	let local_controller: u64 = process.read(client_base + local_controller_offset).data_part()?;

	let player_name = process
		.read_utf8((local_controller + player_name_offset).into(), STRING_LIMIT)
		.data_part()?;

	debug!("[local controller] name: \"{}\"", player_name);

	Ok(())
}

#[test]
#[ignore = "requires running CS2 and previously dumped output"]
fn local_pawn() -> Result<()> {
	#[derive(Pod)]
	#[repr(C)]
	struct Vector3D {
		x: f32,
		y: f32,
		z: f32,
	}

	let mut process = setup()?;

	let client_base = process.module_by_name("client.dll")?.base;

	let local_player_pawn_offset = read_offset("client.dll", "dwLocalPlayerPawn").unwrap();

	let game_scene_node_offset = read_class_field("client.dll", "C_BaseEntity", "m_pGameSceneNode").unwrap();

	let origin_offset = read_class_field("client.dll", "CGameSceneNode", "m_vecAbsOrigin").unwrap();

	let local_player_pawn: u64 = process.read(client_base + local_player_pawn_offset).data_part()?;

	let game_scene_node: u64 = process
		.read((local_player_pawn + game_scene_node_offset).into())
		.data_part()?;

	let origin: Vector3D = process.read((game_scene_node + origin_offset).into()).data_part()?;

	debug!(
		"[local pawn] origin: {:.2}, y: {:.2}, z: {:.2}",
		origin.x, origin.y, origin.z
	);

	Ok(())
}

#[test]
#[ignore = "requires running CS2 and previously dumped output"]
fn window_size() -> Result<()> {
	let mut process = setup()?;

	let engine_base = process.module_by_name("engine2.dll")?.base;

	let window_width_offset = read_offset("engine2.dll", "dwWindowWidth").unwrap();
	let window_height_offset = read_offset("engine2.dll", "dwWindowHeight").unwrap();

	let window_width: u32 = process.read(engine_base + window_width_offset).data_part()?;

	let window_height: u32 = process.read(engine_base + window_height_offset).data_part()?;

	debug!("window size: {}x{}", window_width, window_height);

	Ok(())
}

fn setup() -> Result<IntoProcessInstanceArcBox<'static>> {
	static LOGGER: Once = Once::new();

	LOGGER.call_once(|| {
		let _already_initialized = SimpleLogger::init(LevelFilter::Trace, Config::default());
	});

	let os = memflow_native::create_os(&OsArgs::default(), LibArc::default())?;

	let process = os.into_process_by_name("cs2.exe")?;

	Ok(process)
}

fn read_class_field(module_name: &str, class_name: &str, field_name: &str) -> Option<u64> {
	let content = fs::read_to_string(
		Path::new(env!("CARGO_MANIFEST_DIR"))
			.join("../../output")
			.join(format!("{}.json", module_name.replace(".", "_"))),
	)
	.ok()?;

	let value: Value = serde_json::from_str(&content).ok()?;

	value
		.get(module_name)?
		.get("classes")?
		.get(class_name)?
		.get("fields")?
		.get(field_name)?
		.as_u64()
}

fn read_offset(module_name: &str, offset_name: &str) -> Option<u64> {
	let content = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../output/offsets.json")).ok()?;
	let value: Value = serde_json::from_str(&content).ok()?;

	let offset = value.get(module_name)?.get(offset_name)?;

	offset.as_u64()
}
