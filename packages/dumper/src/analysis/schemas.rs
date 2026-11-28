use std::collections::BTreeMap;
use std::ffi::CStr;

use anyhow::{Result, bail};

use log::debug;

use memflow::prelude::v1::*;

use pelite::pattern;
use pelite::pe64::{Pe, PeView};

use serde::{Deserialize, Serialize};

use crate::source2::*;

pub type SchemaMap = BTreeMap<String, (Vec<Class>, Vec<Enum>)>;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub enum ClassMetadata {
	Unknown { name: String },
	NetworkChangeCallback { name: String },
	NetworkVarNames { name: String, type_name: String },
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Class {
	pub name: String,
	pub module_name: String,
	pub parent_name: Option<String>,
	pub metadata: Vec<ClassMetadata>,
	pub fields: Vec<ClassField>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ClassField {
	pub name: String,
	pub type_name: String,
	pub offset: i32,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Enum {
	pub name: String,
	pub alignment: u8,
	pub size: u16,
	pub members: Vec<EnumMember>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct EnumMember {
	pub name: String,
	pub value: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct TypeScope {
	pub module_name: String,
	pub classes: Vec<Class>,
	pub enums: Vec<Enum>,
}

pub fn schemas<P: Process + MemoryView>(process: &mut P) -> Result<SchemaMap> {
	let schema_system: SchemaSystem = read_schema_system(process)?;
	let type_scopes: Vec<TypeScope> = read_type_scopes(process, &schema_system)?;

	Ok(type_scopes
		.into_iter()
		.map(|type_scope| (type_scope.module_name, (type_scope.classes, type_scope.enums)))
		.collect())
}

fn read_class_binding(mem: &mut impl MemoryView, binding_ptr: Pointer64<SchemaClassBinding>) -> Result<Class> {
	let binding: SchemaClassBinding = mem.read_ptr(binding_ptr).data_part()?;

	let module_name: String = mem
		.read_utf8_lossy(binding.module_name.address(), super::MAX_NAME_BYTES)
		.data_part()
		.map(|m| format!("{}.dll", m))?;

	let name: String = mem
		.read_utf8_lossy(binding.name.address(), super::MAX_NAME_BYTES)
		.data_part()?;

	if name.is_empty() {
		bail!("invalid class name");
	}

	let parent_name: Option<String> = binding.base_classes.non_null().and_then(|ptr| {
		let base_class: SchemaBaseClassInfoData = mem.read_ptr(ptr).data_part().ok()?;
		let parent_class: SchemaBaseClass = mem.read_ptr(base_class.class).data_part().ok()?;

		let parent_name: String = mem
			.read_utf8_lossy(parent_class.name.address(), super::MAX_NAME_BYTES)
			.data_part()
			.ok()?;

		(!parent_name.is_empty()).then_some(parent_name)
	});

	let fields: Vec<ClassField> = read_class_binding_fields(mem, &binding)?;
	let metadata: Vec<ClassMetadata> = read_class_binding_metadata(mem, &binding)?;

	Ok(Class {
		name,
		module_name,
		parent_name,
		metadata,
		fields,
	})
}

fn read_class_binding_fields(mem: &mut impl MemoryView, binding: &SchemaClassBinding) -> Result<Vec<ClassField>> {
	if binding.fields.is_null() {
		return Ok(Vec::new());
	}

	(0..binding.field_count).try_fold(Vec::new(), |mut acc, i| {
		let field: SchemaClassFieldData = mem.read_ptr(binding.fields.at(i as _)).data_part()?;

		if field.r#type.is_null() {
			return Ok(acc);
		}

		let name: String = mem
			.read_utf8_lossy(field.name.address(), super::MAX_NAME_BYTES)
			.data_part()?;
		let r#type: SchemaType = mem.read_ptr(field.r#type).data_part()?;

		let type_name: String = mem
			.read_utf8_lossy(r#type.name.address(), super::MAX_NAME_BYTES)
			.data_part()?
			.replace(" ", "");

		acc.push(ClassField {
			name,
			type_name,
			offset: field.offset,
		});

		Ok(acc)
	})
}

fn read_class_binding_metadata(mem: &mut impl MemoryView, binding: &SchemaClassBinding) -> Result<Vec<ClassMetadata>> {
	if binding.static_metadata.is_null() {
		return Ok(Vec::new());
	}

	(0..binding.static_metadata_count).try_fold(Vec::new(), |mut acc, i| {
		let metadata: SchemaMetadataEntryData = mem.read_ptr(binding.static_metadata.at(i as _)).data_part()?;

		if metadata.network_value.is_null() {
			return Ok(acc);
		}

		let name: String = mem
			.read_utf8_lossy(metadata.name.address(), super::MAX_NAME_BYTES)
			.data_part()?;

		let value_addr: Address = metadata.network_value.address();

		let metadata: ClassMetadata = match name.as_str() {
			"MNetworkChangeCallback" => {
				let name_ptr: Address = mem.read_addr64(value_addr).data_part()?;
				let name: String = mem.read_utf8_lossy(name_ptr, super::MAX_NAME_BYTES).data_part()?;

				ClassMetadata::NetworkChangeCallback { name }
			}
			"MNetworkVarNames" => {
				let var_value: SchemaVarName = mem.read(value_addr).data_part()?;

				let name: String = mem
					.read_utf8_lossy(var_value.name.address(), super::MAX_NAME_BYTES)
					.data_part()?;

				let type_name: String = mem
					.read_utf8_lossy(var_value.type_name.address(), super::MAX_NAME_BYTES)
					.data_part()?
					.replace(" ", "");

				ClassMetadata::NetworkVarNames { name, type_name }
			}
			_ => ClassMetadata::Unknown { name },
		};

		acc.push(metadata);

		Ok(acc)
	})
}

fn read_enum_binding(mem: &mut impl MemoryView, binding_ptr: Pointer64<SchemaEnumBinding>) -> Result<Enum> {
	let binding: SchemaEnumBinding = mem.read_ptr(binding_ptr).data_part()?;

	let name: String = mem
		.read_utf8_lossy(binding.name.address(), super::MAX_NAME_BYTES)
		.data_part()?;

	if name.is_empty() {
		bail!("invalid enum name");
	}

	let members: Vec<EnumMember> = read_enum_binding_members(mem, &binding)?;

	Ok(Enum {
		name,
		alignment: binding.alignment,
		size: binding.enumerator_count,
		members,
	})
}

fn read_enum_binding_members(mem: &mut impl MemoryView, binding: &SchemaEnumBinding) -> Result<Vec<EnumMember>> {
	if binding.enumerators.is_null() {
		return Ok(Vec::new());
	}

	(0..binding.enumerator_count).try_fold(Vec::new(), |mut acc, i| {
		let r#enum: SchemaEnumeratorInfoData = mem.read_ptr(binding.enumerators.at(i as _)).data_part()?;

		let name: String = mem
			.read_utf8_lossy(r#enum.name.address(), super::MAX_NAME_BYTES)
			.data_part()?;

		acc.push(EnumMember {
			name,
			value: r#enum.value as i64,
		});

		Ok(acc)
	})
}

fn read_schema_system<P: Process + MemoryView>(process: &mut P) -> Result<SchemaSystem> {
	let module: ModuleInfo = process.module_by_name("schemasystem.dll")?;

	let buf: Vec<u8> = process.read_raw(module.base, module.size as _).data_part()?;

	let view: PeView<'_> = PeView::from_bytes(&buf)?;

	let mut save = [0; super::PATTERN_CAPTURE_SLOTS];

	if !view.scanner().finds_code(pattern!("4c8d35${'} 0f2845"), &mut save) {
		bail!("outdated schema system pattern");
	}

	let schema_system: SchemaSystem = process.read(module.base + save[1]).data_part()?;

	if schema_system.registration_count == 0 {
		bail!("no schema registrations");
	}

	Ok(schema_system)
}

fn read_type_scopes(mem: &mut impl MemoryView, schema_system: &SchemaSystem) -> Result<Vec<TypeScope>> {
	let type_scopes: &SchemaScopeVector = &schema_system.type_scopes;

	(0..type_scopes.count).try_fold(Vec::new(), |mut acc, i| {
		let type_scope_ptr: Pointer64<SchemaSystemTypeScope> = type_scopes.element(mem, i as _)?;
		let type_scope: SchemaSystemTypeScope = mem.read_ptr(type_scope_ptr).data_part()?;

		let module_name: String = CStr::from_bytes_until_nul(&type_scope.name)?
			.to_string_lossy()
			.to_string();

		let classes: Vec<Class> = type_scope
			.class_bindings
			.elements(mem)
			.iter()
			.filter_map(|ptr| read_class_binding(mem, ptr.address().into()).ok())
			.collect();

		let enums: Vec<Enum> = type_scope
			.enum_bindings
			.elements(mem)
			.iter()
			.filter_map(|ptr| read_enum_binding(mem, ptr.address().into()).ok())
			.collect();

		let is_empty: bool = classes.is_empty() && enums.is_empty();
		if is_empty {
			return Ok(acc);
		}

		debug!(
			"module \"{}\" contains {} class(es) and {} enum(s)",
			module_name,
			classes.len(),
			enums.len(),
		);

		acc.push(TypeScope {
			module_name,
			classes,
			enums,
		});

		Ok(acc)
	})
}
