use super::{ElfModule, at, data_address, get, rip_target};
use anyhow::{Context, Result, ensure};
use memchr::memmem;
use memflow::prelude::v1::MemoryView;
use std::collections::BTreeSet;

const CLOCK_CALLBACK: u64 = 0x28;

// The setter publishes the globals pointer from rsi and installs the client's
// simulation/render-time warning callback in the object before returning.
pub(super) fn setters(bytes: &[u8], rva: u64, candidates: &mut BTreeSet<(u64, u64)>) {
	const LOAD_CALLBACK: &[u8] = b"\x48\x8d\x15";
	const STORE_SLOT: &[u8] = b"\x48\x89\x35";
	const INSTALL_AND_RETURN: &[u8] = b"\x48\x89\x56\x28\xc3";
	for end in memmem::find_iter(bytes, INSTALL_AND_RETURN) {
		let Some(slot) = rip_target(bytes, rva, end, STORE_SLOT) else {
			continue;
		};
		let load_end: usize = end - STORE_SLOT.len() - size_of::<i32>();
		if let Some(callback) = rip_target(bytes, rva, load_end, LOAD_CALLBACK) {
			candidates.insert((slot, callback));
		}
	}
}

pub(super) fn verified_slot(
	mem: &mut impl MemoryView,
	module: &ElfModule,
	candidates: &BTreeSet<(u64, u64)>,
) -> Result<u64> {
	ensure!(candidates.len() == 1, "missing or ambiguous global-vars setter");
	let &(slot, callback) = candidates.first().context("no global-vars setter")?;
	let executable: bool = module
		.executable_segments
		.iter()
		.any(|seg| callback.checked_sub(seg.rva).is_some_and(|offset| offset < seg.size));
	ensure!(executable, "clock callback outside client code");
	let ptr: u64 = get(mem, data_address(module, slot, size_of::<u64>())?, 0)?;
	let installed: u64 = get(mem, ptr, CLOCK_CALLBACK)?;
	ensure!(
		installed == at(module.base, callback)?,
		"global vars clock callback disagrees with setter"
	);
	Ok(slot)
}
