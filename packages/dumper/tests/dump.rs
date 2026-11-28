use anyhow::Result;
use dumper::{
	analysis::{shared::model::AnalysisResult, windows::analyze_all},
	output::Output,
};
use memflow::{
	dummy::{DummyMemory, DummyOs},
	prelude::v1::*,
};
use pelite::{
	image::IMAGE_REL_BASED_DIR64,
	pe64::{Pe, PeFile},
};
use serde_json::Value;
use std::fs;
use tempfile::TempDir;

type TestProcess = <DummyOs as Os>::IntoProcessType;
const MEMORY_BYTES: usize = 0x100_0000;
const CLIENT: &str = "client.dll";
const MODULE_NAMES: &[&str] = &[
	CLIENT,
	"engine2.dll",
	"inputsystem.dll",
	"matchmaking.dll",
	"soundsystem.dll",
	"schemasystem.dll",
];

fn process() -> Result<TestProcess> {
	let bytes: Vec<u8> = include_bytes!("fixtures/mock.pe").to_vec();
	let file: PeFile<'_> = PeFile::from_bytes(&bytes)?;
	let mut image: Vec<u8> = vec![0; file.optional_header().SizeOfImage as usize];
	let header_len: usize = file.optional_header().SizeOfHeaders as usize;
	image[..header_len].copy_from_slice(&bytes[..header_len]);
	for section in file.section_headers() {
		let offset: usize = section.PointerToRawData as usize;
		let rva: usize = section.VirtualAddress as usize;
		let len: usize = section.SizeOfRawData as usize;
		image[rva..rva + len].copy_from_slice(&bytes[offset..offset + len]);
	}
	let mut os: DummyOs = DummyOs::new(DummyMemory::new(MEMORY_BYTES));
	let pid: Pid = os.alloc_process(image.len(), &image);
	let mut process: TestProcess = os.into_process_by_pid(pid)?;
	let base: Address = process.info().address;
	let delta: u64 = base.to_umem().wrapping_sub(file.optional_header().ImageBase);
	file.base_relocs()?.for_each(|rva, kind| {
		if kind == IMAGE_REL_BASED_DIR64 {
			let i: usize = rva as usize;
			let bytes: &mut [u8] = &mut image[i..i + size_of::<u64>()];
			let pointer: u64 = u64::from_le_bytes(bytes.try_into().unwrap());
			bytes.copy_from_slice(&pointer.wrapping_add(delta).to_le_bytes());
		}
	});
	process.write_raw(base, &image).data_part()?;
	for (index, name) in MODULE_NAMES.iter().enumerate() {
		process.proc.modules.push(ModuleInfo {
			address: Address::from(index),
			parent_process: base,
			base,
			size: image.len() as umem,
			name: (*name).into(),
			path: (*name).into(),
			arch: process.info().proc_arch,
		});
	}
	Ok(process)
}

#[test]
fn analyzes_fixture_and_writes_each_format() -> Result<()> {
	let mut process: TestProcess = process()?;
	let result: AnalysisResult = analyze_all(&mut process)?;
	assert!(result.buttons.contains_key("use"));
	assert_eq!(result.interfaces[CLIENT].keys().collect::<Vec<_>>(), ["Example001"]);
	assert_eq!(
		result.interfaces[CLIENT]["Example001"],
		result.offsets[CLIENT]["dwCSGOInput"]
	);
	assert!(result.offsets[CLIENT].contains_key("dwViewAngles"));
	let dir: TempDir = TempDir::new()?;
	let formats: Vec<String> = ["cs", "hpp", "json", "rs", "zig"]
		.into_iter()
		.map(String::from)
		.collect();
	Output::new(&formats, 1, dir.path(), &result)?.dump_all()?;
	let schema: Value = serde_json::from_slice(&fs::read(dir.path().join("client_dll.json"))?)?;
	let player: &Value = &schema[CLIENT]["classes"]["Player"];
	assert_eq!(player["parent"], "Entity");
	assert_eq!(schema[CLIENT]["classes"]["Entity"]["parent"], "Root");
	assert_eq!(schema[CLIENT]["classes"]["Root"]["parent"], Value::Null);
	const SCORE_OFFSET: i32 = 24;
	assert_eq!(player["fields"]["score"], SCORE_OFFSET);
	assert_eq!(player["metadata"][1]["type_name"], "unsignedint");
	let info: Value = serde_json::from_slice(&fs::read(dir.path().join("info.json"))?)?;
	const BUILD_NUMBER: i32 = 1234;
	assert_eq!(info["build_number"], BUILD_NUMBER);
	for (file, expected) in [
		("client_dll.hpp", "enum class State : uint8_t"),
		("client_dll.cs", "public enum State : byte"),
		("client_dll.rs", "Max = u8::MAX"),
		("client_dll.zig", "Max = 0xFF"),
		("buttons.rs", "pub const r#use: usize"),
	] {
		let code: String = fs::read_to_string(dir.path().join(file))?;
		assert!(code.contains(expected), "{file}: {code}");
	}
	Ok(())
}

#[test]
fn missing_modules_produce_empty_results() -> Result<()> {
	let mut process: TestProcess = process()?;
	process.proc.modules.clear();
	let result: AnalysisResult = analyze_all(&mut process)?;
	assert!(result.buttons.is_empty());
	assert!(result.interfaces.is_empty());
	assert!(result.offsets.is_empty());
	assert!(result.schemas.is_empty());
	Ok(())
}
