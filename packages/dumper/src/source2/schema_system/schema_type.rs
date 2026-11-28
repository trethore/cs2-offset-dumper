use memflow::prelude::v1::*;

// Only the prefix through the type name is needed when following a field pointer.
#[derive(Pod)]
#[repr(C)]
pub(crate) struct SchemaType {
	header: u64,
	pub(crate) name: Pointer64<ReprCString>,
}
