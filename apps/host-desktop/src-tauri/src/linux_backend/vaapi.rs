//! Linux Host H.264 encoder through libva VAAPI (runtime-loaded, no new
//! crate dependencies). Produces one Annex-B access unit per frame with
//! inline SPS/PPS on IDRs and on demand via `force_keyframe()`.
use super::convert::{self, BgraFrame};
use super::encoder::{EncodedAu, EncoderMeta, VideoEncoder};
use libloading::Library;
use std::ffi::{c_int, c_uint, c_void};
use std::fs::File;
use std::os::fd::AsRawFd;
use std::ptr;

type VaDisplay = *mut c_void;
type VaStatus = c_int;
type VaConfigId = u32;
type VaContextId = u32;
type VaSurfaceId = u32;
type VaBufferId = u32;
type VaImageId = u32;

const VA_STATUS_SUCCESS: VaStatus = 0;
const VA_PROGRESSIVE: c_int = 1;
const VA_RT_FORMAT_YUV420: u32 = 1;
const VA_RC_CBR: u32 = 2;
const VA_PROFILE_H264_CONSTRAINED_BASELINE: c_int = 13;
const VA_ENTRYPOINT_ENC_SLICE: c_uint = 6;
const VA_CONFIG_ATTRIB_RT_FORMAT: u32 = 0;
const VA_CONFIG_ATTRIB_RATE_CONTROL: u32 = 5;
const VA_ENC_CODED_BUFFER: u32 = 21;
const VA_ENC_SEQUENCE_PARAMETER_BUFFER: u32 = 22;
const VA_ENC_PICTURE_PARAMETER_BUFFER: u32 = 23;
const VA_ENC_SLICE_PARAMETER_BUFFER: u32 = 24;
const VA_ENC_MISC_PARAMETER_BUFFER: u32 = 27;
const VA_ENC_MISC_FRAME_RATE: u32 = 0;
const VA_ENC_MISC_RATE_CONTROL: u32 = 1;
const VA_FOURCC_NV12: u32 = 0x3231_564e;
const VA_LSB_FIRST: u32 = 1;
const VA_INVALID_ID: u32 = u32::MAX;
const VA_INVALID_SURFACE: u32 = u32::MAX;
const VA_PICTURE_H264_INVALID: u32 = 0x1;
const VA_PICTURE_H264_SHORT_TERM_REFERENCE: u32 = 0x8;

