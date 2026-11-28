use super::{ElfModule, at, client, data_address, get, has_primary_type, rip_target, targets, unique};
use anyhow::{Context, Result, ensure};
use memchr::memmem;
use memflow::prelude::v1::{MemoryView, PartialResultExt};
use std::collections::{BTreeSet, btree_set::Intersection};

pub(super) struct StateSlots {
	pub glow: Option<u64>,
	pub pawn: Option<u64>,
	pub planted: Option<u64>,
	pub weapon: Option<u64>,
	pub reservation: Option<u64>,
}

// Inactive game modes can leave perfectly valid slots empty. Require the
// producer and consumer to refer to the same slot rather than searching heap values.
#[derive(Default)]
struct Evidence {
	producers: BTreeSet<u64>,
	consumers: BTreeSet<u64>,
}

impl Evidence {
	fn agreed(&self) -> Option<u64> {
		let mut common: Intersection<'_, u64> = self.producers.intersection(&self.consumers);
		let value: u64 = *common.next()?;
		common.next().is_none().then_some(value)
	}
}

#[derive(Default)]
pub(super) struct Candidates {
	glow: BTreeSet<u64>,
	pawn: Evidence,
	planted: Evidence,
	weapon: Evidence,
	reservations: BTreeSet<(u64, u64)>,
}

impl Candidates {
	pub(super) fn scan(&mut self, code: &[u8], rva: u64) {
		// The manager's property lookup loads the manager then its list count.
		targets(code, rva, b"\x4c\x8b\x05", b"\x41\x8b\x70\x18\x85\xf6", &mut self.glow);
		// Append this C_C4 to the vector, versus search for this on removal.
		targets(
			code,
			rva,
			b"\x48\x8b\x05",
			b"\x4a\x89\x1c\xe0\x80\xbb",
			&mut self.weapon.producers,
		);
		targets(
			code,
			rva,
			b"\x48\x8b\x15",
			b"\x48\x63\xce\x31\xc0\xeb\x09",
			&mut self.weapon.consumers,
		);
		// Empty-list insertion stores this and clears its two links. The HUD
		// loads the head, tests for null, then checks the bomb-ticking byte.
		targets(
			code,
			rva,
			b"\x66\x0f\xef\xd2\x48\x89\x1d",
			b"\x0f\x11\x93",
			&mut self.planted.producers,
		);
		for pos in memmem::find_iter(code, b"\x4d\x85\xf6\x0f\x84") {
			self.planted.consumers.extend(planted_use(code, rva, pos));
		}
		self.scan_prediction(code);
		for pos in memmem::find_iter(code, RESERVATION_CALL) {
			self.reservations.extend(reservation_site(code, rva, pos));
		}
	}

	fn scan_prediction(&mut self, code: &[u8]) {
		const SAVE: &[u8] = b"\x8b\x45\xcc\x4d\x89\xac\x24";
		const COMPARE: &[u8] = b"\x4d\x39\xac\x24";
		self.pawn
			.producers
			.extend(memmem::find_iter(code, SAVE).filter_map(|pos| {
				let field: &[u8] = &code[pos + SAVE.len()..];
				field.get(size_of::<i32>()..)?.strip_prefix(b"\x41\x89\x84\x24")?;
				displacement(field)
			}));
		for pos in memmem::find_iter(code, COMPARE) {
			self.pawn
				.consumers
				.extend(compared_and_cleared(&code[pos + COMPARE.len()..]));
		}
	}

	pub(super) fn resolve(self, mem: &mut impl MemoryView, module: &ElfModule, prediction: Option<u64>) -> StateSlots {
		let in_data = |slot: &u64| data_address(module, *slot, size_of::<u64>()).is_ok();
		let reservations: BTreeSet<u64> = self
			.reservations
			.into_iter()
			.filter_map(|(slot, ctor)| {
				(in_data(&slot) && reservation_constructor(mem, module, ctor).unwrap_or(false)).then_some(slot)
			})
			.collect();
		StateSlots {
			glow: client::typed_slot(mem, module, self.glow, b"12CGlowManager\0"),
			pawn: prediction.and_then(|obj| prediction_slot(mem, module, obj, self.pawn.agreed()?).ok()),
			planted: self
				.planted
				.agreed()
				.filter(|slot| planted_head(mem, module, *slot).unwrap_or(false)),
			weapon: self.weapon.agreed().filter(in_data),
			reservation: unique(reservations),
		}
	}
}

