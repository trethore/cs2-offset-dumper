#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use std::fs;
use std::io::{BufRead, BufReader};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio, id};

use anyhow::{Context, Result};
use dumper::analysis::linux::{ElfModule, ModuleReport, Registrations, inspect};
use memflow::prelude::v1::*;
use serde_json::Value;
use tempfile::TempDir;

const FACTORY_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/elf_factory.c");
const REGISTRY_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/elf_registrations.S");
const ALIAS_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/elf_aliases.S");
const TARGET_NAME: &str = "elf-target";
const LIBRARY_NAME: &str = "libfixture.so";

fn compile(command: &mut Command) -> Result<()> {
	let build: Output = command.output()?;
	assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
	Ok(())
}

#[derive(Clone, Copy, PartialEq)]
enum Factory {
	Unknown,
	Registry,
	Compact,
	Cycle,
	Aliases,
}

fn inspect_target(link_mode: &str, factory: Factory) -> Result<()> {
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
	let module_name: &str = if factory != Factory::Unknown {
		let mut library: Command = Command::new("cc");
		if factory == Factory::Cycle {
			library.arg("-DCYCLIC_LIST");
		}
		if factory == Factory::Compact {
			library.arg("-DCOMPACT_LIST");
		}
		let source: &str = if factory == Factory::Aliases {
			ALIAS_SOURCE
		} else {
			REGISTRY_SOURCE
		};
		compile(
			library
				.args(["-shared", "-fPIC", source, "-o"])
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
	let result: Result<()> = check_factory(&mut child, module_name, factory);
	drop(child.stdin.take());
	child.wait()?;
	result
}

fn check_factory(child: &mut Child, module_name: &str, factory: Factory) -> Result<()> {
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
	match module.registrations.as_ref().context("missing registration status")? {
		Registrations::Read { entries } if factory == Factory::Aliases => {
			let names: Vec<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
			assert_eq!(names, ["Alias001", "Alias002", "Alias003", "Alias004"]);
			let object: u64 = entries[0].instance_rva.context("missing alias object")?;
			assert!(
				entries
					.iter()
					.all(|entry| entry.callback_rva.is_none() && entry.instance_rva == Some(object))
			);
		}
		Registrations::Read { entries } => {
			assert!(matches!(factory, Factory::Registry | Factory::Compact));
			assert_eq!(
				entries.iter().map(|e| e.name.as_str()).collect::<Vec<&str>>(),
				["Example001", "Other002"]
			);
			assert!(entries[0].instance_rva.is_some());
			if factory == Factory::Compact {
				assert_eq!(entries[0].instance_rva, entries[1].instance_rva);
			} else {
				assert!(entries[1].instance_rva.is_none());
			}
		}
		Registrations::Unavailable { reason } => match factory {
			Factory::Cycle => assert_eq!(reason, "cyclic registration list"),
			Factory::Unknown => assert!(!reason.is_empty()),
			Factory::Registry | Factory::Compact | Factory::Aliases => {
				anyhow::bail!("unexpected registration failure: {reason}")
			}
		},
	}
	Ok(())
}

#[test]
fn factory_rva_matches_runtime_address_in_pie() -> Result<()> {
	inspect_target("-pie", Factory::Unknown)
}

#[test]
fn factory_rva_matches_runtime_address_in_fixed_executable() -> Result<()> {
	inspect_target("-no-pie", Factory::Unknown)
}

#[test]
fn native_cli_writes_selected_exports_and_diagnostic_reports() -> Result<()> {
	let dir: TempDir = TempDir::new()?;
	// Give this process a unique name so the test never opens a user's running game.
	let name: String = format!("elf-inventory-{}", id());
	let output: Output = Command::new(env!("CARGO_BIN_EXE_dumper"))
		.arg0(&name)
		.args(["--file-types", "rs"])
		.arg("--process-name")
		.arg(name)
		.arg("--no-log-file")
		.current_dir(dir.path())
		.output()?;
	assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
	let generated: PathBuf = dir.path().join("output");
	assert!(generated.join("linux_game.json").is_file());
	let report: Value = serde_json::from_slice(&fs::read(generated.join("linux_modules.json"))?)?;
	assert!(
		report["modules"]
			.as_array()
			.context("missing module list")?
			.iter()
			.any(|module| module["name"] == "dumper")
	);
	assert!(!generated.join("offsets.json").exists());
	assert!(generated.join("offsets.rs").is_file());
	let info: Value = serde_json::from_slice(&fs::read(generated.join("info.json"))?)?;
	assert_eq!(info.get("build_number"), Some(&Value::Null));
	assert!(String::from_utf8(output.stdout)?.contains("linux_game.json"));
	Ok(())
}

#[test]
fn factory_rva_matches_runtime_address_in_shared_library() -> Result<()> {
	inspect_target("-pie", Factory::Registry)
}

#[test]
fn rejects_cyclic_registration_list() -> Result<()> {
	inspect_target("-pie", Factory::Cycle)
}

#[test]
fn literal_aliases_share_the_returned_object() -> Result<()> {
	inspect_target("-pie", Factory::Aliases)
}

#[test]
fn compact_list_resolves_initialized_guarded_instance() -> Result<()> {
	inspect_target("-pie", Factory::Compact)
}
