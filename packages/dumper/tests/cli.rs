use anyhow::Result;
use std::process::{Command, Output};
use tempfile::TempDir;

#[test]
fn help_lists_available_options() -> Result<()> {
	let output: Output = Command::new(env!("CARGO_BIN_EXE_dumper")).arg("--help").output()?;
	assert!(output.status.success());
	assert!(String::from_utf8(output.stdout)?.contains("--process-name"));
	Ok(())
}
#[test]
fn unavailable_connector_fails_after_creating_log() -> Result<()> {
	let dir: TempDir = TempDir::new()?;
	let output: Output = Command::new(env!("CARGO_BIN_EXE_dumper"))
		.current_dir(dir.path())
		.args([
			"-vvvv",
			"--connector",
			"missing-test-connector",
			"--connector-args",
			"example=1",
		])
		.output()?;
	assert!(!output.status.success());
	assert!(dir.path().join("cs2-dumper.log").is_file());
	Ok(())
}

#[test]
fn no_log_file_works_at_each_verbosity() -> Result<()> {
	let dir: TempDir = TempDir::new()?;
	for verbose in ["", "-v", "-vv", "-vvv"] {
		let mut command: Command = Command::new(env!("CARGO_BIN_EXE_dumper"));
		command.current_dir(dir.path()).arg("--no-log-file");
		if !verbose.is_empty() {
			command.arg(verbose);
		}
		// A nonexistent process keeps the native Windows path independent of an installed game.
		let output: Output = command.args(["--process-name", "nonexistent-test-process"]).output()?;
		assert!(!output.status.success());
		assert!(!dir.path().join("cs2-dumper.log").exists());
	}
	Ok(())
}
