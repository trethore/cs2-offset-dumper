use memflow::prelude::v1::*;

use super::SchemaMetadataEntryData;

#[derive(Pod)]
#[repr(C)]
pub(crate) struct SchemaEnumeratorInfoData {
	pub(crate) name: Pointer64<ReprCString>,                 // 0x0000
	pub(crate) value: u64,                                   // 0x0008
	pub(crate) metadata_count: i32,                          // 0x0010
	pad_0: [u8; SCHEMA_ENUMERATOR_INFO_DATA_PAD_0_LEN],      // 0x0014
	pub(crate) metadata: Pointer64<SchemaMetadataEntryData>, // 0x0018
}

const SCHEMA_ENUMERATOR_INFO_DATA_PAD_0_LEN: usize = 0x4;
