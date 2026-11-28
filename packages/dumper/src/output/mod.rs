use std::collections::BTreeMap;
use std::fmt::{self, Write};
use std::fs;
use std::path::Path;
use std::{path::PathBuf, str::Chars};

use anyhow::{Result, anyhow};

use chrono::{DateTime, Utc};

use memflow::prelude::v1::*;

use serde_json::json;

use formatter::Formatter;

use crate::analysis::*;

use language::Language;
mod formatter;
mod language;

mod schemas;

enum Item<'a> {
	Buttons(&'a ButtonMap),
	Interfaces(&'a InterfaceMap),
	Offsets(&'a OffsetMap),
	Schemas(&'a SchemaMap),
}

impl Item<'_> {
	fn write(&self, fmt: &mut Formatter<'_>, file_type: &str) -> fmt::Result {
		let lang: Language = match file_type {
			"cs" => Language::Cs,
			"hpp" => Language::Hpp,
			"rs" => Language::Rs,
			"zig" => Language::Zig,
			"json" => return self.write_json(fmt),
			_ => return Err(fmt::Error),
		};
		match self {
			Self::Buttons(map) => lang.document(fmt, "buttons", |fmt| write_constants(fmt, lang, map)),
			Self::Interfaces(map) => write_modules(fmt, lang, "interfaces", map),
			Self::Offsets(map) => write_modules(fmt, lang, "offsets", map),
			Self::Schemas(map) => schemas::write_code(fmt, lang, map),
		}
	}
	fn write_json(&self, fmt: &mut Formatter<'_>) -> fmt::Result {
		let content: String = match self {
			Self::Buttons(map) => serde_json::to_string_pretty(&BTreeMap::from([("client.dll", map)])),
			Self::Interfaces(map) => serde_json::to_string_pretty(map),
			Self::Offsets(map) => serde_json::to_string_pretty(map),
			Self::Schemas(map) => return schemas::write_json(fmt, map),
		}
		.map_err(|_| fmt::Error)?;
		fmt.write_str(&content)
	}
}
fn write_constants<T: Copy + Into<u64>>(
	fmt: &mut Formatter<'_>,
	lang: Language,
	map: &BTreeMap<String, T>,
) -> fmt::Result {
	for (name, value) in map {
		lang.constant(fmt, name, (*value).into())?;
	}
	Ok(())
}
fn write_modules<T: Copy + Into<u64>>(
	fmt: &mut Formatter<'_>,
	lang: Language,
	section: &str,
	map: &BTreeMap<String, BTreeMap<String, T>>,
) -> fmt::Result {
	lang.document(fmt, section, |fmt| {
		for (module, values) in map {
			lang.module(fmt, module, |fmt| write_constants(fmt, lang, values))?;
		}
		Ok(())
	})
}
pub struct Output<'a> {
	file_types: &'a [String],
	indent_size: usize,
	out_dir: &'a Path,
	result: &'a AnalysisResult,
	timestamp: DateTime<Utc>,
}

impl<'a> Output<'a> {
	pub fn new(
		file_types: &'a [String],
		indent_size: usize,
		out_dir: &'a Path,
		result: &'a AnalysisResult,
	) -> Result<Self> {
		fs::create_dir_all(out_dir)?;

		Ok(Self {
			file_types,
			indent_size,
			out_dir,
			result,
			timestamp: Utc::now(),
		})
	}

	pub fn dump_all<P: MemoryView + Process>(&self, process: &mut P) -> Result<()> {
		let items: &[(&str, Item<'_>)] = &[
			("buttons", Item::Buttons(&self.result.buttons)),
			("interfaces", Item::Interfaces(&self.result.interfaces)),
			("offsets", Item::Offsets(&self.result.offsets)),
		];

		for (file_name, item) in items {
			self.dump_item(file_name, item)?;
		}

		self.dump_schemas()?;
		self.dump_info(process)?;

		Ok(())
	}

	fn dump_info<P: MemoryView + Process>(&self, process: &mut P) -> Result<()> {
		let file_path: PathBuf = self.out_dir.join("info.json");

		let build_number: u32 = self
			.result
			.offsets
			.iter()
			.find_map(|(module_name, offsets)| {
				let module: ModuleInfo = process.module_by_name(module_name).ok()?;
				let offset: &u32 = offsets.iter().find(|(name, _)| *name == "dwBuildNumber")?.1;

				process.read::<u32>(module.base + offset).data_part().ok()
			})
			.ok_or(anyhow!("failed to read build number"))?;

		let content: String = serde_json::to_string_pretty(&json!({
			"timestamp": self.timestamp.to_rfc3339(),
			"build_number": build_number,
		}))?;

		fs::write(&file_path, &content)?;

		Ok(())
	}

	fn dump_item(&self, file_name: &str, item: &Item<'_>) -> Result<()> {
		for file_type in self.file_types {
			self.dump_file(file_name, item, file_type)?;
		}

		Ok(())
	}

	fn dump_file(&self, file_name: &str, item: &Item<'_>, file_type: &str) -> Result<()> {
		let mut out: String = String::new();
		let mut fmt: Formatter<'_> = Formatter::new(&mut out, self.indent_size);

		if file_type != "json" {
			self.write_banner(&mut fmt)?;
		}

		item.write(&mut fmt, file_type)?;

		let file_path: PathBuf = self.out_dir.join(format!("{}.{}", file_name, file_type));

		fs::write(&file_path, out)?;
		Ok(())
	}

	fn dump_schemas(&self) -> Result<()> {
		for (module_name, (classes, enums)) in &self.result.schemas {
			let map: SchemaMap = SchemaMap::from([(module_name.clone(), (classes.clone(), enums.clone()))]);

			self.dump_item(&slugify(module_name), &Item::Schemas(&map))?;
		}

		Ok(())
	}

	fn write_banner(&self, fmt: &mut Formatter<'_>) -> Result<()> {
		writeln!(fmt, "// Generated using https://github.com/a2x/cs2-dumper")?;
		writeln!(fmt, "// {}\n", self.timestamp)?;

		Ok(())
	}
}

#[inline]
fn slugify(input: &str) -> String {
	input.replace(|c: char| !c.is_alphanumeric(), "_")
}

#[inline]
fn zig_ident(input: &str) -> String {
	let is_plain_identifier: bool = is_zig_identifier(input) && !is_zig_keyword(input);
	if is_plain_identifier {
		input.to_owned()
	} else {
		let escaped: String = input.replace('\\', "\\\\").replace('"', "\\\"");

		format!("@\"{}\"", escaped)
	}
}

#[inline]
fn is_zig_identifier(input: &str) -> bool {
	let mut chars: Chars<'_> = input.chars();

	match chars.next() {
		Some('_') => {}
		Some(c) if c.is_ascii_alphabetic() => {}
		_ => return false,
	}

	chars.all(|c| c == '_' || c.is_ascii_alphanumeric())
}

#[inline]
fn is_zig_keyword(input: &str) -> bool {
	matches!(
		input,
		"addrspace"
			| "align"
			| "allowzero"
			| "and"
			| "anyframe"
			| "anytype"
			| "asm"
			| "async"
			| "await"
			| "break"
			| "callconv"
			| "catch"
			| "comptime"
			| "const"
			| "continue"
			| "defer"
			| "else"
			| "enum"
			| "errdefer"
			| "error"
			| "export"
			| "extern"
			| "false"
			| "fn"
			| "for"
			| "if"
			| "inline"
			| "linksection"
			| "noalias"
			| "noinline"
			| "nosuspend"
			| "null"
			| "opaque"
			| "or"
			| "orelse"
			| "packed"
			| "pub"
			| "resume"
			| "return"
			| "struct"
			| "suspend"
			| "switch"
			| "test"
			| "threadlocal"
			| "true"
			| "try"
			| "union"
			| "unreachable"
			| "usingnamespace"
			| "var"
			| "volatile"
			| "while"
	)
}
