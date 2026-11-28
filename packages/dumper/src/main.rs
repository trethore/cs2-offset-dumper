use dumper::analysis::AnalysisResult;
use std::fs::File;

use std::str::FromStr;
use std::time::Instant;

use anyhow::Result;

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
			#[cfg(windows)]
			{
				memflow_native::create_os(&OsArgs::default(), LibArc::default())?
			}
			#[cfg(not(windows))]
			{
				anyhow::bail!("no connector specified")
			}
		}
	};

	let mut process: ProcessInstanceArcBox<'_> = os.process_by_name(&args.process_name)?;

	let now: Instant = Instant::now();

	let result: AnalysisResult = analysis::analyze_all(&mut process)?;
	let output: Output<'_> = Output::new(&args.file_types, args.indent_size, &args.output, &result)?;

	output.dump_all(&mut process)?;

	info!("analysis completed in {:.2?}", now.elapsed());

	Ok(())
}
