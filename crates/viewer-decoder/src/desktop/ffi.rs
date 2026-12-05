use std::{ffi::c_long, ptr};

pub(super) type Handle = *mut *const Vtable;
pub(super) type Create = unsafe extern "C" fn(*mut Handle) -> c_long;
pub(super) type Destroy = unsafe extern "C" fn(Handle);
pub(super) type GetVersion = unsafe extern "C" fn(*mut [u32; 4]);
pub(super) const I420: i32 = 23;
pub(super) const FRAME_PENDING: i32 = 1;
pub(super) const INVALID_ARGUMENT: i32 = 0x1000;

#[repr(C)]
pub(super) struct Vtable {
    pub initialize: unsafe extern "C" fn(Handle, *const Params) -> c_long,
    pub uninitialize: unsafe extern "C" fn(Handle) -> c_long,
    _decode_frame: unsafe extern "C" fn(),
    pub decode_no_delay:
        unsafe extern "C" fn(Handle, *const u8, i32, *mut *mut u8, *mut BufferInfo) -> i32,
    _decode_frame2: unsafe extern "C" fn(),
    pub flush_frame: unsafe extern "C" fn(Handle, *mut *mut u8, *mut BufferInfo) -> i32,
}

#[repr(C)]
pub(super) struct Params {
    file: *mut std::ffi::c_char,
    cpu_load: u32,
    target_layer: u8,
    error_concealment: i32,
    parse_only: bool,
    video_property: [u32; 2],
}

impl Params {
    pub const AVC: Self = Self {
        file: ptr::null_mut(),
        cpu_load: 0,
        target_layer: u8::MAX,
        error_concealment: 0,
        parse_only: false,
        video_property: [size_of::<[u32; 2]>() as u32, 0],
    };
}

#[repr(C)]
#[derive(Default)]
pub(super) struct BufferInfo {
    pub status: i32,
    pub input_timestamp: u64,
    pub output_timestamp: u64,
    pub width: i32,
    pub height: i32,
    pub format: i32,
    pub strides: [i32; 2],
    pub _dst: [*mut u8; 3],
}
