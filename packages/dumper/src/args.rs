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

	/// Windows dump formats. Native Linux writes linux_modules.json and linux_game.json.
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

	/// Directory for generated files, relative to the current working directory unless absolute.
	#[arg(short, long, default_value = "output")]
	pub(super) output: PathBuf,

	/// Process name (default: cs2 on native Linux, cs2.exe for Windows targets).
	#[arg(short, long)]
	pub(super) process_name: Option<String>,

	/// Increase logging verbosity. Can be specified multiple times.
	#[arg(short, long, action = ArgAction::Count)]
	pub(super) verbose: u8,

	/// Prevent creation of the cs2-dumper.log file.
	#[arg(short, long)]
	pub(super) no_log_file: bool,
}
