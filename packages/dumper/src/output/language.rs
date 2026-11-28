use super::{Formatter, slugify, zig_ident};
use heck::{AsPascalCase, AsSnakeCase};
use std::fmt::{self, Write};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Language {
	Cs,
	Hpp,
	Rs,
	Zig,
}

impl Language {
	pub(super) fn scope(
		self,
		fmt: &mut Formatter<'_>,
		name: &str,
		body: impl FnOnce(&mut Formatter<'_>) -> fmt::Result,
	) -> fmt::Result {
		let heading: String = match self {
			Self::Cs => format!("public static class {}", AsPascalCase(name)),
			Self::Hpp => format!("namespace {}", AsSnakeCase(name)),
			Self::Rs => format!("pub mod {}", AsSnakeCase(name)),
			Self::Zig => format!("pub const {} = struct", zig_ident(&AsSnakeCase(name).to_string())),
		};
		fmt.block(&heading, self == Self::Zig, body)
	}
	pub(super) fn document(
		self,
		fmt: &mut Formatter<'_>,
		section: &str,
		body: impl FnOnce(&mut Formatter<'_>) -> fmt::Result,
	) -> fmt::Result {
		let dotted_namespace: bool = self == Self::Cs && section != "buttons";
		if dotted_namespace {
			return fmt.block(&format!("namespace CS2Dumper.{}", AsPascalCase(section)), false, body);
		}
		let heading: &str = self.write_header(fmt, section)?;
		fmt.block(heading, self == Self::Zig, |fmt| {
			write_button_module(fmt, section)?;
			self.scope(fmt, section, body)
		})
	}
	fn write_header(self, fmt: &mut Formatter<'_>, section: &str) -> Result<&'static str, fmt::Error> {
		Ok(match self {
			Self::Cs => "namespace CS2Dumper",
			Self::Hpp => {
				writeln!(fmt, "#pragma once\n\n#include <cstddef>\n#include <cstdint>\n")?;
				"namespace cs2_dumper"
			}
			Self::Rs => {
				let attrs: &str = rust_attributes(section);
				writeln!(fmt, "#![allow({attrs})]\n")?;
				"pub mod cs2_dumper"
			}
			Self::Zig => "pub const cs2_dumper = struct",
		})
	}
	pub(super) fn module(
		self,
		fmt: &mut Formatter<'_>,
		name: &str,
		body: impl FnOnce(&mut Formatter<'_>) -> fmt::Result,
	) -> fmt::Result {
		writeln!(fmt, "// Module: {name}")?;
		self.scope(fmt, &slugify(name), body)
	}
	pub(super) fn constant(self, fmt: &mut Formatter<'_>, name: &str, value: u64) -> fmt::Result {
		match self {
			Self::Cs if value > i32::MAX as u64 => {
				writeln!(fmt, "public static readonly nint {name} = unchecked((nint){value:#X});")
			}
			Self::Cs => writeln!(fmt, "public const nint {name} = {value:#X};"),
			Self::Hpp => writeln!(fmt, "constexpr std::ptrdiff_t {name} = {value:#X};"),
			Self::Rs if name == "use" => writeln!(fmt, "pub const r#{name}: usize = {value:#X};"),
			Self::Rs => writeln!(fmt, "pub const {name}: usize = {value:#X};"),
			Self::Zig => writeln!(fmt, "pub const {}: usize = {value:#X};", zig_ident(name)),
		}
	}
}

fn write_button_module(fmt: &mut Formatter<'_>, section: &str) -> fmt::Result {
	if section == "buttons" {
		writeln!(fmt, "// Module: client.dll")?;
	}
	Ok(())
}

fn rust_attributes(section: &str) -> &str {
	if section == "schemas" {
		"non_upper_case_globals, non_camel_case_types, non_snake_case, unused"
	} else {
		"non_upper_case_globals, unused"
	}
}
