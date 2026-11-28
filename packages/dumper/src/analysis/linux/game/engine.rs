use super::{
	ENGINE, ElfModule, Finding, MAX_CODE, ModuleReport, at, data_address, get, has_primary_type, instance, module,
	rip_target, targets, unique,
};
use anyhow::{Context, Result, ensure};
use memchr::memmem;
use memflow::prelude::v1::{MemoryView, PartialResultExt};
use std::collections::{BTreeMap, BTreeSet};

type EngineOffsets = BTreeMap<&'static str, Finding<u64>>;
const WIDTH: &str = "dwWindowWidth";
const HEIGHT: &str = "dwWindowHeight";
const BUILD: &str = "dwBuildNumber";
const MAX_CLIENTS: &str = "dwNetworkGameClient_maxClients";
const SIGNON: &str = "dwNetworkGameClient_signOnState";
const DELTA_TICK: &str = "dwNetworkGameClient_deltaTick";
const BACKGROUND: &str = "dwNetworkGameClient_isBackgroundMap";
const LOCAL_PLAYER: &str = "dwNetworkGameClient_localPlayer";
const MEMBER_KEYS: &[&str] = &[
	SIGNON,
	MAX_CLIENTS,
	CLIENT_TICK,
	SERVER_TICK,
	DELTA_TICK,
	BACKGROUND,
	LOCAL_PLAYER,
];
const CLIENT_TICK: &str = "dwNetworkGameClient_clientTickCount";
const SERVER_TICK: &str = "dwNetworkGameClient_serverTickCount";

fn client_slot(mem: &mut impl MemoryView, report: &ModuleReport) -> Result<u64> {
	// NetworkClientService_001's virtual accessor returns its current game client.
	const GET_CLIENT_INDEX: u64 = 24;
	const PTR: u64 = size_of::<u64>() as u64;
	const GETTER_SIZE: usize = 8;
	let engine: &ElfModule = module(report, ENGINE)?;
	let service: u64 = instance(report, ENGINE, "NetworkClientService_001")?;
	let table: u64 = get(mem, data_address(engine, service, size_of::<u64>())?, 0)?;
	let entry: u64 = at(
		table.checked_sub(engine.base).context("external service vtable")?,
		GET_CLIENT_INDEX * PTR,
	)?;
	let getter: u64 = get(mem, data_address(engine, entry, size_of::<u64>())?, 0)?;
	let rva: u64 = getter.checked_sub(engine.base).context("external client accessor")?;
	ensure!(
		engine.executable_segments.iter().any(|seg| rva
			.checked_sub(seg.rva)
			.and_then(|off| off.checked_add(GETTER_SIZE as u64))
			.is_some_and(|end| end <= seg.size)),
		"client accessor outside engine code"
	);
	let code: Vec<u8> = mem.read_raw(getter.into(), GETTER_SIZE).data()?;
	let disp: u64 = code
		.strip_suffix(b"\xc3")
		.and_then(|load| member(load, b"\x48\x8b\x87"))
		.context("unrecognized client accessor")?;
	let slot: u64 = at(service, disp)?;
	let client: u64 = get(mem, data_address(engine, slot, size_of::<u64>())?, 0)?;
	let vptr: u64 = get(mem, client, 0)?;
	ensure!(
		has_primary_type(mem, engine, vptr, b"18CNetworkGameClient\0")?,
		"unexpected network client type"
	);
	Ok(slot)
}

#[derive(Default)]
struct Candidates {
	build: BTreeSet<u64>,
	window: BTreeSet<(u64, u64)>,
	members: BTreeMap<&'static str, BTreeSet<u64>>,
}

// The field is the disp32 of the load into the printf argument register,
// not the RIP-relative address of the format string.
fn member(bytes: &[u8], opcode: &[u8]) -> Option<u64> {
	let disp: &[u8] = bytes.strip_prefix(opcode)?.get(..size_of::<i32>())?;
	i32::from_le_bytes(disp.try_into().ok()?).try_into().ok()
}

fn format_matches(
	mem: &mut impl MemoryView,
	module: &ElfModule,
	bytes: &[u8],
	rva: u64,
	end: usize,
	lea: &[u8],
	expected: &[u8],
) -> bool {
	let Some(target) = rip_target(bytes, rva, end, lea) else {
		return false;
	};
	let Ok(address) = data_address(module, target, expected.len()) else {
		return false;
	};
	mem.read_raw(address.into(), expected.len())
		.data()
		.is_ok_and(|s| s == expected)
}

