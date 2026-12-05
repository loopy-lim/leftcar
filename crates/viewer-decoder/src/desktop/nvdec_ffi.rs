// Linux LP64 ABI: ffnvcodec n12.2.72.0 dynlink_{cuviddec,nvcuvid}.h and dynlink_cuda.h; CUVIDPICPARAMS is passed through unopened.
use std::ffi::{c_ulong, c_void};

pub(super) type Handle = *mut c_void;
pub(super) const H264: u32 = 4;
pub(super) const HEVC: u32 = 8;
pub(super) const PACKET_END_OF_STREAM: c_ulong = 1;
pub(super) const PACKET_TIMESTAMP: c_ulong = 2;
pub(super) const PACKET_END_OF_PICTURE: c_ulong = 8;
pub(super) const CHROMA_420: u32 = 1;
pub(super) const PREFER_CUVID: c_ulong = 4;

#[repr(C)]
pub(super) struct Format {
    pub codec: u32,
    _frame_rate: [u32; 2],
    _progressive: u8,
    pub luma_depth_minus8: u8,
    pub chroma_depth_minus8: u8,
    pub min_surfaces: u8,
    pub coded_width: u32,
    pub coded_height: u32,
    pub display: [i32; 4],
    pub chroma: u32,
    _bitrate: u32,
    _aspect: [i32; 2],
    _signal: [u8; 4],
    _sequence_len: u32,
}

#[repr(C)]
#[derive(Default)]
pub(super) struct DecodeParams {
    pub width: c_ulong,
    pub height: c_ulong,
    pub surfaces: c_ulong,
    pub codec: u32,
    pub chroma: u32,
    pub flags: c_ulong,
    pub depth_minus8: c_ulong,
    pub intra_only: c_ulong,
    pub max_width: c_ulong,
    pub max_height: c_ulong,
    pub reserved: c_ulong,
    pub display: [i16; 4],
    pub output_format: u32,
    pub deinterlace: u32,
    pub target_width: c_ulong,
    pub target_height: c_ulong,
    pub output_surfaces: c_ulong,
    pub lock: Handle,
    pub target_rect: [i16; 4],
    pub histogram: c_ulong,
    pub reserved2: [c_ulong; 4],
}

#[repr(C)]
pub(super) struct Packet {
    pub flags: c_ulong,
    pub length: c_ulong,
    pub payload: *const u8,
    pub pts: i64,
}

#[repr(C)]
pub(super) struct Display {
    pub index: i32,
    pub progressive: i32,
    pub top_first: i32,
    pub repeat: i32,
    pub pts: i64,
}

type Callback<T> = unsafe extern "C" fn(Handle, *mut T) -> i32;
#[repr(C)]
#[derive(Default)]
pub(super) struct ParserParams {
    pub codec: u32,
    pub surfaces: u32,
    pub clock_rate: u32,
    pub error_threshold: u32,
    pub display_delay: u32,
    pub flags: u32,
    pub reserved: [u32; 4],
    pub user: Handle,
    pub sequence: Option<Callback<Format>>,
    pub picture: Option<Callback<c_void>>,
    pub display: Option<Callback<Display>>,
    pub operating_point: Option<Callback<c_void>>,
    pub sei: Option<Callback<c_void>>,
    pub reserved2: [Handle; 5],
    pub extended: Handle,
}

#[repr(C)]
pub(super) struct ProcParams {
    pub progressive: i32,
    pub second_field: i32,
    pub top_first: i32,
    pub unpaired: i32,
    pub reserved_flags: u32,
    pub reserved_zero: u32,
    pub input: u64,
    pub input_pitch: u32,
    pub input_format: u32,
    pub output: u64,
    pub output_pitch: u32,
    pub reserved1: u32,
    pub stream: Handle,
    pub reserved: [u32; 46],
    pub histogram_ptr: *mut u64,
    pub reserved2: [Handle; 1],
}

const _: () = {
    assert!(size_of::<Format>() == 64);
    assert!(size_of::<DecodeParams>() == 176);
    assert!(size_of::<Packet>() == 32);
    assert!(size_of::<Display>() == 24);
    assert!(size_of::<ParserParams>() == 136);
    assert!(size_of::<ProcParams>() == 264);
};

pub(super) struct Driver {
    pub init: unsafe extern "C" fn(u32) -> i32,
    pub device: unsafe extern "C" fn(*mut i32, i32) -> i32,
    pub create: unsafe extern "C" fn(*mut Handle, u32, i32) -> i32,
    pub destroy: unsafe extern "C" fn(Handle) -> i32,
    pub pop: unsafe extern "C" fn(*mut Handle) -> i32,
    pub get: unsafe extern "C" fn(*mut Handle) -> i32,
    pub set: unsafe extern "C" fn(Handle) -> i32,
    pub parser_create: unsafe extern "C" fn(*mut Handle, *mut ParserParams) -> i32,
    pub parse: unsafe extern "C" fn(Handle, *mut Packet) -> i32,
    pub parser_destroy: unsafe extern "C" fn(Handle) -> i32,
    pub decode: DecodeFns,
    pub _cuda: libloading::Library,
    pub _cuvid: libloading::Library,
}

#[derive(Clone, Copy)]
pub(super) struct DecodeFns {
    pub create: unsafe extern "C" fn(*mut Handle, *mut DecodeParams) -> i32,
    pub destroy: unsafe extern "C" fn(Handle) -> i32,
    pub picture: unsafe extern "C" fn(Handle, Handle) -> i32,
    pub map: unsafe extern "C" fn(Handle, i32, *mut u64, *mut u32, *mut ProcParams) -> i32,
    pub unmap: unsafe extern "C" fn(Handle, u64) -> i32,
    pub copy: unsafe extern "C" fn(Handle, u64, usize) -> i32,
}
