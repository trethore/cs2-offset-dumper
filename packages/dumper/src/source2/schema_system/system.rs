use memflow::prelude::v1::*;

use super::SchemaSystemTypeScope;

#[derive(Pod)]
#[repr(C)]
pub(crate) struct SchemaSystem {
	pad_0: [u8; SCHEMA_SYSTEM_PAD_0_LEN],      // 0x0000
	pub(crate) type_scopes: SchemaScopeVector, // 0x0190
	pad_1: [u8; SCHEMA_SYSTEM_PAD_1_LEN],      // 0x01A0
	pub(crate) registration_count: i32,        // 0x0280
	_tail: [u8; size_of::<i32>()],
}

const SCHEMA_SYSTEM_PAD_0_LEN: usize = 0x190;
const SCHEMA_SYSTEM_PAD_1_LEN: usize = 0xE0;
#[derive(Pod)]
#[repr(C)]
pub(crate) struct SchemaScopeVector {
	pub(crate) count: i32,                                          // 0x0000
	pad_0: [u8; UTL_VECTOR_PAD_0_LEN],                              // 0x0004
	pub(crate) data: Pointer64<[Pointer64<SchemaSystemTypeScope>]>, // 0x0008
}

impl SchemaScopeVector {
	pub(crate) fn element(&self, mem: &mut impl MemoryView, index: usize) -> Result<Pointer64<SchemaSystemTypeScope>> {
		if index >= self.count as usize {
			return Err(ErrorKind::OutOfBounds.into());
		}

		mem.read_ptr(self.data.at(index as _)).data_part()
	}
}

const UTL_VECTOR_PAD_0_LEN: usize = 4;