struct MemberUse {
	key: &'static str,
	load: &'static [u8],
	load_to_lea: usize,
	format_load: &'static [u8],
	format: &'static [u8],
}

impl MemberUse {
	fn collect(
		&self,
		mem: &mut impl MemoryView,
		module: &ElfModule,
		bytes: &[u8],
		rva: u64,
		values: &mut BTreeSet<u64>,
	) {
		values.extend(memmem::find_iter(bytes, self.format_load).filter_map(|start| {
			let end: usize = start + self.format_load.len() + size_of::<i32>();
			let lea: usize = end - RIP_LOAD_SIZE;
			let load: usize = lea.checked_sub(self.load_to_lea)?;
			let value: u64 = member(&bytes[load..lea], self.load)?;
			(end <= bytes.len() && format_matches(mem, module, bytes, rva, end, self.format_load, self.format))
				.then_some(value)
		}));
	}
}

const RIP_LOAD_SIZE: usize = 7;
const FIELD_LOAD_SIZE: usize = 6;
// The tick trace labels its first two integer arguments "s" (ecx) and "c" (r8d).
const TICK_TRACE: &[u8] = b"[s%5d c%5d t%6.3f] ClientPollNetworking client tick += %d -> %d\n\0";
const TICK_FORMAT_LOAD: &[u8] = b"\x41\x54\xf3\x0f\x5a\xc0\x48\x8d\x15";
const MEMBER_USES: &[MemberUse] = &[
	MemberUse {
		key: SIGNON,
		load: b"\x8b\x97",
		load_to_lea: FIELD_LOAD_SIZE,
		format_load: b"\x48\x8d\x3d",
		format: b"Received signon %i when at %i\n\0",
	},
	MemberUse {
		key: MAX_CLIENTS,
		load: b"\x8b\x8b",
		load_to_lea: FIELD_LOAD_SIZE,
		format_load: b"\x48\x8d\x15",
		format: b"Bad maxclients (%u) from server.\n\0",
	},
	MemberUse {
		key: CLIENT_TICK,
		load: b"\x44\x8b\x83",
		load_to_lea: 83,
		format_load: TICK_FORMAT_LOAD,
		format: TICK_TRACE,
	},
	MemberUse {
		key: SERVER_TICK,
		load: b"\x8b\x8b",
		load_to_lea: 35,
		format_load: TICK_FORMAT_LOAD,
		format: TICK_TRACE,
	},
];

// Capture the member displacement, not the address of the instruction. None
// of these sites needs a connected client or a particular current field value.
fn client_member_uses(bytes: &[u8], members: &mut BTreeMap<&'static str, BTreeSet<u64>>) {
	let sites: &[(&str, &[u8], &[u8])] = &[
		// The uncompressed-packet handler invalidates the delta base with -1.
		(
			DELTA_TICK,
			b"\xff\x50\x60\x84\xc0\x74\x0a\xc7\x83",
			b"\xff\xff\xff\xff\x5b\x41\x5c\x5d\xc3",
		),
		// ProcessServerInfo copies the session configuration's background-map
		// byte (protobuf field 3) into the network client, not the server object.
		(BACKGROUND, b"\x41\x0f\xb6\x45\x72\x88\x83", b"\xe8"),
		// The dispatch indexes the 24-byte split-screen record, loads its
		// player number, and forwards it to the client interface.
		(
			LOCAL_PLAYER,
			b"\x48\x63\xd6\x48\x8d\x14\x52\x8b\xbc\xd7",
			b"\x48\x8b\x10\x4c\x8b\x82",
		),
	];
	for &(key, prefix, suffix) in sites {
		let values = memmem::find_iter(bytes, prefix).filter_map(|pos| {
			let start: usize = pos + prefix.len();
			let end: usize = start + size_of::<i32>();
			bytes.get(end..)?.strip_prefix(suffix)?;
			u64::try_from(i32::from_le_bytes(bytes[start..end].try_into().ok()?)).ok()
		});
		members.entry(key).or_default().extend(values);
	}
}

