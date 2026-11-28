use memflow::prelude::v1::*;

#[repr(C)]
pub(crate) struct TsListNode;

#[derive(Pod)]
#[repr(C)]
pub(crate) struct TsListHead {
	pub(crate) next: Pointer64<TsListNode>, // 0x0000
}

#[derive(Pod)]
#[repr(C)]
pub(crate) struct TsListBase {
	pub(crate) head: TsListHead, // 0x0000
}
