use std::collections::BTreeSet;

use anyhow::{Context, Result, ensure};
use memchr::memmem;
use memflow::prelude::v1::{MemoryView, PartialResultExt};

use super::{ButtonMap, ElfModule, at, data_address, get, name};

// mov rax,[rip+disp32] followed by either the button head/next getters,
// or the entity lookup's 512-entry chunk selection.
const LOAD: &[u8] = b"\x48\x8b\x05";
const LEA: &[u8] = b"\x48\x8d\x05";
const INPUT_DISPATCH: &[u8] = b"\x89\xd6\x48\x8b\x38\x48\x8b\x07";
const BUTTON_GETTER: &[u8] = b"\xc3\xcc\xcc\xcc\xcc\xcc\xcc\xcc\xcc\x48\x8b\x87\x88\x00\x00\x00\xc3";
const ENTITY_LOOKUP: &[u8] = b"\x41\xc1\xff\x09\x4d\x63\xff\x4a\x8b\x44\xf8\x10";
const MAX_CODE: u64 = 0x1000_0000;
const BUTTON_NAME: u64 = 8;
const BUTTON_STATE: u64 = 0x30;
const NEXT_BUTTON: u64 = 0x88;
const MAX_BUTTONS: usize = 256;

pub(super) struct Slots {
	pub buttons: Option<u64>,
	pub entity: Option<u64>,
	pub input: Option<u64>,
}

pub(super) fn scan(mem: &mut impl MemoryView, module: &ElfModule) -> Result<Slots> {
	let mut buttons: BTreeSet<u64> = BTreeSet::new();
	let mut entity: BTreeSet<u64> = BTreeSet::new();
	let mut getters: BTreeSet<u64> = BTreeSet::new();
	for seg in &module.executable_segments {
		ensure!(seg.size <= MAX_CODE, "client code segment too large");
		let bytes: Vec<u8> = mem
			.read_raw(at(module.base, seg.rva)?.into(), usize::try_from(seg.size)?)
			.data()?;
		targets(&bytes, seg.rva, LOAD, BUTTON_GETTER, &mut buttons);
		targets(&bytes, seg.rva, LOAD, ENTITY_LOOKUP, &mut entity);
		targets(&bytes, seg.rva, LEA, b"\xc3", &mut getters);
	}
	getters.retain(|rva| is_csgo_input(mem, module, *rva).unwrap_or(false));
	buttons.retain(|rva| data_address(module, *rva, size_of::<u64>()).is_ok());
	Ok(Slots {
		buttons: unique(buttons),
		entity: unique(entity),
		input: unique(getters),
	})
}
fn unique(slots: BTreeSet<u64>) -> Option<u64> {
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

// Under the Itanium C++ ABI the two words before a primary vtable address
// point are the offset-to-top and type_info pointer, respectively.
fn is_csgo_input(mem: &mut impl MemoryView, module: &ElfModule, rva: u64) -> Result<bool> {
	const PTR: u64 = size_of::<u64>() as u64;
	const VTABLE_HEADER: u64 = 0x10;
	const TYPE: &[u8] = b"10CCSGOInput\0";
	let vptr: u64 = get(mem, data_address(module, rva, size_of::<u64>())?, 0)?;
	let vtable: u64 = vptr
		.checked_sub(module.base)
		.and_then(|o| o.checked_sub(VTABLE_HEADER))
		.context("not a client vtable")?;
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
		.read_raw(data_address(module, name_rva, TYPE.len())?.into(), TYPE.len())
		.data()?;
	Ok(bytes == TYPE)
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
