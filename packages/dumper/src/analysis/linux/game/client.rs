use std::collections::BTreeSet;

use anyhow::{Context, Result, ensure};
use memflow::prelude::v1::{MemoryView, PartialResultExt};

use super::{ButtonMap, ElfModule, MAX_CODE, at, data_address, get, globals, name, sensitivity, targets, unique};

// mov rax,[rip+disp32] followed by either the button head/next getters,
// or the entity lookup's 512-entry chunk selection.
const LOAD: &[u8] = b"\x48\x8b\x05";
const LEA: &[u8] = b"\x48\x8d\x05";
const INPUT_DISPATCH: &[u8] = b"\x89\xd6\x48\x8b\x38\x48\x8b\x07";
const BUTTON_GETTER: &[u8] = b"\xc3\xcc\xcc\xcc\xcc\xcc\xcc\xcc\xcc\x48\x8b\x87\x88\x00\x00\x00\xc3";
const ENTITY_LOOKUP: &[u8] = b"\x41\xc1\xff\x09\x4d\x63\xff\x4a\x8b\x44\xf8\x10";
// Entity-list initialization: normalize the flag in r8b, publish the object
// from rdi to the client slot, then tail-call the shared initializer.
const ENTITY_LIST_STORE: &[u8] = b"\x45\x0f\xb6\xc0\x48\x89\x3d";
const BUTTON_NAME: u64 = 8;
const BUTTON_STATE: u64 = 0x30;
const NEXT_BUTTON: u64 = 0x88;
const MAX_BUTTONS: usize = 256;

pub(super) struct Slots {
	pub state: super::client_state::StateSlots,
	pub buttons: Option<u64>,
	pub global_vars: Result<u64>,
	pub entity: Option<u64>,
	pub controller: Option<u64>,
	pub view_render: Option<u64>,
	pub game_rules: Option<u64>,
	pub sensitivity: Option<(u64, u64)>,
	pub entity_list: Option<u64>,
	pub input: Option<u64>,
	pub angles: Option<u64>,
	pub matrix: Option<u64>,
	pub highest_index: Option<u64>,
}

