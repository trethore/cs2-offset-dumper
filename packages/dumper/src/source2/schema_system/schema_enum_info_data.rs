use memflow::prelude::v1::*;

use super::{SchemaEnumeratorInfoData, SchemaMetadataEntryData, SchemaSystemTypeScope};

pub(crate) type SchemaEnumBinding = SchemaEnumInfoData;

#[rustfmt::skip]
#[derive(Pod)]
#[repr(C)]
pub(crate) struct SchemaEnumInfoData {
    pub(crate) base: Pointer64<SchemaEnumInfoData>,                 // 0x0000
    pub(crate) name: Pointer64<ReprCString>,                        // 0x0008
    pub(crate) module_name: Pointer64<ReprCString>,                 // 0x0010
    pub(crate) size: u8,                                            // 0x0018
    pub(crate) alignment: u8,                                       // 0x0019
    pub(crate) flags: u8,                                           // 0x001A
    pad_0: [u8; 0x1],                                        // 0x001B
    pub(crate) enumerator_count: u16,                               // 0x001C
    pub(crate) static_metadata_count: u16,                          // 0x001E
    pub(crate) enumerators: Pointer64<[SchemaEnumeratorInfoData]>,  // 0x0020
    pub(crate) static_metadata: Pointer64<SchemaMetadataEntryData>, // 0x0028
    pub(crate) type_scope: Pointer64<SchemaSystemTypeScope>,        // 0x0030
    pub(crate) min_enumerator_value: i64,                           // 0x0038
    pub(crate) max_enumerator_value: i64,                           // 0x0040
}
