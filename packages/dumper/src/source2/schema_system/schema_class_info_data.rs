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
    pub(crate) alignment: u8,                                         // 0x0028
    pub(crate) base_class_count: u8,                                  // 0x0029
    pub(crate) multiple_inheritance_depth: u16,                       // 0x002A
    pub(crate) single_inheritance_depth: u16,                         // 0x002C
    pad_0: [u8; SCHEMA_CLASS_INFO_DATA_PAD_0_LEN],                    // 0x002E
    pub(crate) fields: Pointer64<[SchemaClassFieldData]>,             // 0x0030
    pub(crate) base_classes: Pointer64<SchemaBaseClassInfoData>,      // 0x0038
    pub(crate) data_desc_map: Pointer64<()>,                          // 0x0040
    pub(crate) static_metadata: Pointer64<[SchemaMetadataEntryData]>, // 0x0048
    pub(crate) type_scope: Pointer64<SchemaSystemTypeScope>,          // 0x0050
    pub(crate) r#type: Pointer64<SchemaType>,                         // 0x0058
    pad_2: [u8; SCHEMA_CLASS_INFO_DATA_PAD_2_LEN],                                         // 0x0060
}
const SCHEMA_CLASS_INFO_DATA_PAD_0_LEN: usize = 0x2;
const SCHEMA_CLASS_INFO_DATA_PAD_2_LEN: usize = 0x10;
