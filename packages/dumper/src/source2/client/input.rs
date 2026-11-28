use memflow::prelude::v1::*;

#[derive(Pod)]
#[repr(C)]
pub(crate) struct KeyButton {
	pad_0: [u8; KEY_BUTTON_PAD_0_LEN],       // 0x0000
	pub(crate) name: Pointer64<ReprCString>, // 0x0008
	pad_1: [u8; KEY_BUTTON_PAD_1_LEN],       // 0x0010
	pub(crate) state: u32,                   // 0x0030
	pad_2: [u8; KEY_BUTTON_PAD_2_LEN],       // 0x0034
	pub(crate) next: Pointer64<KeyButton>,   // 0x0088
}
const KEY_BUTTON_PAD_0_LEN: usize = 0x8;
const KEY_BUTTON_PAD_1_LEN: usize = 0x20;
const KEY_BUTTON_PAD_2_LEN: usize = 0x54;
