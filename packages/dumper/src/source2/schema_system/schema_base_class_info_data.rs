use super::SchemaClassInfoData;
use memflow::prelude::v1::*;

#[derive(Pod)]
#[repr(C)]
pub(crate) struct SchemaBaseClassInfoData {
	pub(crate) offset: u32,
	pad: [u8; size_of::<u32>()],
	pub(crate) class: Pointer64<SchemaClassInfoData>,
}
