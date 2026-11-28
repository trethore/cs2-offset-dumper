use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[cfg(target_os = "linux")]
pub mod linux;
pub mod windows;
// Existing analysis entry points operate on Windows modules, including connector targets.
pub use windows::{analyze_all, buttons, interfaces, offsets, schemas};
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

pub type ButtonMap = BTreeMap<String, u64>;
pub type InterfaceMap = BTreeMap<String, BTreeMap<String, u64>>;
pub type OffsetMap = BTreeMap<String, BTreeMap<String, u64>>;
#[derive(Debug)]
pub struct AnalysisResult {
	pub client_module: &'static str,
	pub build_number: Option<u32>,
	pub buttons: ButtonMap,
	pub interfaces: InterfaceMap,
	pub offsets: OffsetMap,
	pub schemas: SchemaMap,
}