#[repr(C)]
#[derive(Clone, Copy)]
struct VaConfigAttrib {
    type_: u32,
    value: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct VaPictureH264 {
    picture_id: u32,
    frame_idx: u32,
    flags: u32,
    top_field_order_cnt: i32,
    bottom_field_order_cnt: i32,
    va_reserved: [u32; 4],
}

impl VaPictureH264 {
    fn invalid() -> Self {
        Self {
            picture_id: VA_INVALID_SURFACE,
            flags: VA_PICTURE_H264_INVALID,
            ..Self::default()
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct VaImageFormat {
    fourcc: u32,
    byte_order: u32,
    bits_per_pixel: u32,
    depth: u32,
    red_mask: u32,
    green_mask: u32,
    blue_mask: u32,
    alpha_mask: u32,
    va_reserved: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct VaImage {
    image_id: u32,
    format: VaImageFormat,
    buf: u32,
    width: u16,
    height: u16,
    data_size: u32,
    num_planes: u32,
    pitches: [u32; 3],
    offsets: [u32; 3],
    num_palette_entries: i32,
    entry_bytes: i32,
    component_order: [i8; 4],
    va_reserved: [u32; 4],
}

#[repr(C)]
struct VaCodedBufferSegment {
    size: u32,
    bit_offset: u32,
    status: u32,
    reserved: u32,
    buf: *mut c_void,
    next: *mut VaCodedBufferSegment,
    va_reserved: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct VaEncSequenceParameterBufferH264 {
    seq_parameter_set_id: u8,
    level_idc: u8,
    intra_period: u32,
    intra_idr_period: u32,
    ip_period: u32,
    bits_per_second: u32,
    max_num_ref_frames: u32,
    picture_width_in_mbs: u16,
    picture_height_in_mbs: u16,
    seq_fields: u32,
    bit_depth_luma_minus8: u8,
    bit_depth_chroma_minus8: u8,
    num_ref_frames_in_pic_order_cnt_cycle: u8,
    offset_for_non_ref_pic: i32,
    offset_for_top_to_bottom_field: i32,
    offset_for_ref_frame: [i32; 256],
    frame_cropping_flag: u8,
    frame_crop_left_offset: u32,
    frame_crop_right_offset: u32,
    frame_crop_top_offset: u32,
    frame_crop_bottom_offset: u32,
    vui_parameters_present_flag: u8,
    vui_fields: u32,
    aspect_ratio_idc: u8,
    sar_width: u32,
    sar_height: u32,
    num_units_in_tick: u32,
    time_scale: u32,
    va_reserved: [u32; 4],
}

impl Default for VaEncSequenceParameterBufferH264 {
    fn default() -> Self {
        Self {
            seq_parameter_set_id: 0,
            level_idc: 0,
            intra_period: 0,
            intra_idr_period: 0,
            ip_period: 0,
            bits_per_second: 0,
            max_num_ref_frames: 0,
            picture_width_in_mbs: 0,
            picture_height_in_mbs: 0,
            seq_fields: 0,
            bit_depth_luma_minus8: 0,
            bit_depth_chroma_minus8: 0,
            num_ref_frames_in_pic_order_cnt_cycle: 0,
            offset_for_non_ref_pic: 0,
            offset_for_top_to_bottom_field: 0,
            offset_for_ref_frame: [0; 256],
            frame_cropping_flag: 0,
            frame_crop_left_offset: 0,
            frame_crop_right_offset: 0,
            frame_crop_top_offset: 0,
            frame_crop_bottom_offset: 0,
            vui_parameters_present_flag: 0,
            vui_fields: 0,
            aspect_ratio_idc: 0,
            sar_width: 0,
            sar_height: 0,
            num_units_in_tick: 0,
            time_scale: 0,
            va_reserved: [0; 4],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct VaEncPictureParameterBufferH264 {
    curr_pic: VaPictureH264,
    reference_frames: [VaPictureH264; 16],
    coded_buf: u32,
    pic_parameter_set_id: u8,
    seq_parameter_set_id: u8,
    last_picture: u8,
    frame_num: u16,
    pic_init_qp: u8,
    num_ref_idx_l0_active_minus1: u8,
    num_ref_idx_l1_active_minus1: u8,
    chroma_qp_index_offset: i8,
    second_chroma_qp_index_offset: i8,
    pic_fields: u32,
    va_reserved: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct VaEncSliceParameterBufferH264 {
    macroblock_address: u32,
    num_macroblocks: u32,
    macroblock_info: u32,
    slice_type: u8,
    pic_parameter_set_id: u8,
    idr_pic_id: u16,
    pic_order_cnt_lsb: u16,
    delta_pic_order_cnt_bottom: i32,
    delta_pic_order_cnt: [i32; 2],
    direct_spatial_mv_pred_flag: u8,
    num_ref_idx_active_override_flag: u8,
    num_ref_idx_l0_active_minus1: u8,
    num_ref_idx_l1_active_minus1: u8,
    ref_pic_list0: [VaPictureH264; 32],
    ref_pic_list1: [VaPictureH264; 32],
    luma_log2_weight_denom: u8,
    chroma_log2_weight_denom: u8,
    luma_weight_l0_flag: u8,
    luma_weight_l0: [i16; 32],
    luma_offset_l0: [i16; 32],
    chroma_weight_l0_flag: u8,
    chroma_weight_l0: [[i16; 2]; 32],
    chroma_offset_l0: [[i16; 2]; 32],
    luma_weight_l1_flag: u8,
    luma_weight_l1: [i16; 32],
    luma_offset_l1: [i16; 32],
    chroma_weight_l1_flag: u8,
    chroma_weight_l1: [[i16; 2]; 32],
    chroma_offset_l1: [[i16; 2]; 32],
    cabac_init_idc: u8,
    slice_qp_delta: i8,
    disable_deblocking_filter_idc: u8,
    slice_alpha_c0_offset_div2: i8,
    slice_beta_offset_div2: i8,
    va_reserved: [u32; 4],
}

struct VaFns {
    get_display_drm: unsafe extern "C" fn(c_int) -> VaDisplay,
    initialize: unsafe extern "C" fn(VaDisplay, *mut c_int, *mut c_int) -> VaStatus,
    terminate: unsafe extern "C" fn(VaDisplay) -> VaStatus,
    create_config: unsafe extern "C" fn(
        VaDisplay,
        c_int,
        c_uint,
        *mut VaConfigAttrib,
        c_int,
        *mut VaConfigId,
    ) -> VaStatus,
    destroy_config: unsafe extern "C" fn(VaDisplay, VaConfigId) -> VaStatus,
    create_surfaces: unsafe extern "C" fn(
        VaDisplay,
        c_uint,
        c_uint,
        c_uint,
        *mut VaSurfaceId,
        c_uint,
        *mut c_void,
        c_uint,
    ) -> VaStatus,
    destroy_surfaces: unsafe extern "C" fn(VaDisplay, *mut VaSurfaceId, c_int) -> VaStatus,
    create_context: unsafe extern "C" fn(
        VaDisplay,
        VaConfigId,
        c_int,
        c_int,
        c_int,
        *mut VaSurfaceId,
        c_int,
        *mut VaContextId,
    ) -> VaStatus,
    destroy_context: unsafe extern "C" fn(VaDisplay, VaContextId) -> VaStatus,
    create_image:
        unsafe extern "C" fn(VaDisplay, *mut VaImageFormat, c_int, c_int, *mut VaImage) -> VaStatus,
    destroy_image: unsafe extern "C" fn(VaDisplay, VaImageId) -> VaStatus,
    put_image: unsafe extern "C" fn(
        VaDisplay,
        VaSurfaceId,
        VaImageId,
        c_int,
        c_int,
        c_uint,
        c_uint,
        c_int,
        c_int,
        c_uint,
        c_uint,
    ) -> VaStatus,
    create_buffer: unsafe extern "C" fn(
        VaDisplay,
        VaContextId,
        c_uint,
        c_uint,
        c_uint,
        *mut c_void,
        *mut VaBufferId,
    ) -> VaStatus,
    destroy_buffer: unsafe extern "C" fn(VaDisplay, VaBufferId) -> VaStatus,
    map_buffer: unsafe extern "C" fn(VaDisplay, VaBufferId, *mut *mut c_void) -> VaStatus,
    unmap_buffer: unsafe extern "C" fn(VaDisplay, VaBufferId) -> VaStatus,
    begin_picture: unsafe extern "C" fn(VaDisplay, VaContextId, VaSurfaceId) -> VaStatus,
    render_picture:
        unsafe extern "C" fn(VaDisplay, VaContextId, *mut VaBufferId, c_int) -> VaStatus,
    end_picture: unsafe extern "C" fn(VaDisplay, VaContextId) -> VaStatus,
    sync_buffer: unsafe extern "C" fn(VaDisplay, VaBufferId, u64) -> VaStatus,
    error_str: unsafe extern "C" fn(VaStatus) -> *const std::os::raw::c_char,
}

struct VaApi {
    fns: VaFns,
    _va: Library,
    _drm: Library,
}

fn symbol<T: Copy>(library: &Library, name: &[u8]) -> Result<T, String> {
    unsafe { library.get::<T>(name).map(|value| *value) }
        .map_err(|error| format!("VAAPI symbol {}: {error}", String::from_utf8_lossy(name)))
}

impl VaApi {
    fn load() -> Result<Self, String> {
        let va = ["libva.so.2", "libva.so"]
            .iter()
            .find_map(|name| unsafe { Library::new(name).ok() })
            .ok_or("libva.so.2 unavailable")?;
        let drm = ["libva-drm.so.2", "libva-drm.so"]
            .iter()
            .find_map(|name| unsafe { Library::new(name).ok() })
            .ok_or("libva-drm.so.2 unavailable")?;
        let fns = VaFns {
            get_display_drm: symbol(&drm, b"vaGetDisplayDRM\0")?,
            initialize: symbol(&va, b"vaInitialize\0")?,
            terminate: symbol(&va, b"vaTerminate\0")?,
            create_config: symbol(&va, b"vaCreateConfig\0")?,
            destroy_config: symbol(&va, b"vaDestroyConfig\0")?,
            create_surfaces: symbol(&va, b"vaCreateSurfaces\0")?,
            destroy_surfaces: symbol(&va, b"vaDestroySurfaces\0")?,
            create_context: symbol(&va, b"vaCreateContext\0")?,
            destroy_context: symbol(&va, b"vaDestroyContext\0")?,
            create_image: symbol(&va, b"vaCreateImage\0")?,
            destroy_image: symbol(&va, b"vaDestroyImage\0")?,
            put_image: symbol(&va, b"vaPutImage\0")?,
            create_buffer: symbol(&va, b"vaCreateBuffer\0")?,
            destroy_buffer: symbol(&va, b"vaDestroyBuffer\0")?,
            map_buffer: symbol(&va, b"vaMapBuffer\0")?,
            unmap_buffer: symbol(&va, b"vaUnmapBuffer\0")?,
            begin_picture: symbol(&va, b"vaBeginPicture\0")?,
            render_picture: symbol(&va, b"vaRenderPicture\0")?,
            end_picture: symbol(&va, b"vaEndPicture\0")?,
            sync_buffer: symbol(&va, b"vaSyncBuffer\0")?,
            error_str: symbol(&va, b"vaErrorStr\0")?,
        };
        Ok(Self {
            fns,
            _va: va,
            _drm: drm,
        })
    }

    fn check(&self, status: VaStatus, call: &str) -> Result<(), String> {
        if status == VA_STATUS_SUCCESS {
            return Ok(());
        }
        let message = unsafe {
            let ptr = (self.fns.error_str)(status);
            if ptr.is_null() {
                String::new()
            } else {
                std::ffi::CStr::from_ptr(ptr).to_string_lossy().into_owned()
            }
        };
        Err(format!("VAAPI {call} failed: {status} {message}"))
    }
}

struct BitWriter {
    bits: Vec<bool>,
}

impl BitWriter {
    fn new() -> Self {
        Self { bits: Vec::new() }
    }

    fn u(&mut self, value: u32, width: u8) {
        for shift in (0..width).rev() {
            self.bits.push((value >> shift) & 1 == 1);
        }
    }

    fn ue(&mut self, value: u32) {
        let code = value + 1;
        let bits = 32 - code.leading_zeros();
        for _ in 0..bits - 1 {
            self.bits.push(false);
        }
        for shift in (0..bits).rev() {
            self.bits.push((code >> shift) & 1 == 1);
        }
    }

    fn rbsp(mut self) -> Vec<u8> {
        self.bits.push(true);
        while !self.bits.len().is_multiple_of(8) {
            self.bits.push(false);
        }
        self.bits
            .chunks(8)
            .map(|chunk| {
                chunk
                    .iter()
                    .fold(0u8, |byte, bit| (byte << 1) | u8::from(*bit))
            })
            .collect()
    }
}

fn emulation_prevent(rbsp: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rbsp.len() + 8);
    let mut zeros = 0;
    for &byte in rbsp {
        if zeros >= 2 && byte <= 3 {
            out.push(3);
            zeros = 0;
        }
        out.push(byte);
        zeros = if byte == 0 { zeros + 1 } else { 0 };
    }
    out
}

fn h264_level(width: u32, height: u32, fps: u32) -> u8 {
    let mbs_w = width.div_ceil(16);
    let mbs_h = height.div_ceil(16);
    let frame_size = mbs_w * mbs_h;
    let mbps = frame_size * fps;
    if frame_size <= 3_600 && mbps <= 108_000 {
        31
    } else if frame_size <= 5_120 && mbps <= 216_000 {
        32
    } else if frame_size <= 8_192 && mbps <= 245_760 {
        40
    } else if frame_size <= 8_704 && mbps <= 522_240 {
        42
    } else if frame_size <= 22_080 && mbps <= 589_824 {
        50
    } else if frame_size <= 36_864 && mbps <= 983_040 {
        51
    } else {
        52
    }
}

fn parameter_sets(width: u32, height: u32, fps: u32) -> Vec<u8> {
    let mbs_w = width.div_ceil(16);
    let mbs_h = height.div_ceil(16);
    let crop_right = (mbs_w * 16 - width) / 2;
    let crop_bottom = (mbs_h * 16 - height) / 2;
    let cropping = crop_right > 0 || crop_bottom > 0;

    let mut sps = BitWriter::new();
    sps.u(66, 8);
    sps.u(0x40, 8);
    sps.u(u32::from(h264_level(width, height, fps)), 8);
    sps.ue(0);
    sps.ue(4);
    sps.ue(2);
    sps.ue(1);
    sps.u(0, 1);
    sps.ue(mbs_w - 1);
    sps.ue(mbs_h - 1);
    sps.u(1, 1);
    sps.u(1, 1);
    sps.u(u32::from(cropping), 1);
    if cropping {
        sps.ue(0);
        sps.ue(crop_right);
        sps.ue(0);
        sps.ue(crop_bottom);
    }
    sps.u(0, 1);
    let sps = emulation_prevent(&sps.rbsp());

    let mut pps = BitWriter::new();
    pps.ue(0);
    pps.ue(0);
    pps.u(0, 1);
    pps.u(0, 1);
    pps.ue(0);
    pps.ue(0);
    pps.ue(0);
    pps.u(0, 1);
    pps.u(0, 2);
    pps.ue(0);
    pps.ue(0);
    pps.ue(0);
    pps.u(0, 1);
    pps.u(0, 1);
    pps.u(0, 1);
    let pps = emulation_prevent(&pps.rbsp());

    let mut out = Vec::with_capacity(sps.len() + pps.len() + 12);
    out.extend_from_slice(&[0, 0, 0, 1, 0x67]);
    out.extend_from_slice(&sps);
    out.extend_from_slice(&[0, 0, 0, 1, 0x68]);
    out.extend_from_slice(&pps);
    out
}

pub(crate) struct VaapiEncoder {
    api: std::sync::Arc<VaApi>,
    fd: File,
    display: VaDisplay,
    config_id: VaConfigId,
    context_id: VaContextId,
    surfaces: [VaSurfaceId; 3],
    image: VaImage,
    width: u32,
    height: u32,
    fps: u32,
    bitrate: u32,
    level: u8,
    parameter_sets: Vec<u8>,
    next_surface: usize,
    frame_num: u16,
    idr_pic_id: u16,
    poc: i32,
    frame_idx: u32,
    reference: Option<VaPictureH264>,
    force_keyframe: bool,
    nv12: Vec<u8>,
}

impl VaapiEncoder {
    pub(crate) fn new(width: u32, height: u32, fps: u32, bitrate: u32) -> Result<Self, String> {
        if width == 0 || height == 0 || !width.is_multiple_of(2) || !height.is_multiple_of(2) {
            return Err(format!(
                "encoder dimensions must be even and nonzero: {width}x{height}"
            ));
        }
        if fps == 0 {
            return Err("encoder fps must be positive".into());
        }
        let api = std::sync::Arc::new(VaApi::load()?);
        let mut nodes: Vec<_> = std::fs::read_dir("/dev/dri")
            .map_err(|error| format!("VAAPI /dev/dri unavailable: {error}"))?
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                name.starts_with("renderD").then_some(entry.path())
            })
            .collect();
        nodes.sort();
        let mut last_error = "no DRM render node".to_string();
        for path in nodes {
            match Self::open_node(api.clone(), &path, width, height, fps, bitrate) {
                Ok(encoder) => return Ok(encoder),
                Err(error) => last_error = error,
            }
        }
        Err(format!("VAAPI encoder unavailable: {last_error}"))
    }

    fn open_node(
        api: std::sync::Arc<VaApi>,
        path: &std::path::Path,
        width: u32,
        height: u32,
        fps: u32,
        bitrate: u32,
    ) -> Result<Self, String> {
        let fd = File::options()
            .read(true)
            .write(true)
            .open(path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        let display = unsafe { (api.fns.get_display_drm)(fd.as_raw_fd()) };
        if display.is_null() {
            return Err(format!("{}: vaGetDisplayDRM returned null", path.display()));
        }
        let mut major = 0;
        let mut minor = 0;
        api.check(
            unsafe { (api.fns.initialize)(display, &mut major, &mut minor) },
            "vaInitialize",
        )?;
        let cleanup_display = |api: &VaApi, display: VaDisplay| unsafe {
            (api.fns.terminate)(display);
        };
        let attribs = [
            VaConfigAttrib {
                type_: VA_CONFIG_ATTRIB_RT_FORMAT,
                value: VA_RT_FORMAT_YUV420,
            },
            VaConfigAttrib {
                type_: VA_CONFIG_ATTRIB_RATE_CONTROL,
                value: VA_RC_CBR,
            },
        ];
        let mut config_id = 0;
        if let Err(error) = api.check(
            unsafe {
                (api.fns.create_config)(
                    display,
                    VA_PROFILE_H264_CONSTRAINED_BASELINE,
                    VA_ENTRYPOINT_ENC_SLICE,
                    attribs.as_ptr() as *mut VaConfigAttrib,
                    attribs.len() as c_int,
                    &mut config_id,
                )
            },
            "vaCreateConfig",
        ) {
            cleanup_display(&api, display);
            return Err(format!("{}: {error}", path.display()));
        }
        let mut surfaces = [0u32; 3];
        if let Err(error) = api.check(
            unsafe {
                (api.fns.create_surfaces)(
                    display,
                    VA_RT_FORMAT_YUV420,
                    width,
                    height,
                    surfaces.as_mut_ptr(),
                    surfaces.len() as c_uint,
                    ptr::null_mut(),
                    0,
                )
            },
            "vaCreateSurfaces",
        ) {
            unsafe {
                (api.fns.destroy_config)(display, config_id);
            }
            cleanup_display(&api, display);
            return Err(format!("{}: {error}", path.display()));
        }
        let mut context_id = 0;
        if let Err(error) = api.check(
            unsafe {
                (api.fns.create_context)(
                    display,
                    config_id,
                    width as c_int,
                    height as c_int,
                    VA_PROGRESSIVE,
                    ptr::null_mut(),
                    0,
                    &mut context_id,
                )
            },
            "vaCreateContext",
        ) {
            unsafe {
                (api.fns.destroy_surfaces)(display, surfaces.as_mut_ptr(), surfaces.len() as c_int);
                (api.fns.destroy_config)(display, config_id);
            }
            cleanup_display(&api, display);
            return Err(format!("{}: {error}", path.display()));
        }
        let format = VaImageFormat {
            fourcc: VA_FOURCC_NV12,
            byte_order: VA_LSB_FIRST,
            bits_per_pixel: 12,
            depth: 0,
            red_mask: 0,
            green_mask: 0,
            blue_mask: 0,
            alpha_mask: 0,
            va_reserved: [0; 4],
        };
        let mut image: VaImage = unsafe { std::mem::zeroed() };
        if let Err(error) = api.check(
            unsafe {
                (api.fns.create_image)(
                    display,
                    &format as *const VaImageFormat as *mut VaImageFormat,
                    width as c_int,
                    height as c_int,
                    &mut image,
                )
            },
            "vaCreateImage",
        ) {
            unsafe {
                (api.fns.destroy_context)(display, context_id);
                (api.fns.destroy_surfaces)(display, surfaces.as_mut_ptr(), surfaces.len() as c_int);
                (api.fns.destroy_config)(display, config_id);
            }
            cleanup_display(&api, display);
            return Err(format!("{}: {error}", path.display()));
        }
        let level = h264_level(width, height, fps);
        let parameter_sets = parameter_sets(width, height, fps);
        Ok(Self {
            api,
            fd,
            display,
            config_id,
            context_id,
            surfaces,
            image,
            width,
            height,
            fps,
            bitrate,
            level,
            parameter_sets,
            next_surface: 0,
            frame_num: 0,
            idr_pic_id: 0,
            poc: 0,
            frame_idx: 0,
            reference: None,
            force_keyframe: true,
            nv12: Vec::new(),
        })
    }

    fn create_buffer(&self, kind: u32, bytes: &[u8]) -> Result<u32, String> {
        let mut id = 0;
        self.api.check(
            unsafe {
                (self.api.fns.create_buffer)(
                    self.display,
                    self.context_id,
                    kind,
                    bytes.len() as c_uint,
                    1,
                    bytes.as_ptr() as *mut c_void,
                    &mut id,
                )
            },
            "vaCreateBuffer",
        )?;
        Ok(id)
    }

    fn destroy_buffer(&self, id: u32) {
        if id != 0 {
            unsafe {
                (self.api.fns.destroy_buffer)(self.display, id);
            }
        }
    }

    fn upload(&mut self, surface: VaSurfaceId) -> Result<(), String> {
        let mut mapped: *mut c_void = ptr::null_mut();
        self.api.check(
            unsafe { (self.api.fns.map_buffer)(self.display, self.image.buf, &mut mapped) },
            "vaMapBuffer(image)",
        )?;
        let result = (|| -> Result<(), String> {
            if mapped.is_null() {
                return Err("VAAPI image mapping is null".into());
            }
            let width = self.width as usize;
            let height = self.height as usize;
            let y_pitch = self.image.pitches[0] as usize;
            let uv_pitch = self.image.pitches[1] as usize;
            let y_offset = self.image.offsets[0] as usize;
            let uv_offset = self.image.offsets[1] as usize;
            let y_size = width * height;
            let uv_size = width * height / 2;
            if y_pitch < width || uv_pitch < width || self.image.num_planes < 2 {
                return Err("VAAPI image layout is too small".into());
            }
            if y_offset + y_pitch * height > self.image.data_size as usize
                || uv_offset + uv_pitch * (height / 2) > self.image.data_size as usize
            {
                return Err("VAAPI image planes exceed data size".into());
            }
            unsafe {
                let base = mapped as *mut u8;
                for row in 0..height {
                    ptr::copy_nonoverlapping(
                        self.nv12.as_ptr().add(row * width),
                        base.add(y_offset + row * y_pitch),
                        width,
                    );
                }
                for row in 0..height / 2 {
                    ptr::copy_nonoverlapping(
                        self.nv12.as_ptr().add(y_size + row * width),
                        base.add(uv_offset + row * uv_pitch),
                        width,
                    );
                }
            }
            let _ = uv_size;
            Ok(())
        })();
        let unmap = self.api.check(
            unsafe { (self.api.fns.unmap_buffer)(self.display, self.image.buf) },
            "vaUnmapBuffer(image)",
        );
        result.and(unmap)?;
        self.api.check(
            unsafe {
                (self.api.fns.put_image)(
                    self.display,
                    surface,
                    self.image.image_id,
                    0,
                    0,
                    self.width,
                    self.height,
                    0,
                    0,
                    self.width,
                    self.height,
                )
            },
            "vaPutImage",
        )
    }

    fn read_coded(&self, coded: u32) -> Result<Vec<u8>, String> {
        let mut mapped: *mut c_void = ptr::null_mut();
        self.api.check(
            unsafe { (self.api.fns.map_buffer)(self.display, coded, &mut mapped) },
            "vaMapBuffer(coded)",
        )?;
        let mut output = Vec::new();
        let mut error = None;
        if mapped.is_null() {
            error = Some("VAAPI coded buffer mapping is null".to_string());
        } else {
            let mut segment = mapped as *const VaCodedBufferSegment;
            let mut visited = 0;
            while !segment.is_null() {
                visited += 1;
                if visited > 64 {
                    error = Some("VAAPI coded buffer segment list is too long".into());
                    break;
                }
                let current = unsafe { &*segment };
                if current.buf.is_null() || current.size == 0 {
                    error = Some("VAAPI coded buffer segment is empty".into());
                    break;
                }
                let bytes = unsafe {
                    std::slice::from_raw_parts(current.buf as *const u8, current.size as usize)
                };
                output.extend_from_slice(bytes);
                segment = current.next;
            }
        }
        let unmap = self.api.check(
            unsafe { (self.api.fns.unmap_buffer)(self.display, coded) },
            "vaUnmapBuffer(coded)",
        );
        error.map_or_else(|| unmap.map(|()| output), Err)
    }

    fn create_buffer_raw(&self, kind: u32, size: usize) -> Result<u32, String> {
        let mut id = 0;
        self.api.check(
            unsafe {
                (self.api.fns.create_buffer)(
                    self.display,
                    self.context_id,
                    kind,
                    size as c_uint,
                    1,
                    ptr::null_mut(),
                    &mut id,
                )
            },
            "vaCreateBuffer",
        )?;
        Ok(id)
    }

    fn encode_impl(&mut self, source: &BgraFrame) -> Result<EncodedAu, String> {
        let expected = (self.width * self.height * 3 / 2) as usize;
        if self.nv12.len() != expected {
            self.nv12.resize(expected, 0);
        }
        convert::bgra_to_nv12(&mut self.nv12, self.width, self.width, self.height, source);
        let input_surface = self.surfaces[0];
        self.upload(input_surface)?;
        let picture_surface = self.surfaces[1 + self.next_surface];
        let coded_size = (self.width * self.height * 2) as usize + 65_536;
        let coded = self.create_buffer_raw(VA_ENC_CODED_BUFFER, coded_size)?;

        let keyframe = self.force_keyframe;
        self.force_keyframe = false;
        if keyframe {
            self.frame_num = 0;
            self.poc = 0;
            self.idr_pic_id = self.idr_pic_id.wrapping_add(1);
        } else {
            self.frame_num = (self.frame_num + 1) % 256;
            self.poc = self.poc.wrapping_add(2);
        }

        let mbs_w = self.width.div_ceil(16);
        let mbs_h = self.height.div_ceil(16);
        let crop_right = (mbs_w * 16 - self.width) / 2;
        let crop_bottom = (mbs_h * 16 - self.height) / 2;
        let cropping = crop_right > 0 || crop_bottom > 0;
        let mut seq = VaEncSequenceParameterBufferH264 {
            level_idc: self.level,
            intra_period: 0x7fff_ffff,
            intra_idr_period: 0x7fff_ffff,
            ip_period: 1,
            bits_per_second: self.bitrate,
            max_num_ref_frames: 1,
            picture_width_in_mbs: mbs_w as u16,
            picture_height_in_mbs: mbs_h as u16,
            seq_fields: 1 | (1 << 2) | (1 << 5) | (4 << 6) | (2 << 10),
            frame_cropping_flag: u8::from(cropping),
            ..Default::default()
        };
        if cropping {
            seq.frame_crop_right_offset = crop_right;
            seq.frame_crop_bottom_offset = crop_bottom;
        }

        let current_pic = VaPictureH264 {
            picture_id: picture_surface,
            frame_idx: self.frame_idx,
            flags: 0,
            top_field_order_cnt: self.poc,
            bottom_field_order_cnt: self.poc,
            va_reserved: [0; 4],
        };
        let mut reference_frames = [VaPictureH264::invalid(); 16];
        let mut ref_pic_list0 = [VaPictureH264::invalid(); 32];
        if !keyframe {
            if let Some(reference) = self.reference {
                reference_frames[0] = reference;
                ref_pic_list0[0] = reference;
            }
        }
        let pic = VaEncPictureParameterBufferH264 {
            curr_pic: current_pic,
            reference_frames,
            coded_buf: coded,
            frame_num: self.frame_num,
            pic_init_qp: 26,
            pic_fields: if keyframe { 3 } else { 2 },
            ..Default::default()
        };
        let slice = VaEncSliceParameterBufferH264 {
            num_macroblocks: mbs_w * mbs_h,
            macroblock_info: VA_INVALID_ID,
            slice_type: if keyframe { 2 } else { 0 },
            idr_pic_id: self.idr_pic_id,
            pic_order_cnt_lsb: (self.poc & 0xffff) as u16,
            direct_spatial_mv_pred_flag: 1,
            ref_pic_list0,
            ref_pic_list1: [VaPictureH264::invalid(); 32],
            ..Default::default()
        };

        let mut rc = vec![0u8; 4 + 60];
        rc[..4].copy_from_slice(&VA_ENC_MISC_RATE_CONTROL.to_ne_bytes());
        rc[4..8].copy_from_slice(&self.bitrate.to_ne_bytes());
        rc[8..12].copy_from_slice(&100u32.to_ne_bytes());
        rc[12..16].copy_from_slice(&500u32.to_ne_bytes());
        rc[28..32].copy_from_slice(&0x8006u32.to_ne_bytes());
        let mut fr = vec![0u8; 4 + 24];
        fr[..4].copy_from_slice(&VA_ENC_MISC_FRAME_RATE.to_ne_bytes());
        fr[4..8].copy_from_slice(&self.fps.to_ne_bytes());

        let seq_bytes = unsafe {
            std::slice::from_raw_parts(&seq as *const _ as *const u8, std::mem::size_of_val(&seq))
        };
        let pic_bytes = unsafe {
            std::slice::from_raw_parts(&pic as *const _ as *const u8, std::mem::size_of_val(&pic))
        };
        let slice_bytes = unsafe {
            std::slice::from_raw_parts(
                &slice as *const _ as *const u8,
                std::mem::size_of_val(&slice),
            )
        };
        let mut created = Vec::new();
        let encode_result = (|| -> Result<Vec<u8>, String> {
            let seq_id = self.create_buffer(VA_ENC_SEQUENCE_PARAMETER_BUFFER, seq_bytes)?;
            created.push(seq_id);
            let pic_id = self.create_buffer(VA_ENC_PICTURE_PARAMETER_BUFFER, pic_bytes)?;
            created.push(pic_id);
            let slice_id = self.create_buffer(VA_ENC_SLICE_PARAMETER_BUFFER, slice_bytes)?;
            created.push(slice_id);
            let rc_id = self.create_buffer(VA_ENC_MISC_PARAMETER_BUFFER, &rc)?;
            created.push(rc_id);
            let fr_id = self.create_buffer(VA_ENC_MISC_PARAMETER_BUFFER, &fr)?;
            created.push(fr_id);
            let mut buffers = [seq_id, pic_id, slice_id, rc_id, fr_id];
            self.api.check(
                unsafe {
                    (self.api.fns.begin_picture)(self.display, self.context_id, input_surface)
                },
                "vaBeginPicture",
            )?;
            self.api.check(
                unsafe {
                    (self.api.fns.render_picture)(
                        self.display,
                        self.context_id,
                        buffers.as_mut_ptr(),
                        buffers.len() as c_int,
                    )
                },
                "vaRenderPicture",
            )?;
            self.api.check(
                unsafe { (self.api.fns.end_picture)(self.display, self.context_id) },
                "vaEndPicture",
            )?;
            self.api.check(
                unsafe { (self.api.fns.sync_buffer)(self.display, coded, 1_000_000_000) },
                "vaSyncBuffer",
            )?;
            self.read_coded(coded)
        })();
        for id in created {
            self.destroy_buffer(id);
        }
        self.destroy_buffer(coded);
        let coded = encode_result?;
        if coded.is_empty() {
            return Ok(EncodedAu {
                data: Vec::new(),
                keyframe: false,
            });
        }
        let mut data = Vec::with_capacity(coded.len() + self.parameter_sets.len());
        if keyframe {
            data.extend_from_slice(&self.parameter_sets);
        }
        data.extend_from_slice(&coded);
        let header = if keyframe { 0x65 } else { 0x41 };
        let mut patched = false;
        for index in 0..data.len().saturating_sub(3) {
            let (prefix, found) = if data[index..].starts_with(&[0, 0, 0, 1]) {
                (4, true)
            } else {
                (3, data[index..].starts_with(&[0, 0, 1]))
            };
            if !found {
                continue;
            }
            let header_index = index + prefix;
            if header_index < data.len() && data[header_index] == 0 {
                data[header_index] = header;
                patched = true;
                break;
            }
            if header_index < data.len() && matches!(data[header_index], 0x41 | 0x65 | 0x61) {
                data[header_index] = header;
                patched = true;
                break;
            }
        }
        if !patched {
            return Err("VAAPI access unit has no NAL start code".into());
        }

        self.reference = Some(VaPictureH264 {
            picture_id: picture_surface,
            frame_idx: self.frame_idx,
            flags: VA_PICTURE_H264_SHORT_TERM_REFERENCE,
            top_field_order_cnt: self.poc,
            bottom_field_order_cnt: self.poc,
            va_reserved: [0; 4],
        });
        self.frame_idx = self.frame_idx.wrapping_add(1);
        self.next_surface ^= 1;
        Ok(EncodedAu { data, keyframe })
    }
}

unsafe impl Send for VaapiEncoder {}

impl VideoEncoder for VaapiEncoder {
    fn encode(&mut self, source: &BgraFrame) -> Result<EncodedAu, String> {
        self.encode_impl(source)
    }

    fn force_keyframe(&mut self) -> Result<(), String> {
        self.force_keyframe = true;
        Ok(())
    }

    fn set_bitrate(&mut self, bitrate: u32) -> Result<(), String> {
        self.bitrate = bitrate;
        Ok(())
    }

    fn meta(&self) -> EncoderMeta {
        EncoderMeta {
            mode: "vaapi",
            id: "vaapi",
            hardware: true,
            preset: "lowLatency",
            profile: "constrained_baseline",
            codec: crate::wire::VideoCodec::H264,
            intra_refresh: false,
        }
    }
}

impl Drop for VaapiEncoder {
    fn drop(&mut self) {
        unsafe {
            if self.image.image_id != 0 {
                (self.api.fns.destroy_image)(self.display, self.image.image_id);
            }
            (self.api.fns.destroy_context)(self.display, self.context_id);
            (self.api.fns.destroy_surfaces)(
                self.display,
                self.surfaces.as_mut_ptr(),
                self.surfaces.len() as c_int,
            );
            (self.api.fns.destroy_config)(self.display, self.config_id);
            (self.api.fns.terminate)(self.display);
        }
        let _ = &self.fd;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layouts_match_libva_headers() {
        assert_eq!(std::mem::size_of::<VaPictureH264>(), 36);
        assert_eq!(std::mem::size_of::<VaCodedBufferSegment>(), 48);
        assert_eq!(std::mem::size_of::<VaImageFormat>(), 48);
        assert_eq!(std::mem::size_of::<VaImage>(), 120);
        assert_eq!(
            std::mem::size_of::<VaEncSequenceParameterBufferH264>(),
            1132
        );
        assert_eq!(std::mem::size_of::<VaEncPictureParameterBufferH264>(), 648);
        assert_eq!(std::mem::size_of::<VaEncSliceParameterBufferH264>(), 3140);
        assert_eq!(
            std::mem::offset_of!(VaEncPictureParameterBufferH264, pic_fields),
            628
        );
        assert_eq!(
            std::mem::offset_of!(VaEncSliceParameterBufferH264, ref_pic_list0),
            36
        );
        assert_eq!(std::mem::offset_of!(VaImage, pitches), 68);
    }

    #[test]
    fn sps_pps_are_annexb_and_decode_shape() {
        let sets = parameter_sets(1_920, 1_080, 60);
        assert!(sets.starts_with(&[0, 0, 0, 1, 0x67]));
        let parsed = crate::wire::h264_parameter_sets(&sets);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0][0] & 0x1f, 7);
        assert_eq!(parsed[1][0] & 0x1f, 8);
    }
    #[test]
    fn vaapi_encodes_h264_with_spspps_and_forced_idr() {
        let mut encoder = match VaapiEncoder::new(320, 240, 60, 2_000_000) {
            Ok(encoder) => encoder,
            Err(error) => {
                println!("VAAPI unavailable; skipping: {error}");
                return;
            }
        };
        let mut frame = vec![0u8; 320 * 240 * 4];
        for index in 0..6 {
            for y in 0..240usize {
                for x in 0..320usize {
                    let p = (y * 320 + x) * 4;
                    let v = ((x * 3 + y * 5 + index * 17) % 251) as u8;
                    frame[p] = v;
                    frame[p + 1] = v.wrapping_mul(3);
                    frame[p + 2] = 255 - v;
                    frame[p + 3] = 255;
                }
            }
            if index == 4 {
                encoder.force_keyframe().unwrap();
            }
            let source = BgraFrame::new(&frame, 320, 240, 320 * 4).unwrap();
            let au = encoder.encode(&source).expect("encode");
            assert!(!au.data.is_empty(), "frame {index} produced no AU");
            assert!(au.data.starts_with(&[0, 0, 0, 1]));
            assert_eq!(au.keyframe, index == 0 || index == 4);
            assert_eq!(
                crate::wire::VideoCodec::H264.random_access(&au.data),
                au.keyframe
            );
            if au.keyframe {
                assert_eq!(crate::wire::h264_parameter_sets(&au.data).len(), 2);
            }
        }
        let meta = encoder.meta();
        assert_eq!(meta.mode, "vaapi");
        assert!(meta.hardware);
        assert_eq!(meta.codec, crate::wire::VideoCodec::H264);
    }

    #[test]
    fn vaapi_round_trips_non_multiple_of_sixteen_dimensions() {
        let (width, height) = (1_366u32, 768u32);
        let mut encoder = match VaapiEncoder::new(width, height, 60, 4_000_000) {
            Ok(encoder) => encoder,
            Err(error) => {
                println!("VAAPI unavailable; skipping: {error}");
                return;
            }
        };
        let Ok(mut decoder) = viewer_decoder::VaapiDecoder::open() else {
            println!("VAAPI decoder unavailable; skipping");
            return;
        };
        let mut frame = vec![0u8; (width * height * 4) as usize];
        for index in 0..4u32 {
            for y in 0..height as usize {
                for x in 0..width as usize {
                    let p = (y * width as usize + x) * 4;
                    let v = ((x * 3 + y * 5 + index as usize * 17) % 251) as u8;
                    frame[p] = v;
                    frame[p + 1] = v.wrapping_mul(3);
                    frame[p + 2] = 255 - v;
                    frame[p + 3] = 255;
                }
            }
            let source = BgraFrame::new(&frame, width, height, width * 4).unwrap();
            let au = encoder.encode(&source).expect("encode");
            let frames = decoder.decode(&au.data, index as i64).expect("decode");
            assert_eq!(frames.len(), 1, "frame {index}");
            assert_eq!((frames[0].width, frames[0].height), (width, height));
            assert_eq!(frames[0].pts_us, index as i64);
        }
    }

    #[test]
    fn vaapi_round_trip_keeps_reference_chain_pixels() {
        let (width, height) = (320u32, 240u32);
        let mut encoder = match VaapiEncoder::new(width, height, 60, 2_000_000) {
            Ok(encoder) => encoder,
            Err(error) => {
                println!("VAAPI unavailable; skipping: {error}");
                return;
            }
        };
        let Ok(mut reference) = viewer_decoder::OpenH264Decoder::open() else {
            println!("OpenH264 unavailable; skipping");
            return;
        };
        let frames = [
            (255u8, 0u8, 0u8),
            (0, 255, 0),
            (0, 0, 255),
            (220, 200, 180),
            (30, 60, 90),
            (255, 255, 255),
            (0, 0, 0),
        ];
        let mut bgra = vec![0u8; (width * height * 4) as usize];
        for (index, &(b, g, r)) in frames.iter().enumerate() {
            for pixel in bgra.as_chunks_mut::<4>().0 {
                pixel[0] = b;
                pixel[1] = g;
                pixel[2] = r;
                pixel[3] = 255;
            }
            if index == 4 {
                encoder.force_keyframe().unwrap();
            }
            let source = BgraFrame::new(&bgra, width, height, width * 4).unwrap();
            let au = encoder.encode(&source).expect("encode");
            let pts = index as i64 * 16_666;
            let expected = reference.decode(&au.data, pts).expect("decode");
            assert_eq!(expected.len(), 1, "frame {index}");
            assert_eq!((expected[0].width, expected[0].height), (width, height));
            let expected_y =
                (((66 * r as i32 + 129 * g as i32 + 25 * b as i32 + 128) >> 8) + 16) as u8;
            let expected_u =
                (((-38 * r as i32 - 74 * g as i32 + 112 * b as i32 + 128) >> 8) + 128) as u8;
            let expected_v =
                (((112 * r as i32 - 94 * g as i32 - 18 * b as i32 + 128) >> 8) + 128) as u8;
            for (plane, want) in [
                (&expected[0].y, expected_y),
                (&expected[0].u, expected_u),
                (&expected[0].v, expected_v),
            ] {
                let max = plane
                    .iter()
                    .map(|sample| sample.abs_diff(want))
                    .max()
                    .unwrap_or(0);
                assert!(
                    max <= 10,
                    "frame {index} color ({b},{g},{r}) want {want} max diff {max}"
                );
            }
        }
    }

    #[test]
    fn vaapi_encodes_across_frame_number_wrap() {
        let (width, height) = (320u32, 240u32);
        let mut encoder = match VaapiEncoder::new(width, height, 60, 1_000_000) {
            Ok(encoder) => encoder,
            Err(error) => {
                println!("VAAPI unavailable; skipping: {error}");
                return;
            }
        };
        let bgra = vec![120u8; (width * height * 4) as usize];
        for index in 0..290u32 {
            if index == 0 || index == 270 {
                encoder.force_keyframe().unwrap();
            }
            let source = BgraFrame::new(&bgra, width, height, width * 4).unwrap();
            let au = encoder.encode(&source).expect("encode");
            assert!(!au.data.is_empty(), "frame {index} produced no AU");
            assert_eq!(au.keyframe, index == 0 || index == 270);
        }
    }
}
