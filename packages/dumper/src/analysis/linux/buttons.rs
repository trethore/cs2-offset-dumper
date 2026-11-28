use super::{ButtonMap, CLIENT, ElfModule, ModuleReport, at, client, data_address, get, module, name, offsets::slot};
use anyhow::{Context, Result, ensure};
use memflow::prelude::v1::MemoryView;

const BUTTON_NAME: u64 = 8;
const BUTTON_STATE: u64 = 0x30;
const NEXT_BUTTON: u64 = 0x88;
const MAX_BUTTONS: usize = 256;

pub(super) fn inspect(
	mem: &mut impl MemoryView,
	report: &ModuleReport,
	scans: &Result<client::Slots>,
) -> Result<ButtonMap> {
	let module: &ElfModule = module(report, CLIENT)?;
	read_list(mem, module, slot(scans, |s| s.buttons)?)
}

fn read_list(mem: &mut impl MemoryView, module: &ElfModule, slot: u64) -> Result<ButtonMap> {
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
