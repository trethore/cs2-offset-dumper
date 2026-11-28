use super::InterfaceMap;
use std::collections::BTreeMap;

use anyhow::Result;

use log::debug;

use memflow::prelude::v1::*;

use pelite::image::{IMAGE_SCN_MEM_EXECUTE, IMAGE_SCN_MEM_READ};
use pelite::pe64::exports::Export;
use pelite::pe64::headers::SectionHeader;
use pelite::pe64::{Pe, PeObject, PeView};

use crate::memory::address;
use crate::source2::InterfaceReg;

pub fn interfaces<P: Process + MemoryView>(process: &mut P) -> Result<InterfaceMap> {
	process
		.module_list()?
		.iter()
		.filter_map(|module| {
			let buf: Vec<u8> = process.read_raw(module.base, module.size as _).data_part().ok()?;

			let view: PeView<'_> = PeView::from_bytes(&buf).ok()?;

			let ci_export: Export<'_> = view.exports().ok()?.by().ok()?.name("CreateInterface").ok()?;

			match ci_export {
				Export::Symbol(symbol) => {
					let list_ptr: Address = address::resolve_rip(process, module.base + symbol).ok()?;
					let list_head: Address = process.read_addr64(list_ptr).data_part().ok()?;

					read_interfaces(process, module, view, list_head)
						.ok()
						.filter(|ifaces| !ifaces.is_empty())
						.map(|ifaces| Ok((module.name.to_string(), ifaces)))
				}
				_ => None,
			}
		})
		.collect()
}

fn read_interfaces(
	mem: &mut impl MemoryView,
	module: &ModuleInfo,
	view: PeView<'_>,
	list_head: Address,
) -> Result<BTreeMap<String, umem>> {
	let mut result: BTreeMap<String, umem> = BTreeMap::new();

	let mut reg_ptr: Pointer64<InterfaceReg> = Pointer64::<InterfaceReg>::from(list_head);

	while !reg_ptr.is_null() {
		let reg: InterfaceReg = mem.read_ptr(reg_ptr).data_part()?;
		let name: String = mem
			.read_utf8_lossy(reg.name.address(), super::MAX_NAME_BYTES)
			.data_part()?;

		let callback: Address = reg.create_fn.address();
		let callback_rva: Option<u32> = callback
			.to_umem()
			.checked_sub(module.base.to_umem())
			.and_then(|rva| rva.try_into().ok());
		if let Some(instance) = callback_rva.and_then(|rva| static_instance(view, rva)) {
			debug!("found {name} at {} + {instance:#x}", module.name);
			result.insert(name, umem::from(instance));
		} else {
			debug!(
				"{name}: callback at {callback:#x} (module {}, RVA {callback_rva:x?}); no verified static instance",
				module.name
			);
		}

		reg_ptr = reg.next;
	}

	Ok(result)
}

// Only a direct address-returning getter identifies static storage. In
// particular, an allocation call's displacement is not an object RVA.
fn static_instance(view: PeView<'_>, callback: u32) -> Option<u32> {
	const LEA: &[u8] = b"\x48\x8d\x05";
	const RET: &[u8] = b"\xc3";
	const GETTER_SIZE: u32 = 8;
	let code: &SectionHeader = view.section_headers().by_rva(callback)?;
	let end: u32 = callback.checked_add(GETTER_SIZE)?;
	let executable_getter: bool = code.Characteristics & IMAGE_SCN_MEM_EXECUTE != 0 && end <= code.virtual_range().end;
	if !executable_getter {
		return None;
	}
	let disp: &[u8] = view
		.image()
		.get(callback as usize..end as usize)?
		.strip_prefix(LEA)?
		.strip_suffix(RET)?;
	let target: u32 = (end - RET.len() as u32).checked_add_signed(i32::from_le_bytes(disp.try_into().ok()?))?;
	let flags: u32 = view.section_headers().by_rva(target)?.Characteristics;
	let readable_data: bool = flags & (IMAGE_SCN_MEM_READ | IMAGE_SCN_MEM_EXECUTE) == IMAGE_SCN_MEM_READ;
	(readable_data && (target as usize) < view.image().len()).then_some(target)
}
