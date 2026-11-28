use memflow::prelude::v1::*;

#[derive(Pod)]
#[repr(C)]
pub(crate) struct SchemaBaseClassInfoData {
	pad_0: [u8; SCHEMA_BASE_CLASS_INFO_DATA_PAD_0_LEN], // 0x0000
	pub(crate) class: Pointer64<SchemaBaseClass>,       // 0x0018
}

#[derive(Pod)]
#[repr(C)]
pub(crate) struct SchemaBaseClass {
	pad_0: [u8; SCHEMA_BASE_CLASS_PAD_0_LEN], // 0x0000
	pub(crate) name: Pointer64<ReprCString>,  // 0x0010
}

const SCHEMA_BASE_CLASS_INFO_DATA_PAD_0_LEN: usize = 0x18;
const SCHEMA_BASE_CLASS_PAD_0_LEN: usize = 0x10;
