use super::{ElfModule, Finding, ModuleReport, SCHEMA, at, data_address, get, module, name};
use crate::analysis::shared::model::{ClassField, ClassMetadata, EnumMember};
use anyhow::{Context, Result, ensure};
use memflow::prelude::v1::MemoryView;
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};

const SCOPES: u64 = 0x1f0;
const VECTOR_DATA: u64 = 8;
const VECTOR_SIZE: usize = 0x10;
const GLOBAL_SCOPE: u64 = 0x108;
const SCOPE_NAME: u64 = 8;
const CLASS_HASH: u64 = 0x560;
const ENUM_HASH: u64 = 0x4dd0;
const MAX_SCOPES: u32 = 256;
const MAX_BINDINGS: u32 = 8192;
const MAX_MEMBERS: u16 = 4096;
const POINTER: u64 = size_of::<u64>() as u64;

// Linux UtlTsHash includes a larger bucket lock than its Windows counterpart.
const BUCKETS: usize = 256;
const BUCKET_SIZE: usize = 0x48;
const FIRST_UNCOMMITTED: u64 = 0xa0;
const POOL_COUNT: u64 = 0x0c;
const BLOCK_SIZE: u32 = 0x20;
const NODE_NEXT: u64 = 8;
const NODE_VALUE: u64 = 0x10;

const BINDING_NAME: u64 = 8;
const DECLARING_MODULE: u64 = 0x10;
const CLASS_SIZE: u64 = 0x20;
const FIELD_COUNT: u64 = 0x24;
const METADATA_COUNT: u64 = 0x26;
const METADATA: u64 = 0x48;
const METADATA_STRIDE: u64 = 0x10;
const CLASS_FIELDS: u64 = 0x30;
const CLASS_PARENT: u64 = 0x38;
const BASE_BINDING: u64 = 8;
const FIELD_STRIDE: u64 = 0x20;
const FIELD_TYPE: u64 = 8;
const FIELD_OFFSET: u64 = 0x10;
const TYPE_NAME: u64 = 8;
const ENUM_WIDTH: u64 = 0x19;
const ENUM_COUNT: u64 = 0x1c;
const ENUM_MEMBERS: u64 = 0x20;
const MEMBER_STRIDE: u64 = 0x20;
const MEMBER_VALUE: u64 = 8;

#[derive(Debug, Serialize)]
pub struct Scope {
	pub classes: BTreeMap<String, SchemaClass>,
	pub enums: BTreeMap<String, SchemaEnum>,
}
#[derive(Debug, Serialize)]
pub struct SchemaClass {
	pub module: String,
	pub size: u32,
	pub parent: Option<String>,
	pub metadata: Vec<String>,
	pub metadata_values: Vec<ClassMetadata>,
	pub fields: Vec<ClassField>,
}
#[derive(Debug, Serialize)]
pub struct SchemaEnum {
	pub module: String,
	pub width: u8,
	pub members: Vec<EnumMember>,
}

