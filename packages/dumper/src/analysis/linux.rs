//! Native x86-64 ELF discovery. Factory RVAs are not registered interface instance RVAs.
pub mod game;
mod registrations;
use registrations::Image;
pub use registrations::{InterfaceEntry, Registrations};
use std::collections::HashSet;
use std::fs::{self, File};
use std::ops::Range;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use memflow::prelude::v1::{MemoryView, PartialResultExt, Process};
use object::elf::{ELFMAG, PF_R, PF_X};
use object::read::{ReadCache, elf::ElfFile64};
use object::{
	Architecture, LittleEndian, Object, ObjectSection, ObjectSegment, ObjectSymbol, SegmentFlags, SymbolKind,
};
use procfs::process::{MMPermissions, MMapPath, MemoryMap, Process as ProcProcess};
use rustix::fs::makedev;
use serde::Serialize;

type NativeElf<'a> = ElfFile64<'a, LittleEndian, &'a ReadCache<File>>;
type FileId = ((i32, i32), u64);

#[derive(Serialize)]
pub struct ModuleReport {
	pub modules: Vec<ElfModule>,
	pub skipped: Vec<SkippedModule>,
}

#[derive(Serialize)]
pub struct SkippedModule {
	pub name: String,
	pub reason: String,
}

#[derive(Serialize)]
pub struct ElfModule {
	pub name: String,
	/// Runtime address corresponding to file offset zero.
	pub base: u64,
	pub executable_segments: Vec<ExecutableSegment>,
	pub data_segments: Vec<Range<u64>>,
	pub create_interface_rva: Option<u64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub registrations: Option<Registrations>,
}

#[derive(Serialize)]
pub struct ExecutableSegment {
	pub rva: u64,
	pub size: u64,
}

impl ModuleReport {
	pub fn write(&self, directory: &Path) -> Result<()> {
		fs::create_dir_all(directory)?;
		fs::write(directory.join("linux_modules.json"), serde_json::to_vec_pretty(self)?)?;
		Ok(())
	}
}

pub fn inspect(process: &mut (impl Process + MemoryView)) -> Result<ModuleReport> {
	let pid: u32 = process.info().pid;
	let maps: Vec<MemoryMap> = ProcProcess::new(i32::try_from(pid)?)?
		.maps()
		.with_context(|| format!("cannot read /proc/{pid}/maps; check process access permissions"))?
		.memory_maps;
	let executable: HashSet<FileId> = maps
		.iter()
		.filter(|m| m.perms.contains(MMPermissions::EXECUTE))
		.map(file_id)
		.collect();
	let root: PathBuf = PathBuf::from(format!("/proc/{pid}/root"));
	let mut report: ModuleReport = ModuleReport {
		modules: Vec::new(),
		skipped: Vec::new(),
	};
	for map in &maps {
		let header_mapping: bool =
			map.offset == 0 && map.perms.contains(MMPermissions::READ) && executable.contains(&file_id(map));
		if !header_mapping {
			continue;
		}
		let MMapPath::Path(path) = &map.pathname else {
			continue;
		};
		inspect_mapping(process, &root, path, map, &mut report)?;
	}
	ensure!(
		!report.modules.is_empty(),
		"no readable x86-64 ELF modules found for PID {pid}; check mapped files and process permissions"
	);
	Ok(report)
}

fn file_id(map: &MemoryMap) -> FileId {
	(map.dev, map.inode)
}

fn inspect_mapping(
	mem: &mut impl MemoryView,
	root: &Path,
	path: &Path,
	map: &MemoryMap,
	report: &mut ModuleReport,
) -> Result<()> {
	let base: u64 = map.address.0;
	let name: String = path
		.file_name()
		.context("mapping has no file name")?
		.to_string_lossy()
		.into_owned();
	let mut magic = [0; ELFMAG.len()];
	mem.read_raw_into(base.into(), &mut magic)
		.data()
		.with_context(|| format!("cannot read process memory for {name}; check process access permissions"))?;
	if magic != ELFMAG {
		return Ok(());
	}
	match inspect_file(mem, root, path, map, &name) {
		Ok(module) => report.modules.push(module),
		Err(error) => report.skipped.push(SkippedModule {
			name,
			reason: error.to_string(),
		}),
	}
	Ok(())
}

