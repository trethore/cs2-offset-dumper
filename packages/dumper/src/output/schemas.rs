use super::{Formatter, Language, slugify, zig_ident};
use crate::analysis::shared::model::{Class, ClassMetadata, Enum, SchemaMap};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};
use std::fmt::{self, Write};

pub(super) fn write_json(fmt: &mut Formatter<'_>, schemas: &SchemaMap) -> fmt::Result {
	let mut content: BTreeMap<&String, Value> = BTreeMap::new();
	for (module, (classes, enums)) in schemas {
		let classes: BTreeMap<String, Value> = classes.iter().map(class_json).collect();
		let enums: BTreeMap<String, Value> = enums.iter().map(enum_json).collect();
		content.insert(module, json!({"classes":classes,"enums":enums}));
	}
	fmt.write_str(&serde_json::to_string_pretty(&content).map_err(|_| fmt::Error)?)
}
fn class_json(class: &Class) -> (String, Value) {
	let fields: BTreeMap<&String, i32> = class.fields.iter().map(|field| (&field.name, field.offset)).collect();

	let metadata: Vec<Value> = class
		.metadata
		.iter()
		.map(|metadata| match metadata {
			ClassMetadata::NetworkChangeCallback { name } => json!({
				"type": "NetworkChangeCallback",
				"name": name,
			}),
			ClassMetadata::NetworkVarNames { name, type_name } => json!({
				"type": "NetworkVarNames",
				"name": name,
				"type_name": type_name,
			}),
			ClassMetadata::Unknown { name } => json!({
				"type": "Unknown",
				"name": name,
			}),
		})
		.collect();

	(
		slugify(&class.name),
		json!({
			"parent": class.parent_name,
			"fields": fields,
			"metadata": metadata
		}),
	)
}
fn enum_json(enum_: &Enum) -> (String, Value) {
	let members: BTreeMap<&String, i64> = enum_
		.members
		.iter()
		.map(|member| (&member.name, member.value))
		.collect();

	let type_name: &str = match enum_.alignment {
		1 => "uint8",
		U16_BYTES => "uint16",
		U32_BYTES => "uint32",
		U64_BYTES => "uint64",
		_ => "unknown",
	};

	(
		slugify(&enum_.name),
		json!({
			"alignment": enum_.alignment,
			"type": type_name,
			"members": members,
		}),
	)
}
pub(super) fn write_code(fmt: &mut Formatter<'_>, lang: Language, map: &SchemaMap) -> fmt::Result {
	lang.document(fmt, "schemas", |fmt| write_modules(fmt, lang, map))
}
fn write_modules(fmt: &mut Formatter<'_>, lang: Language, map: &SchemaMap) -> fmt::Result {
	for (module, (classes, enums)) in map {
		writeln!(fmt, "// Module: {module}")?;
		writeln!(fmt, "// Class count: {}", classes.len())?;
		writeln!(fmt, "// Enum count: {}", enums.len())?;
		lang.scope(fmt, &slugify(module), |fmt| write_types(fmt, lang, classes, enums))?;
	}
	Ok(())
}
fn write_types(fmt: &mut Formatter<'_>, lang: Language, classes: &[Class], enums: &[Enum]) -> fmt::Result {
	for entry in enums {
		write_enum(fmt, lang, entry)?;
	}
	for class in classes {
		write_class(fmt, lang, class)?;
	}
	Ok(())
}
fn write_class(fmt: &mut Formatter<'_>, lang: Language, class: &Class) -> fmt::Result {
	let parent: String = class
		.parent_name
		.as_deref()
		.map(slugify)
		.unwrap_or_else(|| "None".to_owned());
	writeln!(fmt, "// Parent: {parent}")?;
	writeln!(fmt, "// Field count: {}", class.fields.len())?;
	write_metadata(fmt, &class.metadata)?;
	let name: String = slugify(&class.name);
	let heading: String = match lang {
		Language::Cs => format!("public static class {name}"),
		Language::Hpp => format!("namespace {name}"),
		Language::Rs => format!("pub mod {name}"),
		Language::Zig => format!("pub const {} = struct", zig_ident(&name)),
	};
	fmt.block(&heading, lang == Language::Zig, |fmt| write_fields(fmt, lang, class))
}
fn write_fields(fmt: &mut Formatter<'_>, lang: Language, class: &Class) -> fmt::Result {
	for field in &class.fields {
		let name: &String = &field.name;
		let offset: i32 = field.offset;
		let declaration: String = match lang {
			Language::Cs => format!("public const nint {name}"),
			Language::Hpp => format!("constexpr std::ptrdiff_t {name}"),
			Language::Rs => format!("pub const {name}: usize"),
			Language::Zig => format!("pub const {}: usize", zig_ident(name)),
		};
		writeln!(fmt, "{declaration} = {offset:#X}; // {}", field.type_name)?;
	}
	Ok(())
}
fn write_enum(fmt: &mut Formatter<'_>, lang: Language, entry: &Enum) -> fmt::Result {
	let (cs, unsigned) = match entry.alignment {
		1 => ("byte", "u8"),
		U16_BYTES => ("ushort", "u16"),
		U32_BYTES => ("uint", "u32"),
		U64_BYTES => ("ulong", "u64"),
		_ => return Ok(()),
	};
	let name: String = slugify(&entry.name);
	let cpp: String = format!("uint{}_t", &unsigned[1..]);
	let heading: String = match lang {
		Language::Cs => format!("public enum {name} : {cs}"),
		Language::Hpp => format!("enum class {name} : {cpp}"),
		Language::Rs => format!("#[repr({unsigned})]\npub enum {name}"),
		Language::Zig => format!("pub const {} = enum({unsigned})", zig_ident(&name)),
	};
	writeln!(fmt, "// Alignment: {}", entry.alignment)?;
	writeln!(fmt, "// Member count: {}", entry.size)?;
	fmt.block(&heading, matches!(lang, Language::Hpp | Language::Zig), |fmt| {
		write_members(fmt, lang, entry, cs, unsigned)
	})
}
fn write_members(fmt: &mut Formatter<'_>, lang: Language, entry: &Enum, cs: &str, unsigned: &str) -> fmt::Result {
	let mut seen: HashSet<i64> = HashSet::new();
	let mut lines: Vec<String> = Vec::new();
	for member in &entry.members {
		let duplicate: bool = !seen.insert(member.value) && matches!(lang, Language::Rs | Language::Zig);
		if duplicate {
			continue;
		}
		let value: i64 = member.value;
		let name: String = if lang == Language::Zig {
			zig_ident(&member.name)
		} else {
			member.name.clone()
		};
		let outside_i32: bool = !(0..=i32::MAX as i64).contains(&value);
		let literal: String = match lang {
			Language::Cs if outside_i32 => format!("unchecked(({cs}){value})"),
			Language::Hpp if outside_i32 => format_zig_enum_member_value(-1, unsigned),
			Language::Rs if value == -1 => format!("{unsigned}::MAX"),
			Language::Zig => format_zig_enum_member_value(value, unsigned),
			_ => format!("{value:#X}"),
		};
		lines.push(format!("{name} = {literal}"));
	}
	writeln!(fmt, "{}", lines.join(",\n"))
}
fn write_metadata(fmt: &mut Formatter<'_>, metadata: &[ClassMetadata]) -> fmt::Result {
	if metadata.is_empty() {
		return Ok(());
	}

	writeln!(fmt, "//")?;
	writeln!(fmt, "// Metadata:")?;

	for metadata in metadata {
		match metadata {
			ClassMetadata::NetworkChangeCallback { name } => {
				writeln!(fmt, "// NetworkChangeCallback: {}", name)?;
			}
			ClassMetadata::NetworkVarNames { name, type_name } => {
				writeln!(fmt, "// NetworkVarNames: {} ({})", name, type_name)?;
			}
			ClassMetadata::Unknown { name } => {
				writeln!(fmt, "// {}", name)?;
			}
		}
	}

	Ok(())
}

fn format_zig_enum_member_value(value: i64, type_name: &str) -> String {
	if value >= 0 {
		return format!("{:#X}", value);
	}

	let wrapped_value: u64 = match type_name {
		"u8" => value as u8 as u64,
		"u16" => value as u16 as u64,
		"u32" => value as u32 as u64,
		"u64" => value as u64,
		_ => 0,
	};

	format!("{:#X}", wrapped_value)
}

const U16_BYTES: u8 = 2;

const U32_BYTES: u8 = 4;

const U64_BYTES: u8 = 8;
