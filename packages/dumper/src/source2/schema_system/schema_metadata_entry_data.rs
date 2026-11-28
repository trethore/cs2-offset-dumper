use memflow::prelude::v1::*;

#[derive(Pod)]
#[repr(C)]
pub(crate) struct SchemaMetadataEntryData {
	pub(crate) name: Pointer64<ReprCString>, // 0x0000
	pub(crate) network_value: Pointer64<()>, // 0x0008
}

#[derive(Clone, Copy, Pod)]
#[repr(C)]
pub(crate) struct SchemaVarName {
	pub(crate) name: Pointer64<ReprCString>,      // 0x0000
	pub(crate) type_name: Pointer64<ReprCString>, // 0x0008
}