fn inspect_file(mem: &mut impl MemoryView, root: &Path, path: &Path, map: &MemoryMap, name: &str) -> Result<ElfModule> {
	let file: File = File::open(root.join(path.strip_prefix("/")?))?;
	let meta: fs::Metadata = file.metadata()?;
	let dev: u64 = makedev(map.dev.0.try_into()?, map.dev.1.try_into()?);
	let same_inode: bool = meta.is_file() && meta.ino() == map.inode;
	ensure!(same_inode, "mapped file was replaced");
	let cache: ReadCache<File> = ReadCache::new(file);
	let elf: NativeElf<'_> = ElfFile64::parse(&cache)?;
	ensure!(
		elf.architecture() == Architecture::X86_64,
		"unsupported ELF architecture"
	);
	let origin: u64 = elf
		.segments()
		.find(|segment| segment.file_range().0 == 0)
		.context("missing header load segment")?
		.address();
	// On filesystems such as Btrfs, the device in maps can differ from st_dev.
	if meta.dev() != dev {
		verify_build_id(mem, &elf, map.address.0, origin)?;
	}
	let executable_segments: Vec<ExecutableSegment> = elf
		.segments()
		.filter(|segment| matches!(segment.flags(),SegmentFlags::Elf{p_flags,..} if p_flags.contains(PF_X)))
		.map(|segment| {
			Ok(ExecutableSegment {
				rva: segment
					.address()
					.checked_sub(origin)
					.context("invalid executable segment address")?,
				size: segment.size(),
			})
		})
		.collect::<Result<_>>()?;
	let create_interface_rva: Option<u64> = elf
		.dynamic_symbols()
		.find(|symbol| {
			symbol.is_definition()
				&& symbol.is_global()
				&& symbol.kind() == SymbolKind::Text
				&& symbol.name_bytes() == Ok(b"CreateInterface")
		})
		.and_then(|symbol| symbol.address().checked_sub(origin));
	let data_segments: Vec<Range<u64>> = elf
		.segments()
		.filter(|seg| is_data_segment(seg.flags()))
		.filter_map(|seg| {
			let start: u64 = seg.address().checked_sub(origin)?;
			Some(start..start.checked_add(seg.size())?)
		})
		.collect();
	let registrations: Option<Registrations> = create_interface_rva.map(|rva| {
		registrations::inspect(
			mem,
			&Image {
				base: map.address.0,
				data: &data_segments,
				code: &executable_segments,
			},
			rva,
		)
	});
	Ok(ElfModule {
		name: name.to_owned(),
		base: map.address.0,
		executable_segments,
		data_segments,
		create_interface_rva,
		registrations,
	})
}

fn verify_build_id<'a>(mem: &mut impl MemoryView, elf: &NativeElf<'a>, base: u64, origin: u64) -> Result<()> {
	let note: <NativeElf<'a> as Object<'a>>::Section<'_> = elf
		.section_by_name(".note.gnu.build-id")
		.context("cannot verify mapped file without a build ID")?;
	const MAX_BUILD_ID_NOTE: u64 = 1024;
	ensure!(
		(1..=MAX_BUILD_ID_NOTE).contains(&note.size()),
		"invalid build ID note size"
	);
	let rva: u64 = note.address().checked_sub(origin).context("invalid build ID address")?;
	let address: u64 = base.checked_add(rva).context("invalid module address")?;
	let actual: Vec<u8> = mem.read_raw(address.into(), note.size() as usize).data()?;
	ensure!(actual == note.data()?, "on-disk build ID differs from mapped ELF");
	Ok(())
}

fn is_data_segment(flags: SegmentFlags) -> bool {
	match flags {
		SegmentFlags::Elf { p_flags, .. } => p_flags.contains(PF_R) && !p_flags.contains(PF_X),
		_ => false,
	}
}