fn scan(mem: &mut impl MemoryView, module: &ElfModule) -> Result<Candidates> {
	let mut candidates: Candidates = Candidates::default();
	// The PatchVersion parser removes dots, converts the digits, and stores
	// the u32 before copying the original string. ClientVersion is separate.
	const STORE: &[u8] = b"\x89\xc2\x4c\x89\xf6\x49\x83\xc4\x08\x89\x15";
	const COPY: &[u8] = b"\x48\x8d\x3d";
	for seg in &module.executable_segments {
		ensure!(seg.size <= MAX_CODE, "engine code segment too large");
		let bytes: Vec<u8> = mem
			.read_raw(at(module.base, seg.rva)?.into(), usize::try_from(seg.size)?)
			.data()?;
		client_member_uses(&bytes, &mut candidates.members);
		window_uses(&bytes, seg.rva, &mut candidates.window);
		targets(&bytes, seg.rva, STORE, COPY, &mut candidates.build);
		for site in MEMBER_USES {
			site.collect(
				mem,
				module,
				&bytes,
				seg.rva,
				candidates.members.entry(site.key).or_default(),
			);
		}
	}
	Ok(candidates)
}

pub(super) fn offsets(mem: &mut impl MemoryView, report: &ModuleReport) -> (EngineOffsets, Option<u32>) {
	let mut offsets: EngineOffsets = BTreeMap::from([("dwNetworkGameClient", client_slot(mem, report).into())]);
	let scan_result: Result<(&ElfModule, Candidates)> =
		module(report, ENGINE).and_then(|engine| Ok((engine, scan(mem, engine)?)));
	let (engine, mut candidates) = match scan_result {
		Ok(pair) => pair,
		Err(error) => {
			for key in [BUILD, WIDTH, HEIGHT].into_iter().chain(MEMBER_KEYS.iter().copied()) {
				offsets.insert(key, Finding::Unavailable(format!("{error:#}")));
			}
			return (offsets, None);
		}
	};
	for &key in MEMBER_KEYS {
		let disp: Result<u64> = candidates
			.members
			.remove(key)
			.and_then(unique)
			.context("missing or ambiguous network-client member use");
		offsets.insert(key, disp.into());
	}
	let dims: Option<(u64, u64)> = unique(candidates.window);
	for (key, rva) in [(WIDTH, dims.map(|pair| pair.0)), (HEIGHT, dims.map(|pair| pair.1))] {
		let value: Result<u64> = rva.context("missing or ambiguous window-size getter").and_then(|rva| {
			data_address(engine, rva, size_of::<i32>())?;
			Ok(rva)
		});
		offsets.insert(key, value.into());
	}
	let build: Result<(u64, u32)> = read_build(mem, engine, candidates.build);
	let number: Option<u32> = build.as_ref().ok().map(|(_, value)| *value);
	offsets.insert(BUILD, build.map(|(rva, _)| rva).into());
	(offsets, number)
}
fn read_build(mem: &mut impl MemoryView, module: &ElfModule, mut slots: BTreeSet<u64>) -> Result<(u64, u32)> {
	slots.retain(|rva| data_address(module, *rva, size_of::<u32>()).is_ok());
	let rva: u64 = unique(slots).context("missing or ambiguous engine build-number signature")?;
	let value: u32 = get(mem, at(module.base, rva)?, 0)?;
	ensure!(value != 0, "engine build number is not initialized");
	Ok((rva, value))
}

// The fallback path copies two independent RIP-relative i32s to the width
// and height out-parameters. Do not infer the second address by adjacency.
fn window_uses(bytes: &[u8], rva: u64, out: &mut BTreeSet<(u64, u64)>) {
	const WIDTH_STORE_HEIGHT_LOAD: &[u8] = b"\x41\x89\x04\x24\x8b\x05";
	const HEIGHT_STORE_RETURN: &[u8] = b"\x89\x03\x5b\x41\x5c\x5d\xc3";
	const LOAD: &[u8] = b"\x8b\x05";
	for pos in memmem::find_iter(bytes, WIDTH_STORE_HEIGHT_LOAD) {
		let end: usize = pos + WIDTH_STORE_HEIGHT_LOAD.len() + size_of::<i32>();
		if !bytes
			.get(end..)
			.is_some_and(|tail| tail.starts_with(HEIGHT_STORE_RETURN))
		{
			continue;
		}
		if let (Some(w), Some(h)) = (rip_target(bytes, rva, pos, LOAD), rip_target(bytes, rva, end, LOAD)) {
			out.insert((w, h));
		}
	}
}
