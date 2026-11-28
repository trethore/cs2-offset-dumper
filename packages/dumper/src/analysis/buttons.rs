use std::collections::BTreeMap;

use anyhow::{Result, bail};

use log::debug;

use memflow::prelude::v1::*;

use pelite::pattern;
use pelite::pe64::{Pe, PeView};

use crate::source2::KeyButton;

const MAX_BUTTON_NAME_BYTES: usize = 32;
pub type ButtonMap = BTreeMap<String, umem>;

pub fn buttons<P: Process + MemoryView>(process: &mut P) -> Result<ButtonMap> {
	let module: ModuleInfo = process.module_by_name("client.dll")?;

	let buf: Vec<u8> = process.read_raw(module.base, module.size as _).data_part()?;

	let view: PeView<'_> = PeView::from_bytes(&buf)?;

	let mut save = [0; super::PATTERN_CAPTURE_SLOTS];

	if !view
		.scanner()
		.finds_code(pattern!("488b15${'} 4885d2 74? 488b02 4885c0"), &mut save)
	{
		bail!("outdated button list pattern");
	}

	let list_head: Address = process.read_addr64(module.base + save[1]).data_part()?;

	read_buttons(process, &module, list_head)
}

fn read_buttons(mem: &mut impl MemoryView, module: &ModuleInfo, list_head: Address) -> Result<ButtonMap> {
	let mut result: ButtonMap = ButtonMap::new();

	let mut button_ptr: Pointer64<KeyButton> = Pointer64::<KeyButton>::from(list_head);

	while !button_ptr.is_null() {
		let button: KeyButton = mem.read_ptr(button_ptr).data_part()?;
		let name: String = mem
			.read_utf8_lossy(button.name.address(), MAX_BUTTON_NAME_BYTES)
			.data_part()?;

		let state_addr: Address = button_ptr.address() + offset_of!(KeyButton.state);

		if let Some(state_rva) = state_addr.to_umem().checked_sub(module.base.to_umem()) {
			debug!(
				"found \"{}\" at {:#X} ({} + {:#X})",
				name,
				state_addr.to_umem(),
				module.name,
				state_rva
			);

			result.insert(name, state_rva);
		}

		button_ptr = button.next;
	}

	Ok(result)
}
