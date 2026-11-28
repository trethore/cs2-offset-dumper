use memflow::prelude::v1::*;

use crate::source2::TsListBase;

#[derive(Pod)]
#[repr(C)]
pub(crate) struct UtlMemoryPoolBlob {
	pub(crate) next: Pointer64<UtlMemoryPoolBlob>, // 0x0000
	pub(crate) size: i32,                          // 0x0008
	pub(crate) data: [u8; 1],                      // 0x000C
	pad_0: [u8; UTL_MEMORY_POOL_BLOB_PAD_0_LEN],   // 0x000D
}

#[derive(Pod)]
#[repr(C)]
pub(crate) struct UtlMemoryPool {
	pub(crate) block_size: i32,                         // 0x0000
	pub(crate) blocks_per_blob: i32,                    // 0x0004
	pub(crate) grow_mode: u32,                          // 0x0008
	pub(crate) blocks_allocated: i32,                   // 0x000C
	pub(crate) peak_allocated: i32,                     // 0x0010
	pub(crate) alignment: u16,                          // 0x0014
	pub(crate) blob_count: u16,                         // 0x0016
	pad_0: [u8; UTL_MEMORY_POOL_PAD_0_LEN],             // 0x0018
	pub(crate) free_blocks: TsListBase,                 // 0x0020
	pad_1: [u8; UTL_MEMORY_POOL_PAD_1_LEN],             // 0x0028
	pub(crate) blob_head: Pointer64<UtlMemoryPoolBlob>, // 0x0048
	pub(crate) total_size: i32,                         // 0x0050
	pad_2: [u8; UTL_MEMORY_POOL_PAD_2_LEN],             // 0x0054
}
const UTL_MEMORY_POOL_BLOB_PAD_0_LEN: usize = 0x3;
const UTL_MEMORY_POOL_PAD_0_LEN: usize = 0x8;
const UTL_MEMORY_POOL_PAD_1_LEN: usize = 0x20;
const UTL_MEMORY_POOL_PAD_2_LEN: usize = 0xC;
