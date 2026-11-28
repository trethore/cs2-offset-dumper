use super::{ElfModule, data_address, get, rip_target};
use anyhow::Result;
use memchr::memmem;
use memflow::prelude::v1::{MemoryView, PartialResultExt};
use std::collections::BTreeSet;

// In mouse scaling the client saves the zoom factor, loads the convar
// pointer from its handle, then multiplies by the convar's float value.
pub(super) fn uses(bytes: &[u8], rva: u64, candidates: &mut BTreeSet<(u64, u64)>) {
	const SAVE_ZOOM: &[u8] = b"\xf3\x41\x0f\x11\x84\x24";
	const LEA: &[u8] = b"\x48\x8d\x05";
	for pos in memmem::find_iter(bytes, SAVE_ZOOM) {
		let Some(handle) = rip_target(bytes, rva, pos, LEA) else {
			continue;
		};
		let start: usize = pos + SAVE_ZOOM.len() + size_of::<i32>();
		if let Some(pair) = bytes.get(start..).and_then(|code| operands(code, handle)) {
			candidates.insert(pair);
		}
	}
}
fn operands(code: &[u8], handle: u64) -> Option<(u64, u64)> {
	const LOAD_PTR: &[u8] = b"\x48\x8b\x40";
	const MUL_FLOAT: &[u8] = b"\xf3\x0f\x59\x40";
	let (&ptr_disp, rest) = code.strip_prefix(LOAD_PTR)?.split_first()?;
	let (&value_disp, _) = rest.strip_prefix(MUL_FLOAT)?.split_first()?;
	let slot: u64 = handle.checked_add_signed(i64::from(ptr_disp as i8))?;
	Some((slot, u64::try_from(value_disp as i8).ok()?))
}
pub(super) fn matches(mem: &mut impl MemoryView, module: &ElfModule, rva: u64, field: u64) -> Result<bool> {
	const NAME: &[u8] = b"sensitivity\0";
	let object: u64 = get(mem, data_address(module, rva, size_of::<u64>())?, 0)?;
	let name: u64 = get(mem, object, 0)?;
	let bytes: Vec<u8> = mem.read_raw(name.into(), NAME.len()).data()?;
	let value: f32 = get(mem, object, field)?;
	Ok(bytes == NAME && value.is_finite())
}
