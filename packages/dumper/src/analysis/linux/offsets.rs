use super::{
	CLIENT, ENGINE, ElfModule, Finding, GameOffsets, INPUT, MATCHMAKING, ModuleReport, SCHEMA, SOUND, at, client,
	data_address, engine, get, instance, module, view,
};
use anyhow::{Context, Result, ensure};
use memflow::prelude::v1::MemoryView;
use std::collections::BTreeMap;

pub(super) type ModuleOffsets = BTreeMap<&'static str, Finding<u64>>;

pub(super) fn client_offsets(
	mem: &mut impl MemoryView,
	report: &ModuleReport,
	scans: Result<client::Slots>,
) -> ModuleOffsets {
	let head: Result<u64> = slot(&scans, |s| s.buttons);
	let entity: Result<u64> = slot(&scans, |s| s.entity).and_then(|rva| entity_slot(mem, report, rva));
	let entity_list: Result<u64> = slot(&scans, |s| s.entity_list).and_then(|rva| entity_slot(mem, report, rva));
	BTreeMap::from([
		// Inline client data, not pointer slots.
		("dwViewAngles", slot(&scans, |s| s.angles).into()),
		("dwViewMatrix", slot(&scans, |s| s.matrix).into()),
		(
			"dwGameEntitySystem_highestEntityIndex",
			entity
				.as_ref()
				.ok()
				.and_then(|_| slot(&scans, |s| s.highest_index).ok())
				.context("missing verified entity system or index signature")
				.into(),
		),
		// Direct object RVA.
		("dwCSGOInput", slot(&scans, |s| s.input).into()),
		// RVAs of pointer slots in the client module.
		("dwLocalPlayerController", slot(&scans, |s| s.controller).into()),
		("dwViewRender", slot(&scans, |s| s.view_render).into()),
		("dwGlowManager", slot(&scans, |s| s.state.glow).into()),
		("dwLocalPlayerPawn", slot(&scans, |s| s.state.pawn).into()),
		("dwPlantedC4", slot(&scans, |s| s.state.planted).into()),
		("dwWeaponC4", slot(&scans, |s| s.state.weapon).into()),
		(
			"dwServerConfirmedReservation",
			slot(&scans, |s| s.state.reservation).into(),
		),
		("dwGameRules", slot(&scans, |s| s.game_rules).into()),
		(
			"dwSensitivity",
			slot(&scans, |s| s.sensitivity.map(|(slot, _)| slot)).into(),
		),
		(
			// Byte displacement within the pointed-to convar.
			"dwSensitivity_sensitivity",
			slot(&scans, |s| s.sensitivity.map(|(_, field)| field)).into(),
		),
		("dwGlobalVars", scans.and_then(|s| s.global_vars).into()),
		("dwButtonList", head.into()),
		("dwGameEntitySystem", entity.into()),
		("dwEntityList", entity_list.into()),
	])
}

pub(super) fn collect(
	mem: &mut impl MemoryView,
	report: &ModuleReport,
	client_offsets: ModuleOffsets,
	schema: Result<u64>,
) -> (GameOffsets, Option<u32>) {
	let input_slot: Result<u64> = module(report, INPUT)
		.and_then(|m| client::input_slot(mem, m, instance(report, INPUT, "InputSystemVersion001")?));
	let (engine_offsets, build_number) = engine::offsets(mem, report);
	let mut offsets: GameOffsets = BTreeMap::from([
		(CLIENT, client_offsets),
		(ENGINE, engine_offsets),
		(INPUT, BTreeMap::from([("dwInputSystem", input_slot.into())])),
		(SCHEMA, BTreeMap::from([("dwSchemaSystem", schema.into())])),
	]);
	offsets
		.entry(SOUND)
		.or_default()
		.insert("dwSoundSystem_engineViewData", view::sound_field(mem, report).into());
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
	(offsets, build_number)
}

pub(super) fn slot(scans: &Result<client::Slots>, pick: impl FnOnce(&client::Slots) -> Option<u64>) -> Result<u64> {
	pick(scans.as_ref().map_err(|e| anyhow::anyhow!("{e:#}"))?).context("missing or ambiguous client signature")
}

fn entity_slot(mem: &mut impl MemoryView, report: &ModuleReport, rva: u64) -> Result<u64> {
	const ENTITY_MEMBER: u64 = 0x50;
	let client: &ElfModule = module(report, CLIENT)?;
	let engine: &ElfModule = module(report, ENGINE)?;
	let service: u64 = instance(report, ENGINE, "GameResourceServiceClientV001")?;
	let member: u64 = at(service, ENTITY_MEMBER)?;
	let object: u64 = get(mem, data_address(engine, member, size_of::<u64>())?, 0)?;
	let client_object: u64 = get(mem, data_address(client, rva, size_of::<u64>())?, 0)?;
	ensure!(object != 0, "game entity system is not initialized");
	ensure!(
		object == client_object,
		"client entity slot disagrees with engine resource service"
	);
	Ok(rva)
}