pub(super) fn read(
	mem: &mut impl MemoryView,
	schema: &Result<u64>,
	report: &ModuleReport,
) -> Result<BTreeMap<String, Finding<Scope>>> {
	let instance: u64 = *schema.as_ref().map_err(|e| anyhow::anyhow!("{e:#}"))?;
	let image: &ElfModule = module(report, SCHEMA)?;
	let vector: u64 = data_address(image, at(instance, SCOPES)?, VECTOR_SIZE)?;
	let count: u32 = get(mem, vector, 0)?;
	ensure!((1..=MAX_SCOPES).contains(&count), "invalid scope count: {count}");
	let entries: u64 = get(mem, vector, VECTOR_DATA)?;
	let mut result: BTreeMap<String, Finding<Scope>> = BTreeMap::new();
	for index in 0..count {
		let ptr: u64 = get(mem, entries, u64::from(index) * POINTER)?;
		add_scope(mem, ptr, &mut result)?;
	}
	let first: u64 = get(mem, entries, 0)?;
	let global: u64 = get(mem, first, GLOBAL_SCOPE)?;
	if global != 0 {
		add_scope(mem, global, &mut result)?;
	}

	Ok(result)
}
fn add_scope(mem: &mut impl MemoryView, ptr: u64, result: &mut BTreeMap<String, Finding<Scope>>) -> Result<()> {
	let key: String = name(mem, at(ptr, SCOPE_NAME)?)?;
	ensure!(!result.contains_key(&key), "duplicate scope name");
	result.insert(key, read_scope(mem, ptr).into());
	Ok(())
}
fn read_scope(mem: &mut impl MemoryView, scope: u64) -> Result<Scope> {
	let mut classes: BTreeMap<String, SchemaClass> = BTreeMap::new();
	for binding in bindings(mem, at(scope, CLASS_HASH)?)? {
		let key: String = pointer_name(mem, binding, BINDING_NAME)?;
		let class: SchemaClass = class(mem, binding).with_context(|| format!("class {key}"))?;
		ensure!(classes.insert(key, class).is_none(), "duplicate class name");
	}
	let mut enums: BTreeMap<String, SchemaEnum> = BTreeMap::new();
	for binding in bindings(mem, at(scope, ENUM_HASH)?)? {
		let key: String = pointer_name(mem, binding, BINDING_NAME)?;
		let value: SchemaEnum = enumeration(mem, binding).with_context(|| format!("enum {key}"))?;
		ensure!(enums.insert(key, value).is_none(), "duplicate enum name");
	}
	Ok(Scope { classes, enums })
}
fn pointer_name(mem: &mut impl MemoryView, base: u64, offset: u64) -> Result<String> {
	let ptr: u64 = get(mem, base, offset)?;
	name(mem, ptr)
}
fn bindings(mem: &mut impl MemoryView, hash: u64) -> Result<Vec<u64>> {
	let block: u32 = get(mem, hash, 0)?;
	ensure!(block == BLOCK_SIZE, "unrecognized schema pool layout");
	let count: u32 = get(mem, hash, POOL_COUNT)?;
	ensure!(count <= MAX_BINDINGS, "invalid binding count");
	let mut seen: HashSet<u64> = HashSet::new();
	let mut result: Vec<u64> = Vec::new();
	for i in 0..BUCKETS {
		let mut node: u64 = get(mem, hash, FIRST_UNCOMMITTED + (i * BUCKET_SIZE) as u64)?;
		while node != 0 {
			ensure!(result.len() < count as usize, "schema list exceeds pool count");
			ensure!(seen.insert(node), "duplicate schema node");
			let value: u64 = get(mem, node, NODE_VALUE)?;
			ensure!(get::<u64>(mem, value, 0)? == value, "invalid schema binding");
			result.push(value);
			node = get(mem, node, NODE_NEXT)?;
		}
	}
	ensure!(result.len() == count as usize, "incomplete schema pool");
	Ok(result)
}
fn class(mem: &mut impl MemoryView, binding: u64) -> Result<SchemaClass> {
	let size: u32 = get(mem, binding, CLASS_SIZE)?;
	let count: u16 = get(mem, binding, FIELD_COUNT)?;
	ensure!(count <= MAX_MEMBERS, "invalid field count");
	let base: u64 = get(mem, binding, CLASS_FIELDS)?;
	let mut fields: Vec<ClassField> = Vec::new();
	for index in 0..count {
		let field: u64 = at(base, u64::from(index) * FIELD_STRIDE)?;
		let ty: u64 = get(mem, field, FIELD_TYPE)?;
		let type_name: String = pointer_name(mem, ty, TYPE_NAME)?;
		let offset: i32 = get(mem, field, FIELD_OFFSET)?;
		ensure!(u32::try_from(offset).is_ok_and(|off| off < size), "field outside class");
		fields.push(ClassField {
			name: pointer_name(mem, field, 0)?,
			offset,
			type_name,
		});
	}
	let parent_ptr: u64 = get(mem, binding, CLASS_PARENT)?;
	let parent: Option<String> = if parent_ptr == 0 {
		None
	} else {
		let parent: u64 = get(mem, parent_ptr, BASE_BINDING)?;
		Some(pointer_name(mem, parent, BINDING_NAME)?)
	};
	let count: u16 = get(mem, binding, METADATA_COUNT)?;
	ensure!(count <= MAX_MEMBERS, "invalid metadata count");
	let table: u64 = get(mem, binding, METADATA)?;
	let mut metadata: Vec<String> = Vec::new();
	let mut metadata_values: Vec<ClassMetadata> = Vec::new();
	for i in 0..count {
		let entry: u64 = at(table, u64::from(i) * METADATA_STRIDE)?;
		let tag: String = pointer_name(mem, entry, 0)?;
		let value: u64 = get(mem, entry, POINTER)?;
		if value != 0 {
			metadata_values.push(metadata_value(mem, &tag, value)?);
		}
		metadata.push(tag);
	}

	Ok(SchemaClass {
		module: pointer_name(mem, binding, DECLARING_MODULE)?,
		size,
		parent,
		metadata,
		metadata_values,
		fields,
	})
}
fn metadata_value(mem: &mut impl MemoryView, tag: &str, value: u64) -> Result<ClassMetadata> {
	Ok(match tag {
		"MNetworkChangeCallback" => ClassMetadata::NetworkChangeCallback {
			name: pointer_name(mem, value, 0)?,
		},
		"MNetworkVarNames" => ClassMetadata::NetworkVarNames {
			name: pointer_name(mem, value, 0)?,
			type_name: pointer_name(mem, value, POINTER)?.replace(' ', ""),
		},
		_ => ClassMetadata::Unknown { name: tag.to_owned() },
	})
}

fn enumeration(mem: &mut impl MemoryView, binding: u64) -> Result<SchemaEnum> {
	let width: u8 = get(mem, binding, ENUM_WIDTH)?;
	const ENUM_WIDTHS: &[u8] = &[
		size_of::<u8>() as u8,
		size_of::<u16>() as u8,
		size_of::<u32>() as u8,
		size_of::<u64>() as u8,
	];
	ensure!(ENUM_WIDTHS.contains(&width), "invalid enum width: {width}");
	let count: u16 = get(mem, binding, ENUM_COUNT)?;
	ensure!(count <= MAX_MEMBERS, "invalid enum member count");
	let base: u64 = get(mem, binding, ENUM_MEMBERS)?;
	let mut members: Vec<EnumMember> = Vec::new();
	for index in 0..count {
		let member: u64 = at(base, u64::from(index) * MEMBER_STRIDE)?;
		members.push(EnumMember {
			name: pointer_name(mem, member, 0)?,
			value: get(mem, member, MEMBER_VALUE)?,
		});
	}
	Ok(SchemaEnum {
		module: pointer_name(mem, binding, DECLARING_MODULE)?,
		width,
		members,
	})
}
