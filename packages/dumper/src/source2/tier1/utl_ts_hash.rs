use std::collections::HashSet;

use memflow::prelude::v1::*;

use super::UtlMemoryPool;

#[derive(Pod)]
#[repr(C)]
pub(crate) struct UtlTsHashAllocatedBlob {
	pub(crate) next: Pointer64<UtlTsHashAllocatedBlob>, // 0x0000
	pad_0: [u8; UTL_TS_HASH_ALLOCATED_BLOB_PAD_0_LEN],  // 0x0008
	pub(crate) data: Pointer64<()>,                     // 0x0010
	pad_1: [u8; UTL_TS_HASH_ALLOCATED_BLOB_PAD_1_LEN],  // 0x0018
}

#[derive(Pod)]
#[repr(C)]
pub(crate) struct UtlTsHashFixedData {
	pub(crate) ui_key: u64,                         // 0x0000
	pub(crate) next: Pointer64<UtlTsHashFixedData>, // 0x0008
	pub(crate) data: Pointer64<()>,                 // 0x0010
}

#[derive(Pod)]
#[repr(C)]
pub(crate) struct UtlTsHashBucket {
	pub(crate) add_lock: u64,                                    // 0x0000
	pub(crate) first: Pointer64<UtlTsHashFixedData>,             // 0x0008
	pub(crate) first_uncommitted: Pointer64<UtlTsHashFixedData>, // 0x0010
}

#[derive(Pod)]
#[repr(C)]
pub(crate) struct UtlTsHash {
	pub(crate) entry_mem: UtlMemoryPool,                 // 0x0000
	pub(crate) buckets: [UtlTsHashBucket; BUCKET_COUNT], // 0x0060
	pub(crate) needs_commit: u8,                         // 0x1860
	pad_0: [u8; UTL_TS_HASH_PAD_0_LEN],                  // 0x1861
	pub(crate) contention_check: i32,                    // 0x1864
	pad_1: [u8; UTL_TS_HASH_PAD_1_LEN],                  // 0x1868
}

impl UtlTsHash {
	pub(crate) fn elements(&self, mem: &mut impl MemoryView) -> Vec<Pointer64<()>> {
		let allocated: Vec<Pointer64<()>> = self.allocated_elements(mem);
		let unallocated: Vec<Pointer64<()>> = self.unallocated_elements(mem);

		let mut result: Vec<Pointer64<()>> = Vec::with_capacity(allocated.len() + unallocated.len());

		result.extend(allocated);
		result.extend(unallocated);

		let mut seen: HashSet<umem> = HashSet::with_capacity(result.capacity());

		// Remove duplicate pointers that exist in both lists.
		result.retain(|ptr| seen.insert(ptr.address().to_umem()));

		result
	}

	fn allocated_elements(&self, mem: &mut impl MemoryView) -> Vec<Pointer64<()>> {
		let used_count: usize = self.entry_mem.blocks_allocated.max(0) as usize;

		let mut elements: Vec<Pointer64<()>> = Vec::new();

		for bucket in &self.buckets {
			collect_chain(mem, bucket.first_uncommitted, used_count, &mut elements, node_links);
		}

		elements
	}

	fn unallocated_elements(&self, mem: &mut impl MemoryView) -> Vec<Pointer64<()>> {
		let free_count: usize = self.entry_mem.peak_allocated.max(0) as usize;

		let mut elements: Vec<Pointer64<()>> = Vec::new();

		let blob_ptr: Pointer64<UtlTsHashAllocatedBlob> =
			Pointer64::<UtlTsHashAllocatedBlob>::from(self.entry_mem.free_blocks.head.next.address());

		collect_chain(mem, blob_ptr, free_count, &mut elements, |blob| (blob.next, blob.data));

		elements
	}
}

const UTL_TS_HASH_ALLOCATED_BLOB_PAD_0_LEN: usize = 0x8;
const UTL_TS_HASH_ALLOCATED_BLOB_PAD_1_LEN: usize = 0x18;
const UTL_TS_HASH_PAD_0_LEN: usize = 0x3;
const UTL_TS_HASH_PAD_1_LEN: usize = 0x8;

fn collect_chain<N: Pod>(
	mem: &mut impl MemoryView,
	mut ptr: Pointer64<N>,
	limit: usize,
	out: &mut Vec<Pointer64<()>>,
	links: impl Fn(N) -> (Pointer64<N>, Pointer64<()>),
) {
	let mut seen: HashSet<umem> = HashSet::new();
	while out.len() < limit {
		let end: bool = ptr.is_null() || !seen.insert(ptr.address().to_umem());
		if end {
			break;
		}
		let Ok(node) = mem.read_ptr(ptr).data_part() else {
			break;
		};
		let (next, data) = links(node);
		if !data.is_null() {
			out.push(data);
		}
		ptr = next;
	}
}

fn node_links(node: UtlTsHashFixedData) -> (Pointer64<UtlTsHashFixedData>, Pointer64<()>) {
	(node.next, node.data)
}

const BUCKET_COUNT: usize = 256;
