use dumper::analysis::shared::model::AnalysisResult;
use std::fs::File;
#[cfg(target_os = "linux")]
use std::path::Path;

use std::str::FromStr;
use std::time::Instant;

use anyhow::{Context, Result};

use clap::Parser;

use log::{LevelFilter, info};

use memflow::prelude::v1::*;

use simplelog::*;

use dumper::{analysis, output::Output};

mod args;
use args::Args;
const INFO_VERBOSITY: u8 = 2;
const DEBUG_VERBOSITY: u8 = 3;
fn main() -> Result<()> {
	let args: Args = Args::parse();

	let level_filter: LevelFilter = match args.verbose {
		0 => LevelFilter::Error,
		1 => LevelFilter::Warn,
		INFO_VERBOSITY => LevelFilter::Info,
		DEBUG_VERBOSITY => LevelFilter::Debug,
		_ => LevelFilter::Trace,
	};

	let mut loggers: Vec<Box<dyn SharedLogger>> = vec![TermLogger::new(
		level_filter,
		Config::default(),
		TerminalMode::Mixed,
		ColorChoice::Auto,
	)];

	// Create the log file by default.
	if !args.no_log_file {
		loggers.push(WriteLogger::new(
			LevelFilter::Info,
			Config::default(),
			File::create("cs2-dumper.log")?,
		));
	}

	CombinedLogger::init(loggers)?;

	let native_linux: bool = cfg!(target_os = "linux") && args.connector.is_none();
	let default_process: &str = if native_linux { "cs2" } else { "cs2.exe" };
	let name: &str = args.process_name.as_deref().unwrap_or(default_process);
	let conn_args: ConnectorArgs = args
		.connector_args
		.map(|s| ConnectorArgs::from_str(&s))
		.transpose()?
		.unwrap_or_default();

	let mut os: OsInstanceArcBox<'static> = match args.connector {
		Some(conn) => {
			let mut inventory: Inventory = Inventory::scan();

			inventory
				.builder()
				.connector(&conn)
				.args(conn_args)
				.os("win32")
				.build()?
		}
		None => {
			#[cfg(any(windows, target_os = "linux"))]
			{
				memflow_native::create_os(&OsArgs::default(), LibArc::default())?
			}
			#[cfg(not(any(windows, target_os = "linux")))]
			{
				anyhow::bail!("no connector specified")
			}
		}
	};

	let mut process: ProcessInstanceArcBox<'_> = os
		.process_by_name(name)
		.with_context(|| format!("cannot open process {name}"))?;

	let now: Instant = Instant::now();
	#[cfg(target_os = "linux")]
	let result: AnalysisResult = if native_linux {
		dump_native_linux(&mut process, &args.output)?
	} else {
		analysis::windows::analyze_all(&mut process)?
	};
	#[cfg(not(target_os = "linux"))]
	let result: AnalysisResult = analysis::windows::analyze_all(&mut process)?;
	let output: Output<'_> = Output::new(&args.file_types, args.indent_size, &args.output, &result)?;

	output.dump_all()?;

	info!("analysis completed in {:.2?}", now.elapsed());

	Ok(())
}

#[cfg(target_os = "linux")]
fn dump_native_linux(process: &mut (impl Process + MemoryView), output_dir: &Path) -> Result<AnalysisResult> {
	// Persist each diagnostic before running the next fallible stage.
	let report: analysis::linux::ModuleReport = analysis::linux::inspect(process)?;
	report.write(output_dir)?;
	let game: analysis::linux::GameDump = analysis::linux::GameDump::inspect(process, &report);
	game.write(output_dir)?;
	println!(
		"Wrote {} ELF modules to {} ({} skipped). Button, supported offset and schema results (including unavailable readers) are in linux_game.json.",
		report.modules.len(),
		output_dir.join("linux_modules.json").display(),
		report.skipped.len()
	);
	game.into_analysis(&report)
}
