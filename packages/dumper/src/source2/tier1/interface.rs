use memflow::prelude::v1::*;

#[derive(Pod)]
#[repr(C)]
pub(crate) struct InterfaceReg {
	pub(crate) create_fn: Pointer64<()>,      // 0x0000
	pub(crate) name: Pointer64<ReprCString>,  // 0x0008
	pub(crate) next: Pointer64<InterfaceReg>, // 0x0010
}
