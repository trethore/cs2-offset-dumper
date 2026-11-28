use super::{ElfModule, MAX_CODE, ModuleReport, SOUND, at, data_address, instance, module, targets, unique};
use anyhow::{Context, Result, ensure};
use memchr::memmem;
use memflow::prelude::v1::{MemoryView, PartialResultExt};
use std::collections::{BTreeSet, btree_set::Intersection};

#[derive(Default)]
pub(super) struct ClientFields {
	angle_fields: BTreeSet<u64>,
	matrix_outputs: BTreeSet<u64>,
	matrices: BTreeSet<u64>,
	pub indices: BTreeSet<u64>,
}

impl ClientFields {
	pub(super) fn scan(&mut self, code: &[u8], rva: u64) {
		// The projection path multiplies the first matrix row by a world position.
		targets(
			code,
			rva,
			b"\xf3\x0f\x10\x05",
			b"\xf3\x0f\x59\x4b\x04\xf3\x0f\x59\x03",
			&mut self.matrices,
		);
		// The render setup passes world-to-clip as its r8 output argument.
		targets(
			code,
			rva,
			b"\x4c\x8d\x05",
			b"\x4c\x89\xee\x48\x8d\x0d",
			&mut self.matrix_outputs,
		);
		// Slot zero uses the inline angle vector unless an input history entry is active.
		fields(
			code,
			b"\x48\x8d\x97",
			b"\x85\xc0\x74\x1a\x83\xe8\x01\x48\x98\x48\x69\xc0",
			&mut self.angle_fields,
		);
		// Match the Windows key's increment in the entity-add callback after the handle range check.
		fields(
			code,
			b"\x66\x81\xfa\xff\x3f\x77\x56\x83\x87",
			b"\x01\x48\x85\xf6",
			&mut self.indices,
		);
	}

	pub(super) fn matrix(&self, module: &ElfModule) -> Option<u64> {
		const MATRIX_BYTES: usize = 64;
		let mut matches: Intersection<'_, u64> = self.matrices.intersection(&self.matrix_outputs);
		let rva: u64 = *matches.next()?;
		data_address(module, rva, MATRIX_BYTES).ok()?;
		matches.next().is_none().then_some(rva)
	}

	pub(super) fn angles(&self, module: &ElfModule, input: Option<u64>) -> Option<u64> {
		const ANGLE_BYTES: usize = 12;
		if self.angle_fields.len() != 1 {
			return None;
		}
		let rva: u64 = input?.checked_add(*self.angle_fields.first()?)?;
		data_address(module, rva, ANGLE_BYTES).ok()?;
		Some(rva)
	}
}

fn fields(code: &[u8], prefix: &[u8], tail: &[u8], out: &mut BTreeSet<u64>) {
	for pos in memmem::find_iter(code, prefix) {
		let rest: &[u8] = &code[pos + prefix.len()..];
		let Some((disp, next)) = rest.split_first_chunk::<{ size_of::<i32>() }>() else {
			continue;
		};
		if next.starts_with(tail) {
			out.extend(u64::try_from(i32::from_le_bytes(*disp)));
		}
	}
}

pub(super) fn sound_field(mem: &mut impl MemoryView, report: &ModuleReport) -> Result<u64> {
	const COPY_BYTES: usize = 16;
	let sound: &ElfModule = module(report, SOUND)?;
	let object: u64 = instance(report, SOUND, "SoundSystem001")?;
	let mut fields: BTreeSet<u64> = BTreeSet::new();
	// The view update copies the first two doubles from the argument to this member.
	const START: &[u8] = b"\xf2\x0f\x10\x03\x49\x8d\x7c\x24";
	for seg in &sound.executable_segments {
		ensure!(seg.size <= MAX_CODE, "sound code segment too large");
		let code: Vec<u8> = mem
			.read_raw(at(sound.base, seg.rva)?.into(), usize::try_from(seg.size)?)
			.data()?;
		fields.extend(memmem::find_iter(&code, START).filter_map(|pos| sound_copy(&code[pos + START.len()..])));
	}
	let field: u64 = unique(fields).context("missing or ambiguous sound view update")?;
	data_address(sound, at(object, field)?, COPY_BYTES)?;
	Ok(field)
}

fn sound_copy(rest: &[u8]) -> Option<u64> {
	let (&disp, tail) = rest.split_first()?;
	let (&first, tail) = tail.strip_prefix(b"\xf2\x41\x0f\x11\x44\x24")?.split_first()?;
	let second: u8 = *tail
		.strip_prefix(b"\xf2\x0f\x10\x43\x08\xf2\x41\x0f\x11\x44\x24")?
		.first()?;
	(second <= i8::MAX as u8 && first == disp && second == disp.checked_add(size_of::<u64>() as u8)?)
		.then_some(u64::from(disp))
}
