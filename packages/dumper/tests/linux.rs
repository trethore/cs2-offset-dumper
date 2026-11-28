#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use std::fs;
use std::io::{BufRead, BufReader};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio, id};

use anyhow::{Context, Result};
use dumper::analysis::linux::{ElfModule, ModuleReport, inspect};
use memflow::prelude::v1::*;
use serde_json::Value;
use tempfile::TempDir;

const FACTORY_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/elf_factory.c");
const TARGET_NAME: &str = "elf-target";
const LIBRARY_NAME: &str = "libfixture.so";

fn compile(command: &mut Command) -> Result<()> {
	let build: Output = command.output()?;
	assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
	Ok(())
}

fn inspect_target(link_mode: &str, shared_factory: bool) -> Result<()> {
	let dir: TempDir = TempDir::new()?;
	let target: PathBuf = dir.path().join(TARGET_NAME);
	let mut cc: Command = Command::new("cc");
	cc.args([
		link_mode,
		"-fPIC",
		"-rdynamic",
		concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/elf_target.c"),
	])
	.arg("-o")
	.arg(&target);
	let module_name: &str = if shared_factory {
		compile(
			Command::new("cc")
				.args(["-shared", "-fPIC", FACTORY_SOURCE, "-o"])
				.arg(dir.path().join(LIBRARY_NAME)),
		)?;
		cc.arg("-L").arg(dir.path()).args(["-lfixture", "-Wl,-rpath,$ORIGIN"]);
		LIBRARY_NAME
	} else {
		cc.arg(FACTORY_SOURCE);
		TARGET_NAME
	};
	compile(&mut cc)?;
	let mut child: Child = Command::new(&target)
		.stdin(Stdio::piped())
		.stdout(Stdio::piped())
		.spawn()?;
	let result: Result<()> = check_factory(&mut child, module_name);
	drop(child.stdin.take());
	child.wait()?;
	result
}

fn check_factory(child: &mut Child, module_name: &str) -> Result<()> {
	let mut line: String = String::new();
	BufReader::new(child.stdout.as_mut().context("missing fixture stdout")?).read_line(&mut line)?;
	const HEX: u32 = 16;
	let actual: u64 = u64::from_str_radix(line.trim(), HEX)?;
	let mut os: OsInstanceArcBox<'static> = memflow_native::create_os(&OsArgs::default(), LibArc::default())?;
	let mut process: ProcessInstanceArcBox<'_> = os.process_by_pid(child.id())?;
	let report: ModuleReport = inspect(&mut process)?;
	let module: &ElfModule = report
		.modules
		.iter()
		.find(|module| module.name == module_name)
		.context("missing fixture module")?;
	let rva: u64 = module.create_interface_rva.context("missing fixture export")?;
	assert_eq!(module.base + rva, actual);
	assert!(
		module
			.executable_segments
			.iter()
			.any(|seg| (seg.rva..seg.rva + seg.size).contains(&rva))
	);
	Ok(())
}

#[test]
fn factory_rva_matches_runtime_address_in_pie() -> Result<()> {
	inspect_target("-pie", false)
}

#[test]
fn factory_rva_matches_runtime_address_in_fixed_executable() -> Result<()> {
	inspect_target("-no-pie", false)
}

#[test]
fn native_cli_writes_inventory_not_windows_dumps() -> Result<()> {
	let dir: TempDir = TempDir::new()?;
	// Give this process a unique name so the test never opens a user's running game.
	let name: String = format!("elf-inventory-{}", id());
	let output: Output = Command::new(env!("CARGO_BIN_EXE_dumper"))
		.arg0(&name)
		.arg("--process-name")
		.arg(name)
		.arg("--no-log-file")
		.arg("--output")
		.arg(dir.path())
		.output()?;
	assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
	let report: Value = serde_json::from_slice(&fs::read(dir.path().join("linux_modules.json"))?)?;
	assert!(
		report["modules"]
			.as_array()
			.context("missing module list")?
			.iter()
			.any(|module| module["name"] == "dumper")
	);
	assert!(!dir.path().join("offsets.json").exists());
	assert!(String::from_utf8(output.stdout)?.contains("not yet supported"));
	Ok(())
}

#[test]
fn factory_rva_matches_runtime_address_in_shared_library() -> Result<()> {
	inspect_target("-pie", true)
}
