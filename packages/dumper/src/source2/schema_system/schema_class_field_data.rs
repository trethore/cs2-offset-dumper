use memflow::prelude::v1::*;

use super::{SchemaMetadataEntryData, SchemaType};

#[derive(Pod)]
#[repr(C)]
pub(crate) struct SchemaClassFieldData {
	pub(crate) name: Pointer64<ReprCString>,                 // 0x0000
	pub(crate) r#type: Pointer64<SchemaType>,                // 0x0008
	pub(crate) offset: i32,                                  // 0x0010
	pub(crate) metadata_count: i32,                          // 0x0014
	pub(crate) metadata: Pointer64<SchemaMetadataEntryData>, // 0x0018
}