pub(super) fn scan(mem: &mut impl MemoryView, module: &ElfModule, prediction: Option<u64>) -> Result<Slots> {
	let mut views: super::view::ClientFields = Default::default();
	let mut buttons: BTreeSet<u64> = BTreeSet::new();
	let mut entity: BTreeSet<u64> = BTreeSet::new();
	let mut entity_list: BTreeSet<u64> = BTreeSet::new();
	let mut state: super::client_state::Candidates = super::client_state::Candidates::default();
	let mut controllers: BTreeSet<u64> = BTreeSet::new();
	let mut renderers: BTreeSet<u64> = BTreeSet::new();
	let mut rules: BTreeSet<u64> = BTreeSet::new();
	let mut sensitivity: BTreeSet<(u64, u64)> = BTreeSet::new();
	let mut globals: BTreeSet<(u64, u64)> = BTreeSet::new();
	let mut getters: BTreeSet<u64> = BTreeSet::new();
	for seg in &module.executable_segments {
		ensure!(seg.size <= MAX_CODE, "client code segment too large");
		let bytes: Vec<u8> = mem
			.read_raw(at(module.base, seg.rva)?.into(), usize::try_from(seg.size)?)
			.data()?;
		state.scan(&bytes, seg.rva);
		views.scan(&bytes, seg.rva);
		// Both paths of the local-player getter return a pointer slot. Other
		// split-screen getters have the same shape, so check the pointee's RTTI.
		const CONTROLLER_LOAD: &[u8] = b"\xff\x90\x10\x03\x00\x00\x48\x8b\x05";
		const ALTERNATE_RETURN: &[u8] = b"\x5d\xc3\x0f\x1f\x00\x48\x8b\x05";
		targets(&bytes, seg.rva, CONTROLLER_LOAD, ALTERNATE_RETURN, &mut controllers);
		// Look up the view for the active split-screen slot (-1).
		const VIEW_DISPATCH: &[u8] = b"\xbe\xff\xff\xff\xff\x48\x8b\x38\x48\x8b\x07\xff\x50\x40";
		targets(&bytes, seg.rva, LEA, VIEW_DISPATCH, &mut renderers);
		// Load the rules object and dispatch the entity-handle query through its vtable.
		const RULES_DISPATCH: &[u8] = b"\x8b\x73\x4c\x48\x8b\x38\x48\x8b\x07\xff\x90\xf8\x00\x00\x00";
		targets(&bytes, seg.rva, LEA, RULES_DISPATCH, &mut rules);
		sensitivity::uses(&bytes, seg.rva, &mut sensitivity);
		globals::setters(&bytes, seg.rva, &mut globals);
		targets(&bytes, seg.rva, LOAD, BUTTON_GETTER, &mut buttons);
		targets(&bytes, seg.rva, LOAD, ENTITY_LOOKUP, &mut entity);
		targets(&bytes, seg.rva, ENTITY_LIST_STORE, b"\xe9", &mut entity_list);
		targets(&bytes, seg.rva, LEA, b"\xc3", &mut getters);
	}
	getters.retain(|rva| is_csgo_input(mem, module, *rva).unwrap_or(false));
	buttons.retain(|rva| data_address(module, *rva, size_of::<u64>()).is_ok());
	let input: Option<u64> = unique(getters);
	Ok(Slots {
		state: state.resolve(mem, module, prediction),
		buttons: unique(buttons),
		controller: typed_slot(mem, module, controllers, b"19CCSPlayerController\0"),
		view_render: typed_slot(mem, module, renderers, b"11CViewRender\0"),
		game_rules: unique(rules).filter(|slot| slot_type(mem, module, *slot, b"13C_CSGameRules\0").unwrap_or(false)),
		sensitivity: unique(sensitivity)
			.filter(|(slot, field)| sensitivity::matches(mem, module, *slot, *field).unwrap_or(false)),
		global_vars: globals::verified_slot(mem, module, &globals),
		entity: unique(entity),
		entity_list: unique(entity_list),
		input,
		angles: views.angles(module, input),
		matrix: views.matrix(module),
		highest_index: unique(views.indices),
	})
}
pub(super) fn buttons(mem: &mut impl MemoryView, module: &ElfModule, slot: u64) -> Result<ButtonMap> {
	let mut ptr: u64 = get(mem, data_address(module, slot, size_of::<u64>())?, 0)?;
	ensure!(ptr != 0, "button list not initialized");
	let mut buttons: ButtonMap = ButtonMap::new();
	while ptr != 0 {
		ensure!(buttons.len() < MAX_BUTTONS, "button list too long");
		let rva: u64 = ptr.checked_sub(module.base).context("button outside client")?;
		data_address(module, rva, NEXT_BUTTON as usize + size_of::<u64>())?;
		let mask: u64 = get(mem, ptr, 0)?;
		ensure!(mask.is_power_of_two(), "invalid button mask");
		let name_ptr: u64 = get(mem, ptr, BUTTON_NAME)?;
		let key: String = name(mem, name_ptr)?;
		ensure!(
			buttons.insert(key, at(rva, BUTTON_STATE)?).is_none(),
			"duplicate button or cyclic list"
		);
		ptr = get(mem, ptr, NEXT_BUTTON)?;
	}
	Ok(buttons)
}

fn is_csgo_input(mem: &mut impl MemoryView, module: &ElfModule, rva: u64) -> Result<bool> {
	let vptr: u64 = get(mem, data_address(module, rva, size_of::<u64>())?, 0)?;
	super::has_primary_type(mem, module, vptr, b"10CCSGOInput\0")
}

pub(super) fn input_slot(mem: &mut impl MemoryView, module: &ElfModule, instance: u64) -> Result<u64> {
	let mut slots: BTreeSet<u64> = BTreeSet::new();
	for seg in &module.executable_segments {
		ensure!(seg.size <= MAX_CODE, "input code segment too large");
		let bytes: Vec<u8> = mem
			.read_raw(at(module.base, seg.rva)?.into(), usize::try_from(seg.size)?)
			.data()?;
		targets(&bytes, seg.rva, LEA, INPUT_DISPATCH, &mut slots);
	}
	let rva: u64 = unique(slots).context("missing or ambiguous input dispatch signature")?;
	let ptr: u64 = get(mem, data_address(module, rva, size_of::<u64>())?, 0)?;
	ensure!(
		ptr == at(module.base, instance)?,
		"input dispatch disagrees with registered instance"
	);
	Ok(rva)
}

pub(super) fn typed_slot(
	mem: &mut impl MemoryView,
	module: &ElfModule,
	mut slots: BTreeSet<u64>,
	type_name: &[u8],
) -> Option<u64> {
	slots.retain(|slot| slot_type(mem, module, *slot, type_name).unwrap_or(false));
	unique(slots)
}

fn slot_type(mem: &mut impl MemoryView, module: &ElfModule, rva: u64, type_name: &[u8]) -> Result<bool> {
	let object: u64 = get(mem, data_address(module, rva, size_of::<u64>())?, 0)?;
	let vptr: u64 = get(mem, object, 0)?;
	super::has_primary_type(mem, module, vptr, type_name)
}
