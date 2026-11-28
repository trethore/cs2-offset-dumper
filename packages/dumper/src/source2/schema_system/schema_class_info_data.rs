use memflow::prelude::v1::*;

use super::*;

pub(crate) type SchemaClassBinding = SchemaClassInfoData;

#[rustfmt::skip]
#[derive(Pod)]
#[repr(C)]
pub(crate) struct SchemaClassInfoData {
    pub(crate) base: Pointer64<SchemaClassInfoData>,                  // 0x0000
    pub(crate) name: Pointer64<ReprCString>,                          // 0x0008
    pub(crate) binary_name: Pointer64<ReprCString>,                   // 0x0010
    pub(crate) module_name: Pointer64<ReprCString>,                   // 0x0018
    pub(crate) size: i32,                                             // 0x0020
    pub(crate) field_count: i16,                                      // 0x0024
    pub(crate) static_metadata_count: i16,                            // 0x0026
    pad_0: [u8; SCHEMA_CLASS_INFO_DATA_PAD_0_LEN],                                          // 0x0028
    pub(crate) alignment: u8,                                         // 0x002A
    pub(crate) has_base_class: u8,                                    // 0x002B
    pub(crate) total_class_size: i16,                                 // 0x002C
    pub(crate) derived_class_size: i16,                               // 0x002E
    pub(crate) fields: Pointer64<[SchemaClassFieldData]>,             // 0x0030
    pad_1: [u8; SCHEMA_CLASS_INFO_DATA_PAD_1_LEN],                                          // 0x0038
    pub(crate) base_classes: Pointer64<SchemaBaseClassInfoData>,      // 0x0040
    pub(crate) static_metadata: Pointer64<[SchemaMetadataEntryData]>, // 0x0048
    pub(crate) type_scope: Pointer64<SchemaSystemTypeScope>,          // 0x0058
    pub(crate) r#type: Pointer64<SchemaType>,                         // 0x0060
    pad_2: [u8; SCHEMA_CLASS_INFO_DATA_PAD_2_LEN],                                         // 0x0068
}
const SCHEMA_CLASS_INFO_DATA_PAD_0_LEN: usize = 0x2;
const SCHEMA_CLASS_INFO_DATA_PAD_1_LEN: usize = 0x8;
const SCHEMA_CLASS_INFO_DATA_PAD_2_LEN: usize = 0x10;
