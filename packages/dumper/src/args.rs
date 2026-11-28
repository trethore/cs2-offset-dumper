#![cfg_attr(
	dylint_lib = "abos_rust_rules",
	allow(
		explicit_binding_types,
		reason = "clap generates inferred bindings inside its Parser implementation"
	)
)]
use clap::{ArgAction, Parser};
use std::path::PathBuf;
#[derive(Debug, Parser)]
#[command(author, version)]
pub(super) struct Args {
	/// The name of the memflow connector to use.
	#[arg(short, long)]
	pub(super) connector: Option<String>,

	/// Additional arguments to pass to the memflow connector.
	#[arg(short = 'a', long)]
	pub(super) connector_args: Option<String>,

	/// The types of files to generate.
	#[arg(
        short,
        long,
        value_delimiter = ',',
        default_values = ["cs", "hpp", "json", "rs", "zig"]
    )]
	pub(super) file_types: Vec<String>,

	/// The number of spaces to use per indentation level.
	#[arg(short, long, default_value_t = 4)]
	pub(super) indent_size: usize,

	/// The output directory to write the generated files to.
	#[arg(short, long, default_value = "../../output")]
	pub(super) output: PathBuf,

	/// The name of the game process.
	#[arg(short, long, default_value = "cs2.exe")]
	pub(super) process_name: String,

	/// Increase logging verbosity. Can be specified multiple times.
	#[arg(short, long, action = ArgAction::Count)]
	pub(super) verbose: u8,

	/// Prevent creation of the cs2-dumper.log file.
	#[arg(short, long)]
	pub(super) no_log_file: bool,
}