fn displacement(bytes: &[u8]) -> Option<u64> {
	let disp: i32 = i32::from_le_bytes(bytes.get(..size_of::<i32>())?.try_into().ok()?);
	disp.try_into().ok()
}

fn planted_head(mem: &mut impl MemoryView, module: &ElfModule, slot: u64) -> Result<bool> {
	let obj: u64 = get(mem, data_address(module, slot, size_of::<u64>())?, 0)?;
	if obj == 0 {
		return Ok(true);
	}
	let vptr: u64 = get(mem, obj, 0)?;
	has_primary_type(mem, module, vptr, b"11C_PlantedC4\0")
}

fn planted_use(code: &[u8], rva: u64, pos: usize) -> Option<u64> {
	const TEST_AND_BRANCH: usize = 9;
	let compare: &[u8] = code.get(pos + TEST_AND_BRANCH..)?.strip_prefix(b"\x41\x80\xbe")?;
	compare.get(size_of::<i32>()..)?.strip_prefix(b"\x00")?;
	rip_target(code, rva, pos, b"\x4c\x8b\x35")
}

fn compared_and_cleared(bytes: &[u8]) -> Option<u64> {
	const DISP: usize = size_of::<i32>();
	const CLEAR: &[u8] = b"\x49\xc7\x84\x24";
	let field: u64 = displacement(bytes)?;
	let jump: &[u8] = bytes.get(DISP..)?.strip_prefix(b"\x0f\x84")?;
	let adjacent: &[u8] = jump.get(DISP..)?.strip_prefix(CLEAR)?;
	let slot: &[u8] = adjacent.get(DISP..)?.strip_prefix(&[0; DISP])?.strip_prefix(CLEAR)?;
	slot.get(DISP..)?.strip_prefix(&[0; DISP])?;
	(displacement(adjacent)? == field + size_of::<u64>() as u64 && displacement(slot)? == field).then_some(field)
}

fn prediction_slot(mem: &mut impl MemoryView, module: &ElfModule, obj: u64, field: u64) -> Result<u64> {
	let vptr: u64 = get(mem, data_address(module, obj, size_of::<u64>())?, 0)?;
	ensure!(
		has_primary_type(mem, module, vptr, b"11CPrediction\0")?,
		"unexpected prediction instance"
	);
	let slot: u64 = at(obj, field)?;
	data_address(module, slot, size_of::<u64>())?;
	Ok(slot)
}

const RESERVATION_CALL: &[u8] = b"\x48\x89\xc7\x48\x89\xc3\xe8";
fn reservation_site(code: &[u8], rva: u64, pos: usize) -> Option<(u64, u64)> {
	// Preserve the allocated object in rbx across the constructor and publish
	// it to the global slot. Decode both relocations from this same sequence.
	const RELOAD: &[u8] = b"\x48\x8b\x85";
	const STORE: &[u8] = b"\x48\x89\x1d";
	let call_end: usize = pos + RESERVATION_CALL.len() + size_of::<i32>();
	let rest: &[u8] = code.get(call_end..)?.strip_prefix(RELOAD)?;
	let store_end: usize = call_end + RELOAD.len() + size_of::<i32>() + STORE.len() + size_of::<i32>();
	rest.get(size_of::<i32>()..)?.strip_prefix(STORE)?;
	code.get(store_end..)?.strip_prefix(b"\x48\x8d\x78\xe8")?;
	Some((
		rip_target(code, rva, store_end, STORE)?,
		rip_target(code, rva, call_end, RESERVATION_CALL)?,
	))
}

fn reservation_constructor(mem: &mut impl MemoryView, module: &ElfModule, ctor: u64) -> Result<bool> {
	const PREFIX: &[u8] = b"\x55\x48\x8d\x05";
	const LEN: usize = PREFIX.len() + size_of::<i32>();
	let end: u64 = at(ctor, LEN as u64)?;
	ensure!(
		module
			.executable_segments
			.iter()
			.any(|s| s.rva <= ctor && end - s.rva <= s.size),
		"constructor outside client code"
	);
	let bytes: Vec<u8> = mem.read_raw(at(module.base, ctor)?.into(), LEN).data()?;
	let vtable: u64 = rip_target(&bytes, ctor, LEN, PREFIX).context("unrecognized constructor")?;
	has_primary_type(
		mem,
		module,
		at(module.base, vtable)?,
		b"40CServerConfirmedReservationCheckCallback\0",
	)
}
