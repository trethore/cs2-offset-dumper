use memflow::prelude::v1::*;

use crate::source2::UtlTsHash;

#[derive(Pod)]
#[repr(C)]
pub(crate) struct SchemaSystemTypeScope {
	pad_0: [u8; SCHEMA_SYSTEM_TYPE_SCOPE_PAD_0_LEN],           // 0x0000
	pub(crate) name: [u8; SCHEMA_SYSTEM_TYPE_SCOPE_NAME_LEN],  // 0x0008
	pub(crate) global_scope: Pointer64<SchemaSystemTypeScope>, // 0x0108
	pad_1: [u8; SCHEMA_SYSTEM_TYPE_SCOPE_PAD_1_LEN],           // 0x0110
	pub(crate) class_bindings: UtlTsHash,                      // 0x0560
	pub(crate) enum_bindings: UtlTsHash,                       // 0x1DD0
}
const SCHEMA_SYSTEM_TYPE_SCOPE_PAD_0_LEN: usize = 0x8;
const SCHEMA_SYSTEM_TYPE_SCOPE_NAME_LEN: usize = 256;
const SCHEMA_SYSTEM_TYPE_SCOPE_PAD_1_LEN: usize = 0x450;
