//! Linux VAAPI hardware decoder for H.264 (Baseline/Main/High) and HEVC Main
//! 8-bit. Libva is loaded at runtime, surfaces are drawn on DRM render nodes,
//! and decoded NV12 frames are copied to planar YUV for the shared viewer.
use super::{DecodedFrame, DesktopDecodeError as Error};
use crate::{split_annexb, NalView, VideoCodec};
use libloading::Library;
use std::ffi::{c_int, c_uint, c_void};
use std::fs::File;
use std::os::fd::AsRawFd;
use std::path::Path;
use std::ptr;

type Display = *mut c_void;
type Status = c_int;
type ConfigId = u32;
type ContextId = u32;
type SurfaceId = u32;
type BufferId = u32;
type ImageId = u32;

const SUCCESS: Status = 0;
const RT_FORMAT_YUV420: u32 = 1;
const PROFILE_H264_MAIN: c_int = 6;
const PROFILE_H264_HIGH: c_int = 7;
const PROFILE_H264_CONSTRAINED_BASELINE: c_int = 13;
const ENTRYPOINT_VLD: c_uint = 1;
const BUFFER_PICTURE: u32 = 0;
const BUFFER_IQ_MATRIX: u32 = 1;
const BUFFER_SLICE_PARAM: u32 = 4;
const BUFFER_SLICE_DATA: u32 = 5;
const INVALID_SURFACE: u32 = u32::MAX;
const INVALID_PICTURE: u32 = 0x1;
const SHORT_TERM_REFERENCE: u32 = 0x8;
const VA_PICTURE_HEVC_RPS_ST_CURR_BEFORE: u32 = 0x10;
const VA_PICTURE_HEVC_RPS_ST_CURR_AFTER: u32 = 0x20;
const VA_PICTURE_HEVC_RPS_LT_CURR: u32 = 0x40;
const VA_PICTURE_HEVC_LONG_TERM_REFERENCE: u32 = 0x8;

#[repr(C)]
#[derive(Clone, Copy)]
struct VaPictureH264 {
    picture_id: u32,
    frame_idx: u32,
    flags: u32,
    top_field_order_cnt: i32,
    bottom_field_order_cnt: i32,
    reserved: [u32; 4],
}

impl Default for VaPictureH264 {
    fn default() -> Self {
        Self {
            picture_id: INVALID_SURFACE,
            frame_idx: 0,
            flags: INVALID_PICTURE,
            top_field_order_cnt: 0,
            bottom_field_order_cnt: 0,
            reserved: [0; 4],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct VaPictureParameterH264 {
    curr_pic: VaPictureH264,
    reference_frames: [VaPictureH264; 16],
    picture_width_in_mbs_minus1: u16,
    picture_height_in_mbs_minus1: u16,
    bit_depth_luma_minus8: u8,
    bit_depth_chroma_minus8: u8,
    num_ref_frames: u8,
    seq_fields: u32,
    num_slice_groups_minus1: u8,
    slice_group_map_type: u8,
    slice_group_change_rate_minus1: u16,
    pic_init_qp_minus26: i8,
    pic_init_qs_minus26: i8,
    chroma_qp_index_offset: i8,
    second_chroma_qp_index_offset: i8,
    pic_fields: u32,
    frame_num: u16,
    reserved: [u32; 8],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct VaIqMatrixH264 {
    scaling_list_4x4: [[u8; 16]; 6],
    scaling_list_8x8: [[u8; 64]; 2],
    reserved: [u32; 4],
}

impl Default for VaIqMatrixH264 {
    fn default() -> Self {
        Self {
            scaling_list_4x4: [[16; 16]; 6],
            scaling_list_8x8: [[16; 64]; 2],
            reserved: [0; 4],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct VaSliceParameterH264 {
    slice_data_size: u32,
    slice_data_offset: u32,
    slice_data_flag: u32,
    slice_data_bit_offset: u16,
    first_mb_in_slice: u16,
    slice_type: u8,
    direct_spatial_mv_pred_flag: u8,
    num_ref_idx_l0_active_minus1: u8,
    num_ref_idx_l1_active_minus1: u8,
    cabac_init_idc: u8,
    slice_qp_delta: i8,
    disable_deblocking_filter_idc: u8,
    slice_alpha_c0_offset_div2: i8,
    slice_beta_offset_div2: i8,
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
    reserved: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct VaSurfaceAttrib {
    type_: u32,
    flags: u32,
    value: [u32; 4],
}

const VA_SURFACE_ATTRIB_PIXEL_FORMAT: u32 = 1;
const VA_SURFACE_ATTRIB_MEMORY_TYPE: u32 = 6;
const VA_SURFACE_ATTRIB_SETTABLE: u32 = 2;
const VA_GENERIC_VALUE_TYPE_INT: u32 = 1;
const VA_FOURCC_NV12: u32 = 0x3231_564e;
const VA_SURFACE_ATTRIB_MEM_TYPE_VA: u32 = 1;

fn surface_attribs() -> [VaSurfaceAttrib; 2] {
    [
        VaSurfaceAttrib {
            type_: VA_SURFACE_ATTRIB_PIXEL_FORMAT,
            flags: VA_SURFACE_ATTRIB_SETTABLE,
            value: [VA_GENERIC_VALUE_TYPE_INT, 0, VA_FOURCC_NV12, 0],
        },
        VaSurfaceAttrib {
            type_: VA_SURFACE_ATTRIB_MEMORY_TYPE,
            flags: VA_SURFACE_ATTRIB_SETTABLE,
            value: [
                VA_GENERIC_VALUE_TYPE_INT,
                0,
                VA_SURFACE_ATTRIB_MEM_TYPE_VA,
                0,
            ],
        },
    ]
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
    reserved: [u32; 4],
}

#[derive(Clone, Copy)]
struct VisibleRect {
    width: u32,
    height: u32,
    left: u32,
    top: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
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
    reserved: [u32; 4],
}

struct Fns {
    get_display_drm: unsafe extern "C" fn(c_int) -> Display,
    initialize: unsafe extern "C" fn(Display, *mut c_int, *mut c_int) -> Status,
    terminate: unsafe extern "C" fn(Display) -> Status,
    create_config:
        unsafe extern "C" fn(Display, c_int, c_uint, *mut c_void, c_int, *mut ConfigId) -> Status,
    destroy_config: unsafe extern "C" fn(Display, ConfigId) -> Status,
    create_surfaces: unsafe extern "C" fn(
        Display,
        c_uint,
        c_uint,
        c_uint,
        *mut SurfaceId,
        c_uint,
        *mut c_void,
        c_uint,
    ) -> Status,
    destroy_surfaces: unsafe extern "C" fn(Display, *mut SurfaceId, c_int) -> Status,
    create_context: unsafe extern "C" fn(
        Display,
        ConfigId,
        c_int,
        c_int,
        c_int,
        *mut SurfaceId,
        c_int,
        *mut ContextId,
    ) -> Status,
    destroy_context: unsafe extern "C" fn(Display, ContextId) -> Status,
    create_buffer: unsafe extern "C" fn(
        Display,
        ContextId,
        c_uint,
        c_uint,
        c_uint,
        *mut c_void,
        *mut BufferId,
    ) -> Status,
    destroy_buffer: unsafe extern "C" fn(Display, BufferId) -> Status,
    map_buffer: unsafe extern "C" fn(Display, BufferId, *mut *mut c_void) -> Status,
    unmap_buffer: unsafe extern "C" fn(Display, BufferId) -> Status,
    begin_picture: unsafe extern "C" fn(Display, ContextId, SurfaceId) -> Status,
    render_picture: unsafe extern "C" fn(Display, ContextId, *mut BufferId, c_int) -> Status,
    end_picture: unsafe extern "C" fn(Display, ContextId) -> Status,
    sync_surface: unsafe extern "C" fn(Display, SurfaceId) -> Status,
    derive_image: unsafe extern "C" fn(Display, SurfaceId, *mut VaImage) -> Status,
    destroy_image: unsafe extern "C" fn(Display, ImageId) -> Status,
    error_str: unsafe extern "C" fn(Status) -> *const std::os::raw::c_char,
}

struct VaApi {
    fns: Fns,
    _va: Library,
    _drm: Library,
}

fn symbol<T: Copy>(library: &Library, name: &[u8]) -> Result<T, Error> {
    unsafe { library.get::<T>(name).map(|value| *value) }.map_err(|error| {
        Error::LibraryUnavailable(format!(
            "VAAPI symbol {}: {error}",
            String::from_utf8_lossy(name)
        ))
    })
}

impl VaApi {
    fn load() -> Result<Self, Error> {
        let va = ["libva.so.2", "libva.so"]
            .iter()
            .find_map(|name| unsafe { Library::new(name).ok() })
            .ok_or_else(|| Error::LibraryUnavailable("libva.so.2 unavailable".into()))?;
        let drm = ["libva-drm.so.2", "libva-drm.so"]
            .iter()
            .find_map(|name| unsafe { Library::new(name).ok() })
            .ok_or_else(|| Error::LibraryUnavailable("libva-drm.so.2 unavailable".into()))?;
        Ok(Self {
            fns: Fns {
                get_display_drm: symbol(&drm, b"vaGetDisplayDRM\0")?,
                initialize: symbol(&va, b"vaInitialize\0")?,
                terminate: symbol(&va, b"vaTerminate\0")?,
                create_config: symbol(&va, b"vaCreateConfig\0")?,
                destroy_config: symbol(&va, b"vaDestroyConfig\0")?,
                create_surfaces: symbol(&va, b"vaCreateSurfaces\0")?,
                destroy_surfaces: symbol(&va, b"vaDestroySurfaces\0")?,
                create_context: symbol(&va, b"vaCreateContext\0")?,
                destroy_context: symbol(&va, b"vaDestroyContext\0")?,
                create_buffer: symbol(&va, b"vaCreateBuffer\0")?,
                destroy_buffer: symbol(&va, b"vaDestroyBuffer\0")?,
                map_buffer: symbol(&va, b"vaMapBuffer\0")?,
                unmap_buffer: symbol(&va, b"vaUnmapBuffer\0")?,
                begin_picture: symbol(&va, b"vaBeginPicture\0")?,
                render_picture: symbol(&va, b"vaRenderPicture\0")?,
                end_picture: symbol(&va, b"vaEndPicture\0")?,
                sync_surface: symbol(&va, b"vaSyncSurface\0")?,
                derive_image: symbol(&va, b"vaDeriveImage\0")?,
                destroy_image: symbol(&va, b"vaDestroyImage\0")?,
                error_str: symbol(&va, b"vaErrorStr\0")?,
            },
            _va: va,
            _drm: drm,
        })
    }

    fn status_text(&self, status: Status) -> String {
        if status == SUCCESS {
            return "success".into();
        }
        unsafe {
            let ptr = (self.fns.error_str)(status);
            if ptr.is_null() {
                status.to_string()
            } else {
                format!(
                    "{} ({})",
                    std::ffi::CStr::from_ptr(ptr).to_string_lossy(),
                    status
                )
            }
        }
    }
}

struct BitReader {
    data: Vec<u8>,
    bit: usize,
}

impl BitReader {
    fn new(data: Vec<u8>) -> Self {
        Self { data, bit: 0 }
    }

    fn bits_left(&self) -> usize {
        self.data.len() * 8 - self.bit
    }

    fn bit(&mut self) -> Result<u32, Error> {
        if self.bit >= self.data.len() * 8 {
            return Err(Error::Decode(1));
        }
        let value = u32::from((self.data[self.bit / 8] >> (7 - self.bit % 8)) & 1);
        self.bit += 1;
        Ok(value)
    }

    fn u(&mut self, count: u32) -> Result<u32, Error> {
        if count > 32 || self.bits_left() < count as usize {
            return Err(Error::Decode(1));
        }
        let mut value = 0u32;
        for _ in 0..count {
            value = (value << 1) | self.bit()?;
        }
        Ok(value)
    }

    fn ue(&mut self) -> Result<u32, Error> {
        let mut zeros = 0u32;
        while self.bit()? == 0 {
            zeros += 1;
            if zeros > 31 {
                return Err(Error::Decode(1));
            }
        }
        if zeros == 0 {
            return Ok(0);
        }
        Ok(((1u32 << zeros) - 1) + self.u(zeros)?)
    }

    fn se(&mut self) -> Result<i32, Error> {
        let code = self.ue()?;
        let magnitude = code.div_ceil(2);
        let value = i32::try_from(magnitude).map_err(|_| Error::Decode(1))?;
        Ok(if code % 2 == 1 { value } else { -value })
    }

    fn more_rbsp_data(&self) -> bool {
        if self.bit >= self.data.len() * 8 {
            return false;
        }
        for index in (self.bit..self.data.len() * 8).rev() {
            if (self.data[index / 8] >> (7 - index % 8)) & 1 == 1 {
                return index > self.bit;
            }
        }
        false
    }
}

fn rbsp(nal_payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(nal_payload.len());
    let mut zeros = 0;
    for &byte in nal_payload {
        if zeros >= 2 && byte == 3 {
            zeros = 0;
            continue;
        }
        out.push(byte);
        zeros = if byte == 0 { zeros + 1 } else { 0 };
    }
    out
}

fn skip_scaling_list(reader: &mut BitReader, size: usize) -> Result<(), Error> {
    let mut last = 8i32;
    let mut next = 8i32;
    for _ in 0..size {
        if next != 0 {
            next = (last + reader.se()? + 256) % 256;
        }
        last = if next == 0 { last } else { next };
    }
    Ok(())
}

#[derive(Clone, Debug)]
struct Sps {
    profile_idc: u8,
    chroma_format_idc: u32,
    separate_colour_plane_flag: bool,
    bit_depth_luma_minus8: u32,
    bit_depth_chroma_minus8: u32,
    gaps_in_frame_num_value_allowed_flag: bool,
    log2_max_frame_num_minus4: u32,
    pic_order_cnt_type: u32,
    log2_max_pic_order_cnt_lsb_minus4: u32,
    delta_pic_order_always_zero_flag: bool,
    max_num_ref_frames: u32,
    width_in_mbs: u32,
    height_in_map_units: u32,
    frame_mbs_only_flag: bool,
    mb_adaptive_frame_field_flag: bool,
    direct_8x8_inference_flag: bool,
    width: u32,
    height: u32,
    crop_left: u32,
    crop_top: u32,
    raw: Vec<u8>,
}

impl Sps {
    fn parse(nal: &[u8]) -> Result<Self, Error> {
        if nal.len() < 4 || nal[0] & 0x1f != 7 {
            return Err(Error::Decode(1));
        }
        let mut reader = BitReader::new(rbsp(&nal[1..]));
        let profile_idc = reader.u(8)? as u8;
        let _constraint_flags = reader.u(8)?;
        let _level_idc = reader.u(8)?;
        let _sps_id = reader.ue()?;
        let mut chroma_format_idc = 1;
        let mut separate_colour_plane_flag = false;
        let mut bit_depth_luma_minus8 = 0;
        let mut bit_depth_chroma_minus8 = 0;
        let high = matches!(
            profile_idc,
            100 | 110 | 122 | 244 | 44 | 83 | 86 | 118 | 128 | 138 | 139 | 134 | 135
        );
        if high {
            chroma_format_idc = reader.ue()?;
            if chroma_format_idc == 3 {
                separate_colour_plane_flag = reader.bit()? == 1;
            }
            bit_depth_luma_minus8 = reader.ue()?;
            bit_depth_chroma_minus8 = reader.ue()?;
            let _qp_bypass = reader.bit()?;
            let scaling_matrix_present = reader.bit()?;
            if scaling_matrix_present == 1 {
                let count = if chroma_format_idc != 3 { 8 } else { 12 };
                for index in 0..count {
                    if reader.bit()? == 1 {
                        skip_scaling_list(&mut reader, if index < 6 { 16 } else { 64 })?;
                    }
                }
            }
        }
        let log2_max_frame_num_minus4 = reader.ue()?;
        let pic_order_cnt_type = reader.ue()?;
        let mut log2_max_pic_order_cnt_lsb_minus4 = 0;
        let mut delta_pic_order_always_zero_flag = false;
        match pic_order_cnt_type {
            0 => log2_max_pic_order_cnt_lsb_minus4 = reader.ue()?,
            1 => {
                delta_pic_order_always_zero_flag = reader.bit()? == 1;
                let _offset_non_ref = reader.se()?;
                let _offset_top_bottom = reader.se()?;
                let cycle = reader.ue()?;
                if cycle > 255 {
                    return Err(Error::Decode(1));
                }
                for _ in 0..cycle {
                    let _ = reader.se()?;
                }
            }
            2 => {}
            _ => return Err(Error::Decode(1)),
        }
        let max_num_ref_frames = reader.ue()?;
        let gaps_in_frame_num_value_allowed_flag = reader.bit()? == 1;
        let width_in_mbs = reader.ue()? + 1;
        let height_in_map_units = reader.ue()? + 1;
        let frame_mbs_only_flag = reader.bit()? == 1;
        let mut mb_adaptive_frame_field_flag = false;
        if !frame_mbs_only_flag {
            mb_adaptive_frame_field_flag = reader.bit()? == 1;
        }
        let direct_8x8_inference_flag = reader.bit()? == 1;
        let frame_cropping_flag = reader.bit()? == 1;
        let mut crop = [0u32; 4];
        if frame_cropping_flag {
            for value in &mut crop {
                *value = reader.ue()?;
            }
        }
        let vui_present = reader.bit()? == 1;
        if vui_present {
            // VUI only affects display metadata, not decoding parameters.
        }
        let chroma_array_type = if separate_colour_plane_flag {
            0
        } else {
            chroma_format_idc
        };
        let sub_width_c = if chroma_array_type == 1 || chroma_array_type == 2 {
            2
        } else {
            1
        };
        let sub_height_c = if chroma_array_type == 1 { 2 } else { 1 };
        let crop_unit_x = if chroma_array_type == 0 {
            1
        } else {
            sub_width_c
        };
        let crop_unit_y = if chroma_array_type == 0 {
            2 - u32::from(frame_mbs_only_flag)
        } else {
            sub_height_c * (2 - u32::from(frame_mbs_only_flag))
        };
        let width = width_in_mbs * 16 - (crop[0] + crop[1]) * crop_unit_x;
        let height = height_in_map_units * 16 * (2 - u32::from(frame_mbs_only_flag))
            - (crop[2] + crop[3]) * crop_unit_y;
        Ok(Self {
            profile_idc,
            chroma_format_idc,
            separate_colour_plane_flag,
            bit_depth_luma_minus8,
            bit_depth_chroma_minus8,
            gaps_in_frame_num_value_allowed_flag,
            log2_max_frame_num_minus4,
            pic_order_cnt_type,
            log2_max_pic_order_cnt_lsb_minus4,
            delta_pic_order_always_zero_flag,
            max_num_ref_frames,
            width_in_mbs,
            height_in_map_units,
            frame_mbs_only_flag,
            mb_adaptive_frame_field_flag,
            direct_8x8_inference_flag,
            width,
            height,
            crop_left: crop[0] * crop_unit_x,
            crop_top: crop[2] * crop_unit_y,
            raw: nal.to_vec(),
        })
    }

    fn profile(&self) -> c_int {
        match self.profile_idc {
            66 => PROFILE_H264_CONSTRAINED_BASELINE,
            77 => PROFILE_H264_MAIN,
            100 | 110 | 122 | 244 => PROFILE_H264_HIGH,
            _ => PROFILE_H264_HIGH,
        }
    }

    fn seq_fields(&self) -> u32 {
        (self.chroma_format_idc & 0x3)
            | (u32::from(self.separate_colour_plane_flag) << 2)
            | (u32::from(self.gaps_in_frame_num_value_allowed_flag) << 3)
            | (u32::from(self.frame_mbs_only_flag) << 4)
            | (u32::from(self.mb_adaptive_frame_field_flag) << 5)
            | (u32::from(self.direct_8x8_inference_flag) << 6)
            | (1 << 7)
            | ((self.log2_max_frame_num_minus4 & 0xf) << 8)
            | ((self.pic_order_cnt_type & 0x3) << 12)
            | ((self.log2_max_pic_order_cnt_lsb_minus4 & 0xf) << 14)
            | (u32::from(self.delta_pic_order_always_zero_flag) << 18)
    }
}

#[derive(Clone, Debug)]
struct Pps {
    entropy_coding_mode_flag: bool,
    bottom_field_pic_order_in_frame_present_flag: bool,
    num_ref_idx_l0_default_active_minus1: u8,
    num_ref_idx_l1_default_active_minus1: u8,
    weighted_pred_flag: bool,
    weighted_bipred_idc: u8,
    pic_init_qp_minus26: i8,
    pic_init_qs_minus26: i8,
    chroma_qp_index_offset: i8,
    second_chroma_qp_index_offset: i8,
    deblocking_filter_control_present_flag: bool,
    constrained_intra_pred_flag: bool,
    redundant_pic_cnt_present_flag: bool,
    transform_8x8_mode_flag: bool,
    raw: Vec<u8>,
}

impl Pps {
    fn parse(nal: &[u8], chroma_format_idc: u32) -> Result<Self, Error> {
        if nal.len() < 2 || nal[0] & 0x1f != 8 {
            return Err(Error::Decode(1));
        }
        let mut reader = BitReader::new(rbsp(&nal[1..]));
        let _pps_id = reader.ue()?;
        let _sps_id = reader.ue()?;
        let entropy_coding_mode_flag = reader.bit()? == 1;
        let bottom_field_pic_order_in_frame_present_flag = reader.bit()? == 1;
        let num_slice_groups_minus1 = reader.ue()?;
        if num_slice_groups_minus1 != 0 {
            return Err(Error::Decode(1));
        }
        let num_ref_idx_l0_default_active_minus1 = reader.ue()? as u8;
        let num_ref_idx_l1_default_active_minus1 = reader.ue()? as u8;
        let weighted_pred_flag = reader.bit()? == 1;
        let weighted_bipred_idc = reader.u(2)? as u8;
        let pic_init_qp_minus26 = reader.se()? as i8;
        let pic_init_qs_minus26 = reader.se()? as i8;
        let chroma_qp_index_offset = reader.se()? as i8;
        let deblocking_filter_control_present_flag = reader.bit()? == 1;
        let constrained_intra_pred_flag = reader.bit()? == 1;
        let redundant_pic_cnt_present_flag = reader.bit()? == 1;
        let mut transform_8x8_mode_flag = false;
        let mut second_chroma_qp_index_offset = 0;
        if reader.more_rbsp_data() {
            transform_8x8_mode_flag = reader.bit()? == 1;
            let scaling_present = reader.bit()? == 1;
            if scaling_present {
                let count = 6 + if chroma_format_idc != 3 { 2 } else { 6 };
                for index in 0..count {
                    if reader.bit()? == 1 {
                        skip_scaling_list(&mut reader, if index < 6 { 16 } else { 64 })?;
                    }
                }
            }
            if reader.more_rbsp_data() {
                second_chroma_qp_index_offset = reader.se()? as i8;
            }
        }
        Ok(Self {
            entropy_coding_mode_flag,
            bottom_field_pic_order_in_frame_present_flag,
            num_ref_idx_l0_default_active_minus1,
            num_ref_idx_l1_default_active_minus1,
            weighted_pred_flag,
            weighted_bipred_idc,
            pic_init_qp_minus26,
            pic_init_qs_minus26,
            chroma_qp_index_offset,
            second_chroma_qp_index_offset,
            deblocking_filter_control_present_flag,
            constrained_intra_pred_flag,
            redundant_pic_cnt_present_flag,
            transform_8x8_mode_flag,
            raw: nal.to_vec(),
        })
    }
}

#[derive(Clone, Copy, Default)]
struct Weight {
    luma_flag: bool,
    luma: i16,
    luma_offset: i16,
    chroma_flag: bool,
    chroma: [i16; 2],
    chroma_offset: [i16; 2],
}

#[derive(Clone, Copy, Default)]
struct PredWeight {
    luma_log2: u8,
    chroma_log2: u8,
    l0: [Weight; 32],
    l1: [Weight; 32],
}

struct SliceHeader {
    first_mb_in_slice: u32,
    slice_type: u8,
    frame_num: u32,
    field_pic_flag: bool,
    bottom_field_flag: bool,
    idr: bool,
    nal_ref_idc: u8,
    pic_order_cnt_lsb: u32,
    direct_spatial_mv_pred_flag: bool,
    num_ref_idx_l0_active_minus1: u8,
    num_ref_idx_l1_active_minus1: u8,
    cabac_init_idc: u8,
    slice_qp_delta: i8,
    disable_deblocking_filter_idc: u8,
    slice_alpha_c0_offset_div2: i8,
    slice_beta_offset_div2: i8,
    weights: PredWeight,
    data_bit_offset: u16,
}

fn parse_ref_pic_list_modification(reader: &mut BitReader) -> Result<(), Error> {
    loop {
        let idc = reader.ue()?;
        match idc {
            3 => break,
            0..=2 => {
                let _ = reader.ue()?;
                if idc == 2 {
                    let _ = reader.ue()?;
                }
            }
            _ => return Err(Error::Decode(1)),
        }
        if reader.bit >= reader.data.len() * 8 {
            return Err(Error::Decode(1));
        }
    }
    Ok(())
}

fn parse_pred_weight(
    reader: &mut BitReader,
    chroma_format_idc: u32,
    l0_count: usize,
    l1_count: usize,
) -> Result<PredWeight, Error> {
    let mut weights = PredWeight {
        luma_log2: reader.ue()? as u8,
        ..PredWeight::default()
    };
    if chroma_format_idc != 0 {
        weights.chroma_log2 = reader.ue()? as u8;
    }
    let default_luma = 1i16.checked_shl(u32::from(weights.luma_log2)).unwrap_or(0);
    let default_chroma = 1i16
        .checked_shl(u32::from(weights.chroma_log2))
        .unwrap_or(0);
    for list in 0..=1 {
        let count = if list == 0 { l0_count } else { l1_count };
        if list == 1 && l1_count == 0 {
            continue;
        }
        let entries = if list == 0 {
            &mut weights.l0
        } else {
            &mut weights.l1
        };
        for entry in entries.iter_mut().take(count.min(32)) {
            let luma_flag = reader.bit()? == 1;
            entry.luma_flag = luma_flag;
            if luma_flag {
                entry.luma = reader.se()? as i16;
                entry.luma_offset = reader.se()? as i16;
            } else {
                entry.luma = default_luma;
                entry.luma_offset = 0;
            }
            let chroma_flag = if chroma_format_idc != 0 {
                reader.bit()? == 1
            } else {
                false
            };
            entry.chroma_flag = chroma_flag;
            if chroma_flag {
                for component in 0..chroma_format_idc.min(2) as usize {
                    entry.chroma[component] = reader.se()? as i16;
                    entry.chroma_offset[component] = reader.se()? as i16;
                }
            } else {
                entry.chroma = [default_chroma; 2];
                entry.chroma_offset = [0; 2];
            }
        }
    }
    Ok(weights)
}

fn skip_dec_ref_pic_marking(
    reader: &mut BitReader,
    idr: bool,
    nal_ref_idc: u8,
) -> Result<(), Error> {
    if nal_ref_idc == 0 {
        return Ok(());
    }
    if idr {
        let _no_output = reader.bit()?;
        let _long_term = reader.bit()?;
        return Ok(());
    }
    let adaptive = reader.bit()? == 1;
    if adaptive {
        loop {
            let operation = reader.ue()?;
            match operation {
                0 => break,
                1 | 3 => {
                    let _diff = reader.ue()?;
                    if operation == 3 {
                        let _long_term_frame_idx = reader.ue()?;
                    }
                }
                2 => {
                    let _long_term_pic_num = reader.ue()?;
                }
                4 => {
                    let _max_long_term_frame_idx_plus1 = reader.ue()?;
                }
                5 => {}
                6 => {
                    let _long_term_frame_idx = reader.ue()?;
                }
                _ => return Err(Error::Decode(1)),
            }
        }
    }
    Ok(())
}

fn parse_slice_header(nal: &[u8], sps: &Sps, pps: &Pps) -> Result<SliceHeader, Error> {
    let nal_type = nal[0] & 0x1f;
    let idr = nal_type == 5;
    let nal_ref_idc = (nal[0] >> 5) & 3;
    let mut reader = BitReader::new(rbsp(&nal[1..]));
    let first_mb_in_slice = reader.ue()?;
    let slice_type_raw = reader.ue()?;
    let slice_type = (slice_type_raw % 5) as u8;
    let _pps_id = reader.ue()?;
    if sps.separate_colour_plane_flag {
        let _colour_plane_id = reader.u(2)?;
    }
    let frame_num_bits = sps.log2_max_frame_num_minus4 + 4;
    let frame_num = reader.u(frame_num_bits)?;
    let mut field_pic_flag = false;
    let mut bottom_field_flag = false;
    if !sps.frame_mbs_only_flag {
        field_pic_flag = reader.bit()? == 1;
        if field_pic_flag {
            bottom_field_flag = reader.bit()? == 1;
        }
    }
    if idr {
        let _idr_pic_id = reader.ue()?;
    }
    let mut pic_order_cnt_lsb = 0;
    if sps.pic_order_cnt_type == 0 {
        pic_order_cnt_lsb = reader.u(sps.log2_max_pic_order_cnt_lsb_minus4 + 4)?;
        if pps.bottom_field_pic_order_in_frame_present_flag && !field_pic_flag {
            let _delta_pic_order_cnt_bottom = reader.se()?;
        }
    } else if sps.pic_order_cnt_type == 1 && !sps.delta_pic_order_always_zero_flag {
        let _delta_pic_order_cnt_0 = reader.se()?;
        if pps.bottom_field_pic_order_in_frame_present_flag && !field_pic_flag {
            let _delta_pic_order_cnt_1 = reader.se()?;
        }
    }
    if pps.redundant_pic_cnt_present_flag {
        let _redundant_pic_cnt = reader.ue()?;
    }
    let is_i = slice_type == 2 || slice_type == 4;
    let is_p = slice_type == 0 || slice_type == 3;
    let is_b = slice_type == 1;
    let mut direct_spatial_mv_pred_flag = false;
    if is_b {
        direct_spatial_mv_pred_flag = reader.bit()? == 1;
    }
    let mut num_ref_idx_l0_active_minus1 = pps.num_ref_idx_l0_default_active_minus1;
    let mut num_ref_idx_l1_active_minus1 = pps.num_ref_idx_l1_default_active_minus1;
    if is_p || is_b {
        let override_flag = reader.bit()? == 1;
        if override_flag {
            num_ref_idx_l0_active_minus1 = reader.ue()? as u8;
            if is_b {
                num_ref_idx_l1_active_minus1 = reader.ue()? as u8;
            }
        }
    }
    if !is_i {
        if reader.bit()? == 1 {
            parse_ref_pic_list_modification(&mut reader)?;
        }
        if is_b && reader.bit()? == 1 {
            parse_ref_pic_list_modification(&mut reader)?;
        }
    }
    let mut weights = PredWeight::default();
    let weighted = (pps.weighted_pred_flag && is_p) || (pps.weighted_bipred_idc == 1 && is_b);
    if weighted {
        let l0 = usize::from(num_ref_idx_l0_active_minus1) + 1;
        let l1 = if is_b {
            usize::from(num_ref_idx_l1_active_minus1) + 1
        } else {
            0
        };
        weights = parse_pred_weight(&mut reader, sps.chroma_format_idc, l0, l1)?;
    }
    skip_dec_ref_pic_marking(&mut reader, idr, nal_ref_idc)?;
    let mut cabac_init_idc = 0;
    if pps.entropy_coding_mode_flag && !is_i {
        cabac_init_idc = reader.ue()? as u8;
    }
    let slice_qp_delta = reader.se()? as i8;
    if slice_type == 3 || slice_type == 4 {
        if slice_type == 3 {
            let _sp_for_switch_flag = reader.bit()?;
        }
        let _slice_qs_delta = reader.se()?;
    }
    let mut disable_deblocking_filter_idc = 0;
    let mut slice_alpha_c0_offset_div2 = 0;
    let mut slice_beta_offset_div2 = 0;
    if pps.deblocking_filter_control_present_flag {
        disable_deblocking_filter_idc = reader.ue()? as u8;
        if disable_deblocking_filter_idc != 1 {
            slice_alpha_c0_offset_div2 = reader.se()? as i8;
            slice_beta_offset_div2 = reader.se()? as i8;
        }
    }
    let data_bit_offset = u16::try_from(8 + reader.bit).map_err(|_| Error::Decode(1))?;
    Ok(SliceHeader {
        first_mb_in_slice,
        slice_type,
        frame_num,
        field_pic_flag,
        bottom_field_flag,
        idr,
        nal_ref_idc,
        pic_order_cnt_lsb,
        direct_spatial_mv_pred_flag,
        num_ref_idx_l0_active_minus1,
        num_ref_idx_l1_active_minus1,
        cabac_init_idc,
        slice_qp_delta,
        disable_deblocking_filter_idc,
        slice_alpha_c0_offset_div2,
        slice_beta_offset_div2,
        weights,
        data_bit_offset,
    })
}

const PROFILE_HEVC_MAIN: c_int = 17;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct VaPictureHevc {
    picture_id: u32,
    pic_order_cnt: i32,
    flags: u32,
    reserved: [u32; 4],
}

impl VaPictureHevc {
    fn invalid() -> Self {
        Self {
            picture_id: INVALID_SURFACE,
            pic_order_cnt: 0,
            flags: INVALID_PICTURE,
            reserved: [0; 4],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct VaPictureParameterHevc {
    curr_pic: VaPictureHevc,
    reference_frames: [VaPictureHevc; 15],
    pic_width_in_luma_samples: u16,
    pic_height_in_luma_samples: u16,
    pic_fields: u32,
    sps_max_dec_pic_buffering_minus1: u8,
    bit_depth_luma_minus8: u8,
    bit_depth_chroma_minus8: u8,
    pcm_sample_bit_depth_luma_minus1: u8,
    pcm_sample_bit_depth_chroma_minus1: u8,
    log2_min_luma_coding_block_size_minus3: u8,
    log2_diff_max_min_luma_coding_block_size: u8,
    log2_min_transform_block_size_minus2: u8,
    log2_diff_max_min_transform_block_size: u8,
    log2_min_pcm_luma_coding_block_size_minus3: u8,
    log2_diff_max_min_pcm_luma_coding_block_size: u8,
    max_transform_hierarchy_depth_intra: u8,
    max_transform_hierarchy_depth_inter: u8,
    init_qp_minus26: i8,
    diff_cu_qp_delta_depth: u8,
    pps_cb_qp_offset: i8,
    pps_cr_qp_offset: i8,
    log2_parallel_merge_level_minus2: u8,
    num_tile_columns_minus1: u8,
    num_tile_rows_minus1: u8,
    column_width_minus1: [u16; 19],
    row_height_minus1: [u16; 21],
    slice_parsing_fields: u32,
    log2_max_pic_order_cnt_lsb_minus4: u8,
    num_short_term_ref_pic_sets: u8,
    num_long_term_ref_pics_sps: u8,
    num_ref_idx_l0_default_active_minus1: u8,
    num_ref_idx_l1_default_active_minus1: u8,
    pps_beta_offset_div2: i8,
    pps_tc_offset_div2: i8,
    num_extra_slice_header_bits: u8,
    st_rps_bits: u32,
    reserved: [u32; 8],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct VaSliceParameterHevc {
    slice_data_size: u32,
    slice_data_offset: u32,
    slice_data_flag: u32,
    slice_data_byte_offset: u32,
    slice_segment_address: u32,
    ref_pic_list: [[u8; 15]; 2],
    long_slice_flags: u32,
    collocated_ref_idx: u8,
    num_ref_idx_l0_active_minus1: u8,
    num_ref_idx_l1_active_minus1: u8,
    slice_qp_delta: i8,
    slice_cb_qp_offset: i8,
    slice_cr_qp_offset: i8,
    slice_beta_offset_div2: i8,
    slice_tc_offset_div2: i8,
    luma_log2_weight_denom: u8,
    delta_chroma_log2_weight_denom: i8,
    delta_luma_weight_l0: [i8; 15],
    luma_offset_l0: [i8; 15],
    delta_chroma_weight_l0: [[i8; 2]; 15],
    chroma_offset_l0: [[i8; 2]; 15],
    delta_luma_weight_l1: [i8; 15],
    luma_offset_l1: [i8; 15],
    delta_chroma_weight_l1: [[i8; 2]; 15],
    chroma_offset_l1: [[i8; 2]; 15],
    five_minus_max_num_merge_cand: u8,
    num_entry_point_offsets: u16,
    entry_offset_to_subset_array: u16,
    slice_data_num_emu_prevn_bytes: u16,
    reserved: [u32; 2],
}

impl Default for VaSliceParameterHevc {
    fn default() -> Self {
        Self {
            slice_data_size: 0,
            slice_data_offset: 0,
            slice_data_flag: 0,
            slice_data_byte_offset: 0,
            slice_segment_address: 0,
            ref_pic_list: [[0xff; 15]; 2],
            long_slice_flags: 0,
            collocated_ref_idx: 0xff,
            num_ref_idx_l0_active_minus1: 0,
            num_ref_idx_l1_active_minus1: 0,
            slice_qp_delta: 0,
            slice_cb_qp_offset: 0,
            slice_cr_qp_offset: 0,
            slice_beta_offset_div2: 0,
            slice_tc_offset_div2: 0,
            luma_log2_weight_denom: 0,
            delta_chroma_log2_weight_denom: 0,
            delta_luma_weight_l0: [0; 15],
            luma_offset_l0: [0; 15],
            delta_chroma_weight_l0: [[0; 2]; 15],
            chroma_offset_l0: [[0; 2]; 15],
            delta_luma_weight_l1: [0; 15],
            luma_offset_l1: [0; 15],
            delta_chroma_weight_l1: [[0; 2]; 15],
            chroma_offset_l1: [[0; 2]; 15],
            five_minus_max_num_merge_cand: 0,
            num_entry_point_offsets: 0,
            entry_offset_to_subset_array: 0,
            slice_data_num_emu_prevn_bytes: 0,
            reserved: [0; 2],
        }
    }
}

fn skip_hevc_ptl(reader: &mut BitReader, max_sub_layers_minus1: u32) -> Result<(), Error> {
    reader.u(2)?;
    reader.u(1)?;
    reader.u(5)?;
    reader.u(32)?;
    reader.u(4)?;
    reader.u(32)?;
    reader.u(12)?;
    reader.u(8)?;
    let mut profile_present = [false; 8];
    let mut level_present = [false; 8];
    for index in 0..max_sub_layers_minus1 as usize {
        profile_present[index] = reader.bit()? == 1;
        level_present[index] = reader.bit()? == 1;
    }
    if max_sub_layers_minus1 > 0 {
        for _ in max_sub_layers_minus1..8 {
            reader.u(2)?;
        }
    }
    for index in 0..max_sub_layers_minus1 as usize {
        if profile_present[index] {
            reader.u(2)?;
            reader.u(1)?;
            reader.u(5)?;
            reader.u(32)?;
            reader.u(4)?;
            reader.u(32)?;
            reader.u(12)?;
        }
        if level_present[index] {
            reader.u(8)?;
        }
    }
    Ok(())
}

fn skip_hevc_scaling_list_data(reader: &mut BitReader) -> Result<(), Error> {
    for size_id in 0..4u32 {
        let matrix_count = if size_id == 3 { 2 } else { 6 };
        for _ in 0..matrix_count {
            let pred_mode_flag = reader.bit()? == 1;
            if !pred_mode_flag {
                let _pred_matrix_id_delta = reader.ue()?;
            } else {
                let coef_num = (1usize << (4 + (size_id << 1))).min(64);
                if size_id > 1 {
                    let _dc_coef_minus8 = reader.se()?;
                }
                for _ in 0..coef_num {
                    let _delta_coef = reader.se()?;
                }
            }
        }
    }
    Ok(())
}

#[derive(Clone, Debug, Default)]
struct HevcRps {
    delta_pocs: Vec<i32>,
    used: Vec<bool>,
}

fn parse_hevc_st_rps(
    reader: &mut BitReader,
    index: usize,
    num_sets: usize,
    sets: &[HevcRps],
    slice_inline: bool,
) -> Result<HevcRps, Error> {
    let inter_prediction = index != 0 && reader.bit()? == 1;
    if inter_prediction {
        let delta_idx_minus1 = if slice_inline && index == num_sets {
            reader.ue()?
        } else {
            0
        };
        let ref_index = index
            .checked_sub(1 + delta_idx_minus1 as usize)
            .ok_or(Error::Decode(1))?;
        let reference = sets.get(ref_index).ok_or(Error::Decode(1))?;
        let delta_rps_sign = reader.bit()?;
        let abs_delta_rps_minus1 = reader.ue()?;
        let delta_rps = (if delta_rps_sign == 1 { -1i32 } else { 1i32 })
            .checked_mul(i32::try_from(abs_delta_rps_minus1 + 1).map_err(|_| Error::Decode(1))?)
            .ok_or(Error::Decode(1))?;
        let count = reference.delta_pocs.len() + 1;
        let mut used_flags = Vec::with_capacity(count);
        for _ in 0..count {
            let used_by_curr = reader.bit()? == 1;
            let used = if used_by_curr {
                true
            } else {
                reader.bit()? == 1
            };
            used_flags.push(used);
        }
        let mut reference_deltas = reference.delta_pocs.clone();
        reference_deltas.push(0);
        let mut deltas = Vec::new();
        for (reference_delta, used) in reference_deltas.into_iter().zip(used_flags) {
            if !used {
                continue;
            }
            let value = reference_delta
                .checked_add(delta_rps)
                .ok_or(Error::Decode(1))?;
            if value != 0 {
                deltas.push(value);
            }
        }
        deltas.sort_unstable();
        deltas.dedup();
        return Ok(HevcRps {
            used: vec![true; deltas.len()],
            delta_pocs: deltas,
        });
    }
    let num_negative = reader.ue()?;
    let num_positive = reader.ue()?;
    if num_negative > 16 || num_positive > 16 {
        return Err(Error::Decode(1));
    }
    let mut delta_pocs = Vec::with_capacity((num_negative + num_positive) as usize);
    let mut used = Vec::with_capacity((num_negative + num_positive) as usize);
    let mut previous = 0i32;
    for _ in 0..num_negative {
        let delta_minus1 = reader.ue()? as i32 + 1;
        previous = previous.checked_sub(delta_minus1).ok_or(Error::Decode(1))?;
        delta_pocs.push(previous);
        used.push(reader.bit()? == 1);
    }
    previous = 0;
    for _ in 0..num_positive {
        let delta_minus1 = reader.ue()? as i32 + 1;
        previous = previous.checked_add(delta_minus1).ok_or(Error::Decode(1))?;
        delta_pocs.push(previous);
        used.push(reader.bit()? == 1);
    }
    Ok(HevcRps { delta_pocs, used })
}

#[derive(Clone, Debug)]
struct HevcSps {
    chroma_format_idc: u32,
    separate_colour_plane_flag: bool,
    coded_width: u32,
    coded_height: u32,
    width: u32,
    height: u32,
    crop_left: u32,
    crop_top: u32,
    bit_depth_luma_minus8: u32,
    bit_depth_chroma_minus8: u32,
    log2_max_pic_order_cnt_lsb_minus4: u32,
    max_dec_pic_buffering_minus1: u32,
    log2_min_cb_size_minus3: u32,
    log2_diff_max_min_cb_size: u32,
    log2_min_tb_size_minus2: u32,
    log2_diff_max_min_tb_size: u32,
    max_transform_hierarchy_depth_inter: u32,
    max_transform_hierarchy_depth_intra: u32,
    scaling_list_enabled_flag: bool,
    amp_enabled_flag: bool,
    strong_intra_smoothing_enabled_flag: bool,
    sample_adaptive_offset_enabled_flag: bool,
    pcm_enabled_flag: bool,
    pcm_sample_bit_depth_luma_minus1: u8,
    pcm_sample_bit_depth_chroma_minus1: u8,
    log2_min_pcm_cb_size_minus3: u8,
    log2_diff_max_min_pcm_cb_size: u8,
    pcm_loop_filter_disabled_flag: bool,
    num_short_term_ref_pic_sets: u32,
    rps: Vec<HevcRps>,
    long_term_ref_pics_present_flag: bool,
    num_long_term_ref_pics_sps: u32,
    long_term_poc_lsb: Vec<u32>,
    sps_temporal_mvp_enabled_flag: bool,
    raw: Vec<u8>,
}

impl HevcSps {
    fn parse(nal: &[u8]) -> Result<Self, Error> {
        if nal.len() < 4 || (nal[0] >> 1) & 0x3f != 33 {
            return Err(Error::Decode(1));
        }
        let mut reader = BitReader::new(rbsp(&nal[2..]));
        let _vps_id = reader.u(4)?;
        let max_sub_layers_minus1 = reader.u(3)?;
        let _temporal_id_nesting = reader.u(1)?;
        skip_hevc_ptl(&mut reader, max_sub_layers_minus1)?;
        let _sps_id = reader.ue()?;
        let chroma_format_idc = reader.ue()?;
        let mut separate_colour_plane_flag = false;
        if chroma_format_idc == 3 {
            separate_colour_plane_flag = reader.bit()? == 1;
        }
        if chroma_format_idc > 3 {
            return Err(Error::Decode(1));
        }
        let width = reader.ue()?;
        let height = reader.ue()?;
        let conformance_window_flag = reader.bit()? == 1;
        let mut crop = [0u32; 4];
        if conformance_window_flag {
            for value in &mut crop {
                *value = reader.ue()?;
            }
        }
        let bit_depth_luma_minus8 = reader.ue()?;
        let bit_depth_chroma_minus8 = reader.ue()?;
        let log2_max_pic_order_cnt_lsb_minus4 = reader.ue()?;
        let sub_layer_ordering_info_present_flag = reader.bit()? == 1;
        let start = if sub_layer_ordering_info_present_flag {
            0
        } else {
            max_sub_layers_minus1
        };
        let mut max_dec_pic_buffering_minus1 = 0;
        for _ in start..=max_sub_layers_minus1 {
            max_dec_pic_buffering_minus1 = reader.ue()?;
            let _max_num_reorder_pics = reader.ue()?;
            let _max_latency_increase_plus1 = reader.ue()?;
        }
        let log2_min_cb_size_minus3 = reader.ue()?;
        let log2_diff_max_min_cb_size = reader.ue()?;
        let log2_min_tb_size_minus2 = reader.ue()?;
        let log2_diff_max_min_tb_size = reader.ue()?;
        let max_transform_hierarchy_depth_inter = reader.ue()?;
        let max_transform_hierarchy_depth_intra = reader.ue()?;
        let scaling_list_enabled_flag = reader.bit()? == 1;
        if scaling_list_enabled_flag {
            let scaling_list_data_present = reader.bit()? == 1;
            if scaling_list_data_present {
                skip_hevc_scaling_list_data(&mut reader)?;
            }
        }
        let amp_enabled_flag = reader.bit()? == 1;
        let sample_adaptive_offset_enabled_flag = reader.bit()? == 1;
        let pcm_enabled_flag = reader.bit()? == 1;
        let mut pcm_sample_bit_depth_luma_minus1 = 0;
        let mut pcm_sample_bit_depth_chroma_minus1 = 0;
        let mut log2_min_pcm_cb_size_minus3 = 0;
        let mut log2_diff_max_min_pcm_cb_size = 0;
        let mut pcm_loop_filter_disabled_flag = false;
        if pcm_enabled_flag {
            pcm_sample_bit_depth_luma_minus1 = reader.u(4)? as u8;
            pcm_sample_bit_depth_chroma_minus1 = reader.u(4)? as u8;
            log2_min_pcm_cb_size_minus3 = reader.ue()? as u8;
            log2_diff_max_min_pcm_cb_size = reader.ue()? as u8;
            pcm_loop_filter_disabled_flag = reader.bit()? == 1;
        }
        let num_short_term_ref_pic_sets = reader.ue()?;
        if num_short_term_ref_pic_sets > 64 {
            return Err(Error::Decode(1));
        }
        let mut rps = Vec::with_capacity(num_short_term_ref_pic_sets as usize);
        for index in 0..num_short_term_ref_pic_sets as usize {
            let set = parse_hevc_st_rps(
                &mut reader,
                index,
                num_short_term_ref_pic_sets as usize,
                &rps,
                false,
            )?;
            rps.push(set);
        }
        let long_term_ref_pics_present_flag = reader.bit()? == 1;
        let mut num_long_term_ref_pics_sps = 0;
        let mut long_term_poc_lsb = Vec::new();
        if long_term_ref_pics_present_flag {
            num_long_term_ref_pics_sps = reader.ue()?;
            if num_long_term_ref_pics_sps > 32 {
                return Err(Error::Decode(1));
            }
            for _ in 0..num_long_term_ref_pics_sps {
                long_term_poc_lsb.push(reader.u(log2_max_pic_order_cnt_lsb_minus4 + 4)?);
                let _used_by_curr_pic_lt_sps_flag = reader.bit()?;
            }
        }
        let sps_temporal_mvp_enabled_flag = reader.bit()? == 1;
        let strong_intra_smoothing_enabled_flag = reader.bit()? == 1;
        let _vui_parameters_present_flag = reader.bit()?;
        if chroma_format_idc != 0 && chroma_format_idc != 3 {
            // 4:2:0 or 4:2:2
        }
        if bit_depth_luma_minus8 != 0 || bit_depth_chroma_minus8 != 0 {
            return Err(Error::UnsupportedCodec(VideoCodec::Hevc));
        }
        let sub_width_c = if chroma_format_idc == 1 || chroma_format_idc == 2 {
            2
        } else {
            1
        };
        let sub_height_c = if chroma_format_idc == 1 { 2 } else { 1 };
        let crop_left = crop[0] * sub_width_c;
        let crop_right = crop[1] * sub_width_c;
        let crop_top = crop[2] * sub_height_c;
        let crop_bottom = crop[3] * sub_height_c;
        let width = width
            .checked_sub(crop_left + crop_right)
            .ok_or(Error::Decode(1))?;
        let height = height
            .checked_sub(crop_top + crop_bottom)
            .ok_or(Error::Decode(1))?;
        Ok(Self {
            chroma_format_idc,
            separate_colour_plane_flag,
            coded_width: width + crop_left + crop_right,
            coded_height: height + crop_top + crop_bottom,
            width,
            height,
            crop_left,
            crop_top,
            bit_depth_luma_minus8,
            bit_depth_chroma_minus8,
            log2_max_pic_order_cnt_lsb_minus4,
            max_dec_pic_buffering_minus1,
            log2_min_cb_size_minus3,
            log2_diff_max_min_cb_size,
            log2_min_tb_size_minus2,
            log2_diff_max_min_tb_size,
            max_transform_hierarchy_depth_inter,
            max_transform_hierarchy_depth_intra,
            scaling_list_enabled_flag,
            amp_enabled_flag,
            strong_intra_smoothing_enabled_flag,
            sample_adaptive_offset_enabled_flag,
            pcm_enabled_flag,
            pcm_sample_bit_depth_luma_minus1,
            pcm_sample_bit_depth_chroma_minus1,
            log2_min_pcm_cb_size_minus3,
            log2_diff_max_min_pcm_cb_size,
            pcm_loop_filter_disabled_flag,
            num_short_term_ref_pic_sets,
            rps,
            long_term_ref_pics_present_flag,
            num_long_term_ref_pics_sps,
            long_term_poc_lsb,
            sps_temporal_mvp_enabled_flag,
            raw: nal.to_vec(),
        })
    }
}

#[derive(Clone, Debug)]
struct HevcPps {
    sps_id: u32,
    dependent_slice_segments_enabled_flag: bool,
    output_flag_present_flag: bool,
    num_extra_slice_header_bits: u32,
    sign_data_hiding_enabled_flag: bool,
    cabac_init_present_flag: bool,
    num_ref_idx_l0_default_active_minus1: u8,
    num_ref_idx_l1_default_active_minus1: u8,
    init_qp_minus26: i8,
    constrained_intra_pred_flag: bool,
    transform_skip_enabled_flag: bool,
    cu_qp_delta_enabled_flag: bool,
    diff_cu_qp_delta_depth: u8,
    pps_cb_qp_offset: i8,
    pps_cr_qp_offset: i8,
    pps_slice_chroma_qp_offsets_present_flag: bool,
    weighted_pred_flag: bool,
    weighted_bipred_flag: bool,
    transquant_bypass_enabled_flag: bool,
    tiles_enabled_flag: bool,
    entropy_coding_sync_enabled_flag: bool,
    num_tile_columns_minus1: u32,
    num_tile_rows_minus1: u32,
    column_width_minus1: [u16; 19],
    row_height_minus1: [u16; 21],
    loop_filter_across_tiles_enabled_flag: bool,
    pps_loop_filter_across_slices_enabled_flag: bool,
    deblocking_filter_override_enabled_flag: bool,
    pps_deblocking_filter_disabled_flag: bool,
    pps_beta_offset_div2: i8,
    pps_tc_offset_div2: i8,
    lists_modification_present_flag: bool,
    log2_parallel_merge_level_minus2: u32,
    slice_segment_header_extension_present_flag: bool,
    raw: Vec<u8>,
}

impl HevcPps {
    fn parse(nal: &[u8]) -> Result<Self, Error> {
        if nal.len() < 3 || (nal[0] >> 1) & 0x3f != 34 {
            return Err(Error::Decode(1));
        }
        let mut reader = BitReader::new(rbsp(&nal[2..]));
        let _pps_id = reader.ue()?;
        let sps_id = reader.ue()?;
        let dependent_slice_segments_enabled_flag = reader.bit()? == 1;
        let output_flag_present_flag = reader.bit()? == 1;
        let num_extra_slice_header_bits = reader.u(3)?;
        let sign_data_hiding_enabled_flag = reader.bit()? == 1;
        let cabac_init_present_flag = reader.bit()? == 1;
        let num_ref_idx_l0_default_active_minus1 = reader.ue()? as u8;
        let num_ref_idx_l1_default_active_minus1 = reader.ue()? as u8;
        let init_qp_minus26 = reader.se()? as i8;
        let constrained_intra_pred_flag = reader.bit()? == 1;
        let transform_skip_enabled_flag = reader.bit()? == 1;
        let cu_qp_delta_enabled_flag = reader.bit()? == 1;
        let diff_cu_qp_delta_depth = if cu_qp_delta_enabled_flag {
            reader.ue()? as u8
        } else {
            0
        };
        let pps_cb_qp_offset = reader.se()? as i8;
        let pps_cr_qp_offset = reader.se()? as i8;
        let pps_slice_chroma_qp_offsets_present_flag = reader.bit()? == 1;
        let weighted_pred_flag = reader.bit()? == 1;
        let weighted_bipred_flag = reader.bit()? == 1;
        let transquant_bypass_enabled_flag = reader.bit()? == 1;
        let tiles_enabled_flag = reader.bit()? == 1;
        let entropy_coding_sync_enabled_flag = reader.bit()? == 1;
        let mut num_tile_columns_minus1 = 0;
        let mut num_tile_rows_minus1 = 0;
        let mut column_width_minus1 = [0u16; 19];
        let mut row_height_minus1 = [0u16; 21];
        let mut loop_filter_across_tiles_enabled_flag = true;
        if tiles_enabled_flag {
            num_tile_columns_minus1 = reader.ue()?;
            num_tile_rows_minus1 = reader.ue()?;
            let uniform_spacing_flag = reader.bit()? == 1;
            if num_tile_columns_minus1 > 18 || num_tile_rows_minus1 > 20 {
                return Err(Error::Decode(1));
            }
            if !uniform_spacing_flag {
                for value in column_width_minus1
                    .iter_mut()
                    .take(num_tile_columns_minus1 as usize)
                {
                    *value = reader.ue()? as u16;
                }
                for value in row_height_minus1
                    .iter_mut()
                    .take(num_tile_rows_minus1 as usize)
                {
                    *value = reader.ue()? as u16;
                }
            }
            loop_filter_across_tiles_enabled_flag = reader.bit()? == 1;
        }
        let pps_loop_filter_across_slices_enabled_flag = reader.bit()? == 1;
        let deblocking_filter_control_present_flag = reader.bit()? == 1;
        let mut deblocking_filter_override_enabled_flag = false;
        let mut pps_deblocking_filter_disabled_flag = false;
        let mut pps_beta_offset_div2 = 0;
        let mut pps_tc_offset_div2 = 0;
        if deblocking_filter_control_present_flag {
            deblocking_filter_override_enabled_flag = reader.bit()? == 1;
            pps_deblocking_filter_disabled_flag = reader.bit()? == 1;
            if !pps_deblocking_filter_disabled_flag {
                pps_beta_offset_div2 = reader.se()? as i8;
                pps_tc_offset_div2 = reader.se()? as i8;
            }
        }
        let pps_scaling_list_data_present_flag = reader.bit()? == 1;
        if pps_scaling_list_data_present_flag {
            skip_hevc_scaling_list_data(&mut reader)?;
        }
        let lists_modification_present_flag = reader.bit()? == 1;
        let log2_parallel_merge_level_minus2 = reader.ue()?;
        let slice_segment_header_extension_present_flag = reader.bit()? == 1;
        Ok(Self {
            sps_id,
            dependent_slice_segments_enabled_flag,
            output_flag_present_flag,
            num_extra_slice_header_bits,
            sign_data_hiding_enabled_flag,
            cabac_init_present_flag,
            num_ref_idx_l0_default_active_minus1,
            num_ref_idx_l1_default_active_minus1,
            init_qp_minus26,
            constrained_intra_pred_flag,
            transform_skip_enabled_flag,
            cu_qp_delta_enabled_flag,
            diff_cu_qp_delta_depth,
            pps_cb_qp_offset,
            pps_cr_qp_offset,
            pps_slice_chroma_qp_offsets_present_flag,
            weighted_pred_flag,
            weighted_bipred_flag,
            transquant_bypass_enabled_flag,
            tiles_enabled_flag,
            entropy_coding_sync_enabled_flag,
            num_tile_columns_minus1,
            num_tile_rows_minus1,
            column_width_minus1,
            row_height_minus1,
            loop_filter_across_tiles_enabled_flag,
            pps_loop_filter_across_slices_enabled_flag,
            deblocking_filter_override_enabled_flag,
            pps_deblocking_filter_disabled_flag,
            pps_beta_offset_div2,
            pps_tc_offset_div2,
            lists_modification_present_flag,
            log2_parallel_merge_level_minus2,
            slice_segment_header_extension_present_flag,
            raw: nal.to_vec(),
        })
    }
}

#[derive(Clone, Copy, Default)]
struct HevcPredWeight {
    luma_log2: u8,
    delta_chroma_log2: i8,
    delta_luma_l0: [i8; 15],
    luma_offset_l0: [i8; 15],
    delta_chroma_l0: [[i8; 2]; 15],
    chroma_offset_l0: [[i8; 2]; 15],
    delta_luma_l1: [i8; 15],
    luma_offset_l1: [i8; 15],
    delta_chroma_l1: [[i8; 2]; 15],
    chroma_offset_l1: [[i8; 2]; 15],
}

#[derive(Clone, Copy, Debug, Default)]
struct HevcLongTerm {
    poc_lsb: u32,
    used: bool,
}

struct HevcSliceHeader {
    first_slice: bool,
    dependent: bool,
    segment_address: u32,
    nal_type: u8,
    slice_type: u8,
    idr: bool,
    irap: bool,
    poc_lsb: u32,
    rps: HevcRps,
    rps_in_sps: bool,
    st_rps_bits: u32,
    sao_luma: bool,
    sao_chroma: bool,
    temporal_mvp: bool,
    num_ref_idx_l0_active_minus1: u8,
    num_ref_idx_l1_active_minus1: u8,
    mvd_l1_zero: bool,
    cabac_init: bool,
    collocated_from_l0: bool,
    collocated_ref_idx: u8,
    deblocking_disabled: bool,
    beta_offset_div2: i8,
    tc_offset_div2: i8,
    loop_filter_across_slices: bool,
    slice_qp_delta: i8,
    slice_cb_qp_offset: i8,
    slice_cr_qp_offset: i8,
    weights: HevcPredWeight,
    five_minus_max_num_merge_cand: u8,
    num_entry_point_offsets: u32,
    data_byte_offset: u32,
    emu_bytes: u16,
    long_term: Vec<HevcLongTerm>,
}

fn parse_hevc_slice_header(
    nal: &[u8],
    sps: &HevcSps,
    pps: &HevcPps,
) -> Result<HevcSliceHeader, Error> {
    if nal.len() < 3 {
        return Err(Error::Decode(1));
    }
    let nal_type = (nal[0] >> 1) & 0x3f;
    if nal_type > 31 {
        return Err(Error::Decode(1));
    }
    let this = HevcSliceHeader {
        first_slice: false,
        dependent: false,
        segment_address: 0,
        nal_type,
        slice_type: 0,
        idr: matches!(nal_type, 19 | 20),
        irap: (16..=23).contains(&nal_type),
        poc_lsb: 0,
        rps: HevcRps::default(),
        rps_in_sps: false,
        st_rps_bits: 0,
        sao_luma: false,
        sao_chroma: false,
        temporal_mvp: false,
        num_ref_idx_l0_active_minus1: pps.num_ref_idx_l0_default_active_minus1,
        num_ref_idx_l1_active_minus1: pps.num_ref_idx_l1_default_active_minus1,
        mvd_l1_zero: false,
        cabac_init: false,
        collocated_from_l0: true,
        collocated_ref_idx: 0xff,
        deblocking_disabled: pps.pps_deblocking_filter_disabled_flag,
        beta_offset_div2: pps.pps_beta_offset_div2,
        tc_offset_div2: pps.pps_tc_offset_div2,
        loop_filter_across_slices: false,
        slice_qp_delta: 0,
        slice_cb_qp_offset: 0,
        slice_cr_qp_offset: 0,
        weights: HevcPredWeight::default(),
        five_minus_max_num_merge_cand: 0,
        num_entry_point_offsets: 0,
        data_byte_offset: 0,
        emu_bytes: 0,
        long_term: Vec::new(),
    };
    let mut header = this;
    let mut reader = BitReader::new(rbsp(&nal[2..]));
    header.first_slice = reader.bit()? == 1;
    if header.irap {
        let _no_output_of_prior_pics_flag = reader.bit()?;
    }
    let pps_id = reader.ue()?;
    if pps_id != 0 {
        return Err(Error::Decode(1));
    }
    if !header.first_slice {
        if pps.dependent_slice_segments_enabled_flag {
            header.dependent = reader.bit()? == 1;
        }
        let pic_size_in_ctbs = (sps.width + sps.crop_left)
            .div_ceil(1u32 << (sps.log2_min_cb_size_minus3 + 3))
            * (sps.height + sps.crop_top).div_ceil(1u32 << (sps.log2_min_cb_size_minus3 + 3));
        let bits = u32::BITS - (pic_size_in_ctbs - 1).leading_zeros();
        header.segment_address = if bits == 0 { 0 } else { reader.u(bits)? };
    }
    if !header.dependent {
        for _ in 0..pps.num_extra_slice_header_bits {
            let _slice_reserved_flag = reader.bit()?;
        }
        header.slice_type = reader.ue()? as u8;
        if header.slice_type > 2 {
            return Err(Error::Decode(1));
        }
        if pps.output_flag_present_flag {
            let _pic_output_flag = reader.bit()?;
        }
        if sps.separate_colour_plane_flag {
            let _colour_plane_id = reader.u(2)?;
        }
        if !matches!(nal_type, 19 | 20) {
            let poc_bits = sps.log2_max_pic_order_cnt_lsb_minus4 + 4;
            header.poc_lsb = reader.u(poc_bits)?;
            header.rps_in_sps = reader.bit()? == 1;
            let rps_start = reader.bit;
            if !header.rps_in_sps {
                header.rps = parse_hevc_st_rps(
                    &mut reader,
                    sps.num_short_term_ref_pic_sets as usize,
                    sps.num_short_term_ref_pic_sets as usize,
                    &sps.rps,
                    true,
                )?;
                header.st_rps_bits = (reader.bit - rps_start) as u32;
            } else {
                let index = if sps.num_short_term_ref_pic_sets > 1 {
                    let bits = u32::BITS
                        - sps
                            .num_short_term_ref_pic_sets
                            .saturating_sub(1)
                            .leading_zeros();
                    reader.u(bits)? as usize
                } else {
                    0
                };
                header.rps = sps.rps.get(index).cloned().unwrap_or_default();
            }
            if sps.long_term_ref_pics_present_flag {
                let num_long_term_sps = reader.ue()?;
                let num_long_term_pics = reader.ue()?;
                for index in 0..(num_long_term_sps + num_long_term_pics) {
                    let poc_lsb = if index < num_long_term_sps {
                        if sps.num_long_term_ref_pics_sps > 0 {
                            let bits = u32::BITS
                                - sps
                                    .num_long_term_ref_pics_sps
                                    .saturating_sub(1)
                                    .leading_zeros();
                            let idx = reader.u(bits)? as usize;
                            sps.long_term_poc_lsb.get(idx).copied().unwrap_or(0)
                        } else {
                            0
                        }
                    } else {
                        reader.u(sps.log2_max_pic_order_cnt_lsb_minus4 + 4)?
                    };
                    let used = reader.bit()? == 1;
                    let delta_poc_msb_present = reader.bit()? == 1;
                    if delta_poc_msb_present {
                        let _delta_poc_msb_cycle_lt = reader.ue()?;
                    }
                    header.long_term.push(HevcLongTerm { poc_lsb, used });
                }
            }
            if sps.sps_temporal_mvp_enabled_flag {
                header.temporal_mvp = reader.bit()? == 1;
            }
        }
        if sps.sample_adaptive_offset_enabled_flag {
            header.sao_luma = reader.bit()? == 1;
            if sps.chroma_format_idc != 0 {
                header.sao_chroma = reader.bit()? == 1;
            }
        }
        if header.slice_type != 2 {
            let override_flag = reader.bit()? == 1;
            if override_flag {
                header.num_ref_idx_l0_active_minus1 = reader.ue()? as u8;
                if header.slice_type == 0 {
                    header.num_ref_idx_l1_active_minus1 = reader.ue()? as u8;
                }
            }
            if pps.lists_modification_present_flag {
                if reader.bit()? == 1 {
                    let l0_count = usize::from(header.num_ref_idx_l0_active_minus1) + 1;
                    let bits = u32::BITS - (l0_count as u32).saturating_sub(1).leading_zeros();
                    for _ in 0..l0_count {
                        reader.u(bits)?;
                    }
                }
                if header.slice_type == 0 && reader.bit()? == 1 {
                    let l1_count = usize::from(header.num_ref_idx_l1_active_minus1) + 1;
                    let bits = u32::BITS - (l1_count as u32).saturating_sub(1).leading_zeros();
                    for _ in 0..l1_count {
                        reader.u(bits)?;
                    }
                }
            }
            if pps.cabac_init_present_flag {
                header.cabac_init = reader.bit()? == 1;
            }
            if header.temporal_mvp {
                if header.slice_type == 0 {
                    header.collocated_from_l0 = reader.bit()? == 1;
                }
                let active = if header.collocated_from_l0 {
                    header.num_ref_idx_l0_active_minus1
                } else {
                    header.num_ref_idx_l1_active_minus1
                };
                if active > 0 {
                    header.collocated_ref_idx = reader.ue()? as u8;
                }
            }
            if header.slice_type == 0 {
                header.mvd_l1_zero = reader.bit()? == 1;
            }
            if (pps.weighted_pred_flag && header.slice_type == 1)
                || (pps.weighted_bipred_flag && header.slice_type == 0)
            {
                header.weights.luma_log2 = reader.ue()? as u8;
                if sps.chroma_format_idc != 0 {
                    header.weights.delta_chroma_log2 = reader.se()? as i8;
                }
                let l0 = usize::from(header.num_ref_idx_l0_active_minus1) + 1;
                let l1 = if header.slice_type == 0 {
                    usize::from(header.num_ref_idx_l1_active_minus1) + 1
                } else {
                    0
                };
                for index in 0..l0.min(15) {
                    if reader.bit()? == 1 {
                        header.weights.delta_luma_l0[index] = reader.se()? as i8;
                        header.weights.luma_offset_l0[index] = reader.se()? as i8;
                    }
                    if sps.chroma_format_idc != 0 && reader.bit()? == 1 {
                        for component in 0..2 {
                            header.weights.delta_chroma_l0[index][component] = reader.se()? as i8;
                            header.weights.chroma_offset_l0[index][component] = reader.se()? as i8;
                        }
                    }
                }
                for index in 0..l1.min(15) {
                    if reader.bit()? == 1 {
                        header.weights.delta_luma_l1[index] = reader.se()? as i8;
                        header.weights.luma_offset_l1[index] = reader.se()? as i8;
                    }
                    if sps.chroma_format_idc != 0 && reader.bit()? == 1 {
                        for component in 0..2 {
                            header.weights.delta_chroma_l1[index][component] = reader.se()? as i8;
                            header.weights.chroma_offset_l1[index][component] = reader.se()? as i8;
                        }
                    }
                }
            }
            header.five_minus_max_num_merge_cand = reader.ue()? as u8;
        }
        header.slice_qp_delta = reader.se()? as i8;
        if pps.pps_slice_chroma_qp_offsets_present_flag {
            header.slice_cb_qp_offset = reader.se()? as i8;
            header.slice_cr_qp_offset = reader.se()? as i8;
        }
        if pps.deblocking_filter_override_enabled_flag {
            if reader.bit()? == 1 {
                header.deblocking_disabled = reader.bit()? == 1;
                if !header.deblocking_disabled {
                    header.beta_offset_div2 = reader.se()? as i8;
                    header.tc_offset_div2 = reader.se()? as i8;
                }
            }
        } else {
            header.deblocking_disabled = pps.pps_deblocking_filter_disabled_flag;
            if !header.deblocking_disabled {
                header.beta_offset_div2 = pps.pps_beta_offset_div2;
                header.tc_offset_div2 = pps.pps_tc_offset_div2;
            }
        }
        if pps.pps_loop_filter_across_slices_enabled_flag
            && (header.sao_luma || header.sao_chroma || !header.deblocking_disabled)
        {
            header.loop_filter_across_slices = reader.bit()? == 1;
        }
    }
    let entry_points_flag = pps.tiles_enabled_flag || pps.entropy_coding_sync_enabled_flag;
    if entry_points_flag {
        header.num_entry_point_offsets = reader.ue()?;
        if header.num_entry_point_offsets > 0 {
            let offset_len_minus1 = reader.ue()?;
            for _ in 0..header.num_entry_point_offsets {
                let _entry_point_offset_minus1 = reader.u(offset_len_minus1 + 1)?;
            }
        }
    }
    if pps.slice_segment_header_extension_present_flag {
        let extension_length = reader.ue()?;
        for _ in 0..extension_length {
            reader.u(8)?;
        }
    }
    let header_bits = reader.bit;
    let header_bytes = header_bits.div_ceil(8);
    let total_byte_offset = 2 + header_bytes as u32;
    let raw_header_end = (total_byte_offset as usize).min(nal.len());
    let mut emu_bytes = 0u16;
    let mut zeros = 0;
    for &byte in &nal[2..raw_header_end] {
        if zeros >= 2 && byte == 3 {
            emu_bytes += 1;
            zeros = 0;
            continue;
        }
        zeros = if byte == 0 { zeros + 1 } else { 0 };
    }
    header.data_byte_offset = total_byte_offset;
    header.emu_bytes = emu_bytes;
    Ok(header)
}

#[derive(Clone, Copy)]
struct HevcReference {
    pic: VaPictureHevc,
    poc: i32,
}

struct ActiveHevc {
    config_id: ConfigId,
    context_id: ContextId,
    surfaces: Vec<SurfaceId>,
    next_surface: usize,
    width: u32,
    height: u32,
    sps: HevcSps,
    pps: HevcPps,
    references: Vec<HevcReference>,
    frame_counter: u32,
    prev_poc_lsb: u32,
    prev_poc_msb: i32,
}

struct ActiveH264 {
    config_id: ConfigId,
    context_id: ContextId,
    surfaces: Vec<SurfaceId>,
    next_surface: usize,
    width: u32,
    height: u32,
    sps: Sps,
    pps: Pps,
    references: Vec<VaPictureH264>,
    frame_counter: u32,
}

pub struct VaapiDecoder {
    api: VaApi,
    _fd: File,
    display: Display,
    h264: Option<ActiveH264>,
    hevc: Option<ActiveHevc>,
    pending_sps: Option<Sps>,
    pending_pps: Option<Pps>,
    pending_hevc_sps: Option<HevcSps>,
    pending_hevc_pps: Option<HevcPps>,
    hevc_supported: bool,
}

unsafe impl Send for VaapiDecoder {}

impl VaapiDecoder {
    pub fn open() -> Result<Self, Error> {
        let api = VaApi::load()?;
        let mut nodes: Vec<_> = std::fs::read_dir("/dev/dri")
            .map_err(|error| Error::LibraryUnavailable(format!("/dev/dri unavailable: {error}")))?
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                name.starts_with("renderD").then_some(entry.path())
            })
            .collect();
        nodes.sort();
        let mut last_error = "no DRM render node".to_string();
        for path in nodes {
            match Self::probe_node(&api, &path) {
                Ok((fd, display, hevc_supported)) => {
                    return Ok(Self {
                        api,
                        _fd: fd,
                        display,
                        h264: None,
                        hevc: None,
                        pending_sps: None,
                        pending_pps: None,
                        pending_hevc_sps: None,
                        pending_hevc_pps: None,
                        hevc_supported,
                    });
                }
                Err(error) => last_error = error,
            }
        }
        Err(Error::LibraryUnavailable(format!(
            "VAAPI decoder unavailable: {last_error}"
        )))
    }

    fn probe_node(api: &VaApi, path: &Path) -> Result<(File, Display, bool), String> {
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
        let status = unsafe { (api.fns.initialize)(display, &mut major, &mut minor) };
        if status != SUCCESS {
            return Err(format!(
                "{}: vaInitialize failed: {}",
                path.display(),
                api.status_text(status)
            ));
        }
        let mut config_id = 0;
        let mut probe = Error::Init(0);
        for profile in [
            PROFILE_H264_CONSTRAINED_BASELINE,
            PROFILE_H264_MAIN,
            PROFILE_H264_HIGH,
        ] {
            let status = unsafe {
                (api.fns.create_config)(
                    display,
                    profile,
                    ENTRYPOINT_VLD,
                    ptr::null_mut(),
                    0,
                    &mut config_id,
                )
            };
            if status == SUCCESS {
                unsafe {
                    (api.fns.destroy_config)(display, config_id);
                }
                let mut hevc_config = 0;
                let hevc_status = unsafe {
                    (api.fns.create_config)(
                        display,
                        PROFILE_HEVC_MAIN,
                        ENTRYPOINT_VLD,
                        ptr::null_mut(),
                        0,
                        &mut hevc_config,
                    )
                };
                let hevc_supported = hevc_status == SUCCESS;
                if hevc_supported {
                    unsafe {
                        (api.fns.destroy_config)(display, hevc_config);
                    }
                }
                return Ok((fd, display, hevc_supported));
            }
            probe = Error::Init(status);
        }
        unsafe {
            (api.fns.terminate)(display);
        }
        Err(format!(
            "{}: no H.264 VLD profile ({probe})",
            path.display()
        ))
    }

    pub fn supports(&self, codec: VideoCodec) -> bool {
        match codec {
            VideoCodec::H264 => true,
            VideoCodec::Hevc => self.hevc_supported,
        }
    }

    pub fn decode(&mut self, access_unit: &[u8], pts_us: i64) -> Result<Vec<DecodedFrame>, Error> {
        let nals = split_annexb(access_unit);
        if nals.is_empty() {
            return Ok(Vec::new());
        }
        let has_hevc_param = nals.iter().any(|nal| {
            nal.bytes.len() >= 2
                && matches!(nal.bytes[0], 0x40 | 0x42 | 0x44)
                && nal.bytes[1] & 7 != 0
        });
        let has_h264_param = nals.iter().any(|nal| {
            nal.bytes
                .first()
                .is_some_and(|first| matches!(first, 0x67 | 0x68))
        });
        let use_hevc = if has_hevc_param {
            true
        } else if has_h264_param {
            false
        } else if self.hevc.is_some() && self.h264.is_none() {
            true
        } else {
            self.pending_hevc_sps.is_some() && self.pending_sps.is_none()
        };
        if use_hevc {
            self.decode_hevc_nals(&nals, pts_us)
        } else {
            self.decode_h264_nals(&nals, pts_us)
        }
    }

    fn decode_h264_nals(
        &mut self,
        nals: &[NalView<'_>],
        pts_us: i64,
    ) -> Result<Vec<DecodedFrame>, Error> {
        let mut new_sps: Option<Sps> = None;
        let mut new_pps: Option<Pps> = None;
        let mut slices: Vec<&[u8]> = Vec::new();
        for nal in nals {
            if nal.bytes.is_empty() || nal.bytes[0] & 0x80 != 0 {
                continue;
            }
            match nal.bytes[0] & 0x1f {
                7 => new_sps = Some(Sps::parse(nal.bytes)?),
                8 => {
                    let chroma = new_sps
                        .as_ref()
                        .map(|s| s.chroma_format_idc)
                        .or_else(|| self.pending_sps.as_ref().map(|s| s.chroma_format_idc))
                        .or_else(|| self.h264.as_ref().map(|a| a.sps.chroma_format_idc))
                        .unwrap_or(1);
                    new_pps = Some(Pps::parse(nal.bytes, chroma)?);
                }
                1 | 5 => slices.push(nal.bytes),
                _ => {}
            }
        }
        if let Some(sps) = new_sps {
            self.pending_sps = Some(sps);
        }
        if let Some(pps) = new_pps {
            self.pending_pps = Some(pps);
        }
        let target_sps = self
            .pending_sps
            .clone()
            .or_else(|| self.h264.as_ref().map(|a| a.sps.clone()));
        let target_pps = self
            .pending_pps
            .clone()
            .or_else(|| self.h264.as_ref().map(|a| a.pps.clone()));
        let (Some(sps), Some(pps)) = (target_sps, target_pps) else {
            return Ok(Vec::new());
        };
        let needs_rebuild = self
            .h264
            .as_ref()
            .is_none_or(|active| active.sps.raw != sps.raw || active.pps.raw != pps.raw);
        if needs_rebuild {
            self.create_h264_active(sps.clone(), pps.clone())?;
        }
        if slices.is_empty() {
            return Ok(Vec::new());
        }
        self.decode_picture(slices, &sps, &pps, pts_us)
    }

    fn create_h264_active(&mut self, sps: Sps, pps: Pps) -> Result<(), Error> {
        self.destroy_h264_active();
        self.destroy_hevc_active();
        let api = &self.api;
        let mut config_id = 0;
        let mut config_status = unsafe {
            (api.fns.create_config)(
                self.display,
                sps.profile(),
                ENTRYPOINT_VLD,
                ptr::null_mut(),
                0,
                &mut config_id,
            )
        };
        if config_status != SUCCESS {
            for profile in [
                PROFILE_H264_CONSTRAINED_BASELINE,
                PROFILE_H264_MAIN,
                PROFILE_H264_HIGH,
            ] {
                config_status = unsafe {
                    (api.fns.create_config)(
                        self.display,
                        profile,
                        ENTRYPOINT_VLD,
                        ptr::null_mut(),
                        0,
                        &mut config_id,
                    )
                };
                if config_status == SUCCESS {
                    break;
                }
            }
        }
        if config_status != SUCCESS {
            return Err(Error::Init(config_status));
        }
        let width = sps.width;
        let height = sps.height;
        let coded_width = sps.width_in_mbs * 16;
        let coded_height =
            sps.height_in_map_units * 16 * if sps.frame_mbs_only_flag { 1 } else { 2 };
        let reference_slots = usize::try_from(sps.max_num_ref_frames)
            .unwrap_or(0)
            .clamp(1, 16);
        let surface_count = (reference_slots + 2).min(18);
        let mut surfaces = vec![0u32; surface_count];
        let mut attribs = surface_attribs();
        let status = unsafe {
            (api.fns.create_surfaces)(
                self.display,
                RT_FORMAT_YUV420,
                coded_width,
                coded_height,
                surfaces.as_mut_ptr(),
                surfaces.len() as c_uint,
                attribs.as_mut_ptr().cast(),
                attribs.len() as c_uint,
            )
        };
        if status != SUCCESS {
            unsafe {
                (api.fns.destroy_config)(self.display, config_id);
            }
            return Err(Error::Context(status));
        }
        let mut context_id = 0;
        let status = unsafe {
            (api.fns.create_context)(
                self.display,
                config_id,
                coded_width as c_int,
                coded_height as c_int,
                c_int::from(true), // VA_PROGRESSIVE
                ptr::null_mut(),
                0,
                &mut context_id,
            )
        };
        if status != SUCCESS {
            unsafe {
                (api.fns.destroy_surfaces)(
                    self.display,
                    surfaces.as_mut_ptr(),
                    surfaces.len() as c_int,
                );
                (api.fns.destroy_config)(self.display, config_id);
            }
            return Err(Error::Context(status));
        }
        self.h264 = Some(ActiveH264 {
            config_id,
            context_id,
            surfaces,
            next_surface: 0,
            width,
            height,
            sps,
            pps,
            references: Vec::new(),
            frame_counter: 0,
        });
        Ok(())
    }

    fn destroy_h264_active(&mut self) {
        if let Some(active) = self.h264.take() {
            unsafe {
                (self.api.fns.destroy_context)(self.display, active.context_id);
                let mut surfaces = active.surfaces;
                (self.api.fns.destroy_surfaces)(
                    self.display,
                    surfaces.as_mut_ptr(),
                    surfaces.len() as c_int,
                );
                (self.api.fns.destroy_config)(self.display, active.config_id);
            }
        }
    }

    fn pick_surface(active: &mut ActiveH264) -> SurfaceId {
        for offset in 0..active.surfaces.len() {
            let index = (active.next_surface + offset) % active.surfaces.len();
            let surface = active.surfaces[index];
            if !active.references.iter().any(|r| r.picture_id == surface) {
                active.next_surface = (index + 1) % active.surfaces.len();
                return surface;
            }
        }
        let surface = active.surfaces[active.next_surface];
        active.next_surface = (active.next_surface + 1) % active.surfaces.len();
        active.references.retain(|r| r.picture_id != surface);
        surface
    }

    fn decode_picture(
        &mut self,
        slices: Vec<&[u8]>,
        sps: &Sps,
        pps: &Pps,
        pts_us: i64,
    ) -> Result<Vec<DecodedFrame>, Error> {
        let active = self.h264.as_mut().ok_or(Error::Decode(1))?;
        let mut headers = Vec::with_capacity(slices.len());
        for slice in &slices {
            headers.push(parse_slice_header(slice, sps, pps)?);
        }
        let first = headers.first().ok_or(Error::Decode(1))?;
        let idr = first.idr;
        if idr {
            active.references.clear();
        }
        let surface = Self::pick_surface(active);
        let reference = active.references.clone();
        let frame_num = first.frame_num;
        let poc = if sps.pic_order_cnt_type == 0 {
            i32::try_from(first.pic_order_cnt_lsb).unwrap_or(0)
        } else {
            i32::try_from(first.frame_num).unwrap_or(0) * 2
        };
        let current_pic = VaPictureH264 {
            picture_id: surface,
            frame_idx: active.frame_counter,
            flags: 0,
            top_field_order_cnt: if first.field_pic_flag && first.bottom_field_flag {
                0
            } else {
                poc
            },
            bottom_field_order_cnt: if first.field_pic_flag && !first.bottom_field_flag {
                0
            } else {
                poc
            },
            reserved: [0; 4],
        };
        let mut picture = VaPictureParameterH264 {
            curr_pic: current_pic,
            reference_frames: [VaPictureH264::default(); 16],
            picture_width_in_mbs_minus1: u16::try_from(sps.width_in_mbs.saturating_sub(1))
                .map_err(|_| Error::Decode(1))?,
            picture_height_in_mbs_minus1: u16::try_from(
                sps.height_in_map_units.saturating_sub(1)
                    * if sps.frame_mbs_only_flag { 1 } else { 2 },
            )
            .map_err(|_| Error::Decode(1))?,
            bit_depth_luma_minus8: sps.bit_depth_luma_minus8 as u8,
            bit_depth_chroma_minus8: sps.bit_depth_chroma_minus8 as u8,
            num_ref_frames: sps.max_num_ref_frames as u8,
            seq_fields: sps.seq_fields(),
            num_slice_groups_minus1: 0,
            slice_group_map_type: 0,
            slice_group_change_rate_minus1: 0,
            pic_init_qp_minus26: pps.pic_init_qp_minus26,
            pic_init_qs_minus26: pps.pic_init_qs_minus26,
            chroma_qp_index_offset: pps.chroma_qp_index_offset,
            second_chroma_qp_index_offset: pps.second_chroma_qp_index_offset,
            pic_fields: 0,
            frame_num: frame_num as u16,
            reserved: [0; 8],
        };
        for (index, reference) in reference.iter().take(16).enumerate() {
            picture.reference_frames[index] = *reference;
        }
        let first_header = first;
        picture.pic_fields = u32::from(pps.entropy_coding_mode_flag)
            | (u32::from(pps.weighted_pred_flag) << 1)
            | (u32::from(pps.weighted_bipred_idc & 0x3) << 2)
            | (u32::from(pps.transform_8x8_mode_flag) << 4)
            | (u32::from(first_header.field_pic_flag) << 5)
            | (u32::from(pps.constrained_intra_pred_flag) << 6)
            | (u32::from(pps.bottom_field_pic_order_in_frame_present_flag) << 7)
            | (u32::from(pps.deblocking_filter_control_present_flag) << 8)
            | (u32::from(pps.redundant_pic_cnt_present_flag) << 9)
            | (u32::from(first_header.nal_ref_idc != 0) << 10);
        let api = &self.api;
        let mut buffers: Vec<BufferId> = Vec::new();
        let result = (|| -> Result<Vec<DecodedFrame>, Error> {
            let picture_id =
                api.create_buffer_data(self.display, active.context_id, BUFFER_PICTURE, &picture)?;
            buffers.push(picture_id);
            let iq = VaIqMatrixH264::default();
            let iq_id =
                api.create_buffer_data(self.display, active.context_id, BUFFER_IQ_MATRIX, &iq)?;
            buffers.push(iq_id);
            let status =
                unsafe { (api.fns.begin_picture)(self.display, active.context_id, surface) };
            if status != SUCCESS {
                return Err(Error::Decode(status));
            }
            let mut first_bufs = [picture_id, iq_id];
            let status = unsafe {
                (api.fns.render_picture)(
                    self.display,
                    active.context_id,
                    first_bufs.as_mut_ptr(),
                    first_bufs.len() as c_int,
                )
            };
            if status != SUCCESS {
                return Err(Error::Decode(status));
            }
            for (slice, header) in slices.iter().zip(headers.iter()) {
                let mut slice_param = VaSliceParameterH264 {
                    slice_data_size: u32::try_from(slice.len()).map_err(|_| Error::Decode(1))?,
                    slice_data_bit_offset: header.data_bit_offset,
                    first_mb_in_slice: u16::try_from(header.first_mb_in_slice)
                        .map_err(|_| Error::Decode(1))?,
                    slice_type: header.slice_type,
                    direct_spatial_mv_pred_flag: u8::from(header.direct_spatial_mv_pred_flag),
                    num_ref_idx_l0_active_minus1: header.num_ref_idx_l0_active_minus1,
                    num_ref_idx_l1_active_minus1: header.num_ref_idx_l1_active_minus1,
                    cabac_init_idc: header.cabac_init_idc,
                    slice_qp_delta: header.slice_qp_delta,
                    disable_deblocking_filter_idc: header.disable_deblocking_filter_idc,
                    slice_alpha_c0_offset_div2: header.slice_alpha_c0_offset_div2,
                    slice_beta_offset_div2: header.slice_beta_offset_div2,
                    ..Default::default()
                };
                for index in 0..32 {
                    slice_param.ref_pic_list0[index] =
                        reference.get(index).copied().unwrap_or_default();
                    slice_param.ref_pic_list1[index] =
                        reference.get(index).copied().unwrap_or_default();
                }
                let w = header.weights;
                slice_param.luma_log2_weight_denom = w.luma_log2;
                slice_param.chroma_log2_weight_denom = w.chroma_log2;
                slice_param.luma_weight_l0_flag = u8::from(w.l0[0].luma_flag);
                slice_param.chroma_weight_l0_flag = u8::from(w.l0[0].chroma_flag);
                for index in 0..32 {
                    slice_param.luma_weight_l0[index] = w.l0[index].luma;
                    slice_param.luma_offset_l0[index] = w.l0[index].luma_offset;
                    slice_param.chroma_weight_l0[index] = w.l0[index].chroma;
                    slice_param.chroma_offset_l0[index] = w.l0[index].chroma_offset;
                    slice_param.luma_weight_l1[index] = w.l1[index].luma;
                    slice_param.luma_offset_l1[index] = w.l1[index].luma_offset;
                    slice_param.chroma_weight_l1[index] = w.l1[index].chroma;
                    slice_param.chroma_offset_l1[index] = w.l1[index].chroma_offset;
                }
                slice_param.luma_weight_l1_flag = u8::from(w.l1[0].luma_flag);
                slice_param.chroma_weight_l1_flag = u8::from(w.l1[0].chroma_flag);
                let slice_param_id = api.create_buffer_data(
                    self.display,
                    active.context_id,
                    BUFFER_SLICE_PARAM,
                    &slice_param,
                )?;
                buffers.push(slice_param_id);
                let slice_data_id = api.create_buffer_bytes(
                    self.display,
                    active.context_id,
                    BUFFER_SLICE_DATA,
                    slice,
                )?;
                buffers.push(slice_data_id);
                let mut slice_bufs = [slice_param_id, slice_data_id];
                let status = unsafe {
                    (api.fns.render_picture)(
                        self.display,
                        active.context_id,
                        slice_bufs.as_mut_ptr(),
                        slice_bufs.len() as c_int,
                    )
                };
                if status != SUCCESS {
                    return Err(Error::Decode(status));
                }
            }
            let status = unsafe { (api.fns.end_picture)(self.display, active.context_id) };
            if status != SUCCESS {
                return Err(Error::Decode(status));
            }
            let status = unsafe { (api.fns.sync_surface)(self.display, surface) };
            if status != SUCCESS {
                return Err(Error::Decode(status));
            }
            let frame = api.read_surface(
                self.display,
                surface,
                VisibleRect {
                    width: active.width,
                    height: active.height,
                    left: sps.crop_left,
                    top: sps.crop_top,
                },
                pts_us,
            )?;
            Ok(vec![frame])
        })();
        for buffer in buffers {
            unsafe {
                (self.api.fns.destroy_buffer)(self.display, buffer);
            }
        }
        let frames = result?;
        if first_header.nal_ref_idc != 0 {
            let mut reference_pic = current_pic;
            reference_pic.flags = SHORT_TERM_REFERENCE;
            active.frame_counter = active.frame_counter.wrapping_add(1);
            active.references.push(reference_pic);
            let keep = usize::try_from(sps.max_num_ref_frames)
                .unwrap_or(0)
                .clamp(1, 16);
            if active.references.len() > keep {
                let drain = active.references.len() - keep;
                active.references.drain(0..drain);
            }
        }
        Ok(frames)
    }

    pub fn flush(&mut self) -> Result<(), Error> {
        if let Some(active) = self.h264.as_mut() {
            active.references.clear();
            active.frame_counter = 0;
        }
        if let Some(active) = self.hevc.as_mut() {
            active.references.clear();
            active.frame_counter = 0;
            active.prev_poc_lsb = 0;
            active.prev_poc_msb = 0;
        }
        Ok(())
    }
}

impl VaapiDecoder {
    fn decode_hevc_nals(
        &mut self,
        nals: &[NalView<'_>],
        pts_us: i64,
    ) -> Result<Vec<DecodedFrame>, Error> {
        let mut new_sps: Option<HevcSps> = None;
        let mut new_pps: Option<HevcPps> = None;
        let mut slices: Vec<&[u8]> = Vec::new();
        for nal in nals {
            if nal.bytes.len() < 2 || nal.bytes[0] & 0x80 != 0 {
                continue;
            }
            match (nal.bytes[0] >> 1) & 0x3f {
                33 => new_sps = Some(HevcSps::parse(nal.bytes)?),
                34 => new_pps = Some(HevcPps::parse(nal.bytes)?),
                0..=31 => slices.push(nal.bytes),
                _ => {}
            }
        }
        if let Some(sps) = new_sps {
            self.pending_hevc_sps = Some(sps);
        }
        if let Some(pps) = new_pps {
            self.pending_hevc_pps = Some(pps);
        }
        let target_sps = self
            .pending_hevc_sps
            .clone()
            .or_else(|| self.hevc.as_ref().map(|active| active.sps.clone()));
        let target_pps = self
            .pending_hevc_pps
            .clone()
            .or_else(|| self.hevc.as_ref().map(|active| active.pps.clone()));
        let (Some(sps), Some(pps)) = (target_sps, target_pps) else {
            return Ok(Vec::new());
        };
        if pps.sps_id != 0 {
            return Err(Error::Decode(1));
        }
        let needs_rebuild = self
            .hevc
            .as_ref()
            .is_none_or(|active| active.sps.raw != sps.raw || active.pps.raw != pps.raw);
        if needs_rebuild {
            self.create_hevc_active(sps.clone(), pps.clone())?;
        }
        if slices.is_empty() {
            return Ok(Vec::new());
        }
        self.decode_hevc_picture(slices, &sps, &pps, pts_us)
    }

    fn create_hevc_active(&mut self, sps: HevcSps, pps: HevcPps) -> Result<(), Error> {
        self.destroy_hevc_active();
        self.destroy_h264_active();
        if sps.chroma_format_idc != 1 {
            return Err(Error::UnsupportedCodec(VideoCodec::Hevc));
        }
        let api = &self.api;
        let mut config_id = 0;
        let status = unsafe {
            (api.fns.create_config)(
                self.display,
                PROFILE_HEVC_MAIN,
                ENTRYPOINT_VLD,
                ptr::null_mut(),
                0,
                &mut config_id,
            )
        };
        if status != SUCCESS {
            return Err(Error::Init(status));
        }
        let coded_width = sps.coded_width;
        let coded_height = sps.coded_height;
        let reference_slots = usize::try_from(sps.max_dec_pic_buffering_minus1 + 1)
            .unwrap_or(2)
            .clamp(2, 15);
        let surface_count = (reference_slots + 2).min(17);
        let mut surfaces = vec![0u32; surface_count];
        let mut attribs = surface_attribs();
        let status = unsafe {
            (api.fns.create_surfaces)(
                self.display,
                RT_FORMAT_YUV420,
                coded_width,
                coded_height,
                surfaces.as_mut_ptr(),
                surfaces.len() as c_uint,
                attribs.as_mut_ptr().cast(),
                attribs.len() as c_uint,
            )
        };
        if status != SUCCESS {
            unsafe {
                (api.fns.destroy_config)(self.display, config_id);
            }
            return Err(Error::Context(status));
        }
        let mut context_id = 0;
        let status = unsafe {
            (api.fns.create_context)(
                self.display,
                config_id,
                coded_width as c_int,
                coded_height as c_int,
                c_int::from(true),
                ptr::null_mut(),
                0,
                &mut context_id,
            )
        };
        if status != SUCCESS {
            unsafe {
                (api.fns.destroy_surfaces)(
                    self.display,
                    surfaces.as_mut_ptr(),
                    surfaces.len() as c_int,
                );
                (api.fns.destroy_config)(self.display, config_id);
            }
            return Err(Error::Context(status));
        }
        self.hevc = Some(ActiveHevc {
            config_id,
            context_id,
            surfaces,
            next_surface: 0,
            width: sps.width,
            height: sps.height,
            sps,
            pps,
            references: Vec::new(),
            frame_counter: 0,
            prev_poc_lsb: 0,
            prev_poc_msb: 0,
        });
        Ok(())
    }

    fn destroy_hevc_active(&mut self) {
        if let Some(active) = self.hevc.take() {
            unsafe {
                (self.api.fns.destroy_context)(self.display, active.context_id);
                let mut surfaces = active.surfaces;
                (self.api.fns.destroy_surfaces)(
                    self.display,
                    surfaces.as_mut_ptr(),
                    surfaces.len() as c_int,
                );
                (self.api.fns.destroy_config)(self.display, active.config_id);
            }
        }
    }

    fn pick_hevc_surface(active: &mut ActiveHevc) -> SurfaceId {
        for offset in 0..active.surfaces.len() {
            let index = (active.next_surface + offset) % active.surfaces.len();
            let surface = active.surfaces[index];
            if !active
                .references
                .iter()
                .any(|r| r.pic.picture_id == surface)
            {
                active.next_surface = (index + 1) % active.surfaces.len();
                return surface;
            }
        }
        let surface = active.surfaces[active.next_surface];
        active.next_surface = (active.next_surface + 1) % active.surfaces.len();
        active.references.retain(|r| r.pic.picture_id != surface);
        surface
    }

    fn decode_hevc_picture(
        &mut self,
        slices: Vec<&[u8]>,
        sps: &HevcSps,
        pps: &HevcPps,
        pts_us: i64,
    ) -> Result<Vec<DecodedFrame>, Error> {
        let active = self.hevc.as_mut().ok_or(Error::Decode(1))?;
        let mut headers = Vec::with_capacity(slices.len());
        for slice in &slices {
            headers.push(parse_hevc_slice_header(slice, sps, pps)?);
        }
        let first = &headers[0];
        let first_slice = first.first_slice;
        let idr = first.idr;
        let clear_dpb = idr || matches!(first.nal_type, 16..=18);
        if clear_dpb {
            active.references.clear();
        }
        let max_poc_lsb = 1u32 << (sps.log2_max_pic_order_cnt_lsb_minus4 + 4);
        let (poc, poc_lsb, poc_msb) = if idr || matches!(first.nal_type, 16..=18) {
            (0i32, 0u32, 0i32)
        } else {
            let lsb = first.poc_lsb;
            let mut msb = active.prev_poc_msb;
            if lsb < active.prev_poc_lsb && active.prev_poc_lsb - lsb >= max_poc_lsb / 2 {
                msb += max_poc_lsb as i32;
            } else if lsb > active.prev_poc_lsb && lsb - active.prev_poc_lsb > max_poc_lsb / 2 {
                msb -= max_poc_lsb as i32;
            }
            (msb + lsb as i32, lsb, msb)
        };
        let mut ordered_refs: Vec<(HevcReference, u32)> = Vec::new();
        for (index, delta) in first.rps.delta_pocs.iter().enumerate() {
            if !first.rps.used.get(index).copied().unwrap_or(false) {
                continue;
            }
            let target = poc.checked_add(*delta).ok_or(Error::Decode(1))?;
            let found = active
                .references
                .iter()
                .find(|reference| reference.poc == target)
                .copied()
                .ok_or(Error::Decode(1))?;
            let relation = if *delta < 0 {
                VA_PICTURE_HEVC_RPS_ST_CURR_BEFORE
            } else {
                VA_PICTURE_HEVC_RPS_ST_CURR_AFTER
            };
            ordered_refs.push((found, relation));
        }
        for long_term in &first.long_term {
            if !long_term.used || clear_dpb {
                continue;
            }
            let target_lsb = long_term.poc_lsb;
            let found = active
                .references
                .iter()
                .find(|reference| {
                    (reference.poc.rem_euclid(max_poc_lsb as i32) as u32) == target_lsb
                })
                .copied()
                .ok_or(Error::Decode(1))?;
            ordered_refs.push((
                found,
                VA_PICTURE_HEVC_RPS_LT_CURR | VA_PICTURE_HEVC_LONG_TERM_REFERENCE,
            ));
        }
        let surface = Self::pick_hevc_surface(active);
        let current_pic = VaPictureHevc {
            picture_id: surface,
            pic_order_cnt: poc,
            flags: 0,
            reserved: [0; 4],
        };
        let mut sorted_refs: Vec<(HevcReference, u32)> = ordered_refs.clone();
        sorted_refs.sort_by_key(|(reference, _)| reference.poc);
        let mut reference_frames = [VaPictureHevc::invalid(); 15];
        for (index, (reference, relation)) in sorted_refs.iter().take(15).enumerate() {
            let mut pic = reference.pic;
            pic.flags = reference.pic.flags | relation;
            reference_frames[index] = pic;
        }
        let mut ref_list0 = [0xffu8; 15];
        let mut ref_list1 = [0xffu8; 15];
        for (index, (reference, _)) in ordered_refs.iter().take(15).enumerate() {
            let frame_index = sorted_refs
                .iter()
                .position(|(candidate, _)| candidate.pic.picture_id == reference.pic.picture_id)
                .unwrap_or(0);
            ref_list0[index] = frame_index as u8;
        }
        if first.slice_type == 0 {
            for (index, (reference, _)) in ordered_refs.iter().rev().take(15).enumerate() {
                let frame_index = sorted_refs
                    .iter()
                    .position(|(candidate, _)| candidate.pic.picture_id == reference.pic.picture_id)
                    .unwrap_or(0);
                ref_list1[index] = frame_index as u8;
            }
        }
        let mut picture = VaPictureParameterHevc {
            curr_pic: current_pic,
            reference_frames,
            pic_width_in_luma_samples: sps.coded_width as u16,
            pic_height_in_luma_samples: sps.coded_height as u16,
            pic_fields: 0,
            sps_max_dec_pic_buffering_minus1: sps.max_dec_pic_buffering_minus1 as u8,
            bit_depth_luma_minus8: sps.bit_depth_luma_minus8 as u8,
            bit_depth_chroma_minus8: sps.bit_depth_chroma_minus8 as u8,
            pcm_sample_bit_depth_luma_minus1: if sps.pcm_enabled_flag {
                sps.pcm_sample_bit_depth_luma_minus1
            } else {
                255
            },
            pcm_sample_bit_depth_chroma_minus1: if sps.pcm_enabled_flag {
                sps.pcm_sample_bit_depth_chroma_minus1
            } else {
                255
            },
            log2_min_luma_coding_block_size_minus3: sps.log2_min_cb_size_minus3 as u8,
            log2_diff_max_min_luma_coding_block_size: sps.log2_diff_max_min_cb_size as u8,
            log2_min_transform_block_size_minus2: sps.log2_min_tb_size_minus2 as u8,
            log2_diff_max_min_transform_block_size: sps.log2_diff_max_min_tb_size as u8,
            log2_min_pcm_luma_coding_block_size_minus3: if sps.pcm_enabled_flag {
                sps.log2_min_pcm_cb_size_minus3
            } else {
                253
            },
            log2_diff_max_min_pcm_luma_coding_block_size: if sps.pcm_enabled_flag {
                sps.log2_diff_max_min_pcm_cb_size
            } else {
                0
            },
            max_transform_hierarchy_depth_intra: sps.max_transform_hierarchy_depth_intra as u8,
            max_transform_hierarchy_depth_inter: sps.max_transform_hierarchy_depth_inter as u8,
            init_qp_minus26: pps.init_qp_minus26,
            diff_cu_qp_delta_depth: pps.diff_cu_qp_delta_depth,
            pps_cb_qp_offset: pps.pps_cb_qp_offset,
            pps_cr_qp_offset: pps.pps_cr_qp_offset,
            log2_parallel_merge_level_minus2: pps.log2_parallel_merge_level_minus2 as u8,
            num_tile_columns_minus1: pps.num_tile_columns_minus1 as u8,
            num_tile_rows_minus1: pps.num_tile_rows_minus1 as u8,
            column_width_minus1: pps.column_width_minus1,
            row_height_minus1: pps.row_height_minus1,
            slice_parsing_fields: 0,
            log2_max_pic_order_cnt_lsb_minus4: sps.log2_max_pic_order_cnt_lsb_minus4 as u8,
            num_short_term_ref_pic_sets: sps.num_short_term_ref_pic_sets as u8,
            num_long_term_ref_pics_sps: sps.num_long_term_ref_pics_sps as u8,
            num_ref_idx_l0_default_active_minus1: pps.num_ref_idx_l0_default_active_minus1,
            num_ref_idx_l1_default_active_minus1: pps.num_ref_idx_l1_default_active_minus1,
            pps_beta_offset_div2: pps.pps_beta_offset_div2,
            pps_tc_offset_div2: pps.pps_tc_offset_div2,
            num_extra_slice_header_bits: pps.num_extra_slice_header_bits as u8,
            st_rps_bits: if first.rps_in_sps {
                0
            } else {
                first.st_rps_bits
            },
            reserved: [0; 8],
        };
        picture.pic_fields = (sps.chroma_format_idc & 3)
            | (u32::from(sps.separate_colour_plane_flag) << 2)
            | (u32::from(sps.pcm_enabled_flag) << 3)
            | (u32::from(sps.scaling_list_enabled_flag) << 4)
            | (u32::from(pps.transform_skip_enabled_flag) << 5)
            | (u32::from(sps.amp_enabled_flag) << 6)
            | (u32::from(sps.strong_intra_smoothing_enabled_flag) << 7)
            | (u32::from(pps.sign_data_hiding_enabled_flag) << 8)
            | (u32::from(pps.constrained_intra_pred_flag) << 9)
            | (u32::from(pps.cu_qp_delta_enabled_flag) << 10)
            | (u32::from(pps.weighted_pred_flag) << 11)
            | (u32::from(pps.weighted_bipred_flag) << 12)
            | (u32::from(pps.transquant_bypass_enabled_flag) << 13)
            | (u32::from(pps.tiles_enabled_flag) << 14)
            | (u32::from(pps.entropy_coding_sync_enabled_flag) << 15)
            | (u32::from(pps.pps_loop_filter_across_slices_enabled_flag) << 16)
            | (u32::from(pps.loop_filter_across_tiles_enabled_flag) << 17)
            | (u32::from(sps.pcm_loop_filter_disabled_flag) << 18);
        picture.slice_parsing_fields = u32::from(pps.lists_modification_present_flag)
            | (u32::from(sps.long_term_ref_pics_present_flag) << 1)
            | (u32::from(sps.sps_temporal_mvp_enabled_flag) << 2)
            | (u32::from(pps.cabac_init_present_flag) << 3)
            | (u32::from(pps.output_flag_present_flag) << 4)
            | (u32::from(pps.dependent_slice_segments_enabled_flag) << 5)
            | (u32::from(pps.pps_slice_chroma_qp_offsets_present_flag) << 6)
            | (u32::from(sps.sample_adaptive_offset_enabled_flag) << 7)
            | (u32::from(pps.deblocking_filter_override_enabled_flag) << 8)
            | (u32::from(pps.pps_deblocking_filter_disabled_flag) << 9)
            | (u32::from(pps.slice_segment_header_extension_present_flag) << 10)
            | (u32::from(first.irap) << 11)
            | (u32::from(first.idr) << 12)
            | (u32::from(first.slice_type == 2) << 13);
        let api = &self.api;
        let mut buffers: Vec<BufferId> = Vec::new();
        let result = (|| -> Result<Vec<DecodedFrame>, Error> {
            let picture_id =
                api.create_buffer_data(self.display, active.context_id, BUFFER_PICTURE, &picture)?;
            buffers.push(picture_id);
            let status =
                unsafe { (api.fns.begin_picture)(self.display, active.context_id, surface) };
            if status != SUCCESS {
                return Err(Error::Decode(status));
            }
            let mut first_bufs = [picture_id];
            let status = unsafe {
                (api.fns.render_picture)(
                    self.display,
                    active.context_id,
                    first_bufs.as_mut_ptr(),
                    first_bufs.len() as c_int,
                )
            };
            if status != SUCCESS {
                return Err(Error::Decode(status));
            }
            for (index, (slice, header)) in slices.iter().zip(headers.iter()).enumerate() {
                let mut slice_param = VaSliceParameterHevc {
                    slice_data_size: u32::try_from(slice.len()).map_err(|_| Error::Decode(1))?,
                    slice_data_byte_offset: header.data_byte_offset,
                    slice_segment_address: header.segment_address,
                    ..Default::default()
                };
                slice_param.ref_pic_list[0] = ref_list0;
                slice_param.ref_pic_list[1] = ref_list1;
                let last_slice = index + 1 == slices.len();
                slice_param.long_slice_flags = u32::from(last_slice)
                    | (u32::from(header.dependent) << 1)
                    | (u32::from(header.slice_type & 0x3) << 2)
                    | (u32::from(header.sao_luma) << 6)
                    | (u32::from(header.sao_chroma) << 7)
                    | (u32::from(header.mvd_l1_zero) << 8)
                    | (u32::from(header.cabac_init) << 9)
                    | (u32::from(header.temporal_mvp) << 10)
                    | (u32::from(header.deblocking_disabled) << 11)
                    | (u32::from(header.collocated_from_l0) << 12)
                    | (u32::from(header.loop_filter_across_slices) << 13);
                slice_param.collocated_ref_idx = header.collocated_ref_idx;
                slice_param.num_ref_idx_l0_active_minus1 = header.num_ref_idx_l0_active_minus1;
                slice_param.num_ref_idx_l1_active_minus1 = header.num_ref_idx_l1_active_minus1;
                slice_param.slice_qp_delta = header.slice_qp_delta;
                slice_param.slice_cb_qp_offset = header.slice_cb_qp_offset;
                slice_param.slice_cr_qp_offset = header.slice_cr_qp_offset;
                slice_param.slice_beta_offset_div2 = header.beta_offset_div2;
                slice_param.slice_tc_offset_div2 = header.tc_offset_div2;
                slice_param.luma_log2_weight_denom = header.weights.luma_log2;
                slice_param.delta_chroma_log2_weight_denom = header.weights.delta_chroma_log2;
                slice_param.delta_luma_weight_l0 = header.weights.delta_luma_l0;
                slice_param.luma_offset_l0 = header.weights.luma_offset_l0;
                slice_param.delta_chroma_weight_l0 = header.weights.delta_chroma_l0;
                slice_param.chroma_offset_l0 = header.weights.chroma_offset_l0;
                slice_param.delta_luma_weight_l1 = header.weights.delta_luma_l1;
                slice_param.luma_offset_l1 = header.weights.luma_offset_l1;
                slice_param.delta_chroma_weight_l1 = header.weights.delta_chroma_l1;
                slice_param.chroma_offset_l1 = header.weights.chroma_offset_l1;
                slice_param.five_minus_max_num_merge_cand = header.five_minus_max_num_merge_cand;
                slice_param.slice_data_num_emu_prevn_bytes = header.emu_bytes;
                let slice_param_id = api.create_buffer_data(
                    self.display,
                    active.context_id,
                    BUFFER_SLICE_PARAM,
                    &slice_param,
                )?;
                buffers.push(slice_param_id);
                let slice_data_id = api.create_buffer_bytes(
                    self.display,
                    active.context_id,
                    BUFFER_SLICE_DATA,
                    slice,
                )?;
                buffers.push(slice_data_id);
                let mut slice_bufs = [slice_param_id, slice_data_id];
                let status = unsafe {
                    (api.fns.render_picture)(
                        self.display,
                        active.context_id,
                        slice_bufs.as_mut_ptr(),
                        slice_bufs.len() as c_int,
                    )
                };
                if status != SUCCESS {
                    return Err(Error::Decode(status));
                }
            }
            let status = unsafe { (api.fns.end_picture)(self.display, active.context_id) };
            if status != SUCCESS {
                return Err(Error::Decode(status));
            }
            let status = unsafe { (api.fns.sync_surface)(self.display, surface) };
            if status != SUCCESS {
                return Err(Error::Decode(status));
            }
            let frame = api.read_surface(
                self.display,
                surface,
                VisibleRect {
                    width: active.width,
                    height: active.height,
                    left: sps.crop_left,
                    top: sps.crop_top,
                },
                pts_us,
            )?;
            Ok(vec![frame])
        })();
        for buffer in buffers {
            unsafe {
                (self.api.fns.destroy_buffer)(self.display, buffer);
            }
        }
        let frames = result?;
        active.frame_counter = active.frame_counter.wrapping_add(1);
        if !idr && !matches!(first.nal_type, 16..=18) {
            active.prev_poc_lsb = poc_lsb;
            active.prev_poc_msb = poc_msb;
        }
        let non_reference = matches!(first.nal_type, 0 | 2 | 4 | 6 | 8 | 18);
        if !non_reference && first_slice {
            active.references.push(HevcReference {
                pic: current_pic,
                poc,
            });
            let keep = usize::try_from(sps.max_dec_pic_buffering_minus1 + 1)
                .unwrap_or(2)
                .clamp(2, 15);
            if active.references.len() > keep {
                let drain = active.references.len() - keep;
                active.references.drain(0..drain);
            }
        }
        Ok(frames)
    }
}

impl Drop for VaapiDecoder {
    fn drop(&mut self) {
        self.destroy_h264_active();
        self.destroy_hevc_active();
        unsafe {
            (self.api.fns.terminate)(self.display);
        }
    }
}

impl VaApi {
    fn create_buffer_data<T>(
        &self,
        display: Display,
        context: ContextId,
        kind: u32,
        data: &T,
    ) -> Result<BufferId, Error> {
        self.create_buffer_ptr(
            display,
            context,
            kind,
            data as *const T as *const c_void,
            std::mem::size_of::<T>(),
        )
    }

    fn create_buffer_bytes(
        &self,
        display: Display,
        context: ContextId,
        kind: u32,
        bytes: &[u8],
    ) -> Result<BufferId, Error> {
        self.create_buffer_ptr(
            display,
            context,
            kind,
            bytes.as_ptr() as *const c_void,
            bytes.len(),
        )
    }

    fn create_buffer_ptr(
        &self,
        display: Display,
        context: ContextId,
        kind: u32,
        data: *const c_void,
        size: usize,
    ) -> Result<BufferId, Error> {
        let mut id = 0;
        let status = unsafe {
            (self.fns.create_buffer)(
                display,
                context,
                kind,
                size as c_uint,
                1,
                data as *mut c_void,
                &mut id,
            )
        };
        if status != SUCCESS {
            return Err(Error::Decode(status));
        }
        Ok(id)
    }

    fn read_surface(
        &self,
        display: Display,
        surface: SurfaceId,
        rect: VisibleRect,
        pts_us: i64,
    ) -> Result<DecodedFrame, Error> {
        let mut image: VaImage = unsafe { std::mem::zeroed() };
        let status = unsafe { (self.fns.derive_image)(display, surface, &mut image) };
        if status != SUCCESS {
            return Err(Error::Decode(status));
        }
        let result = (|| -> Result<DecodedFrame, Error> {
            if image.image_id == 0 || image.num_planes < 2 {
                return Err(Error::InvalidOutput);
            }
            let mut mapped: *mut c_void = ptr::null_mut();
            let status = unsafe { (self.fns.map_buffer)(display, image.buf, &mut mapped) };
            if status != SUCCESS {
                return Err(Error::Decode(status));
            }
            if mapped.is_null() {
                unsafe {
                    let _ = (self.fns.unmap_buffer)(display, image.buf);
                }
                return Err(Error::InvalidOutput);
            }
            let copy_result = (|| -> Result<DecodedFrame, Error> {
                let image_width = usize::from(image.width);
                let image_height = usize::from(image.height);
                let width = rect.width as usize;
                let height = rect.height as usize;
                let crop_left = rect.left as usize;
                let crop_top = rect.top as usize;
                let pitch = image.pitches[0] as usize;
                let uv_pitch = image.pitches[1] as usize;
                let y_offset = image.offsets[0] as usize;
                let uv_offset = image.offsets[1] as usize;
                if width == 0
                    || height == 0
                    || !width.is_multiple_of(2)
                    || !height.is_multiple_of(2)
                    || crop_left + width > image_width
                    || crop_top + height > image_height
                    || pitch < image_width
                    || uv_pitch < image_width
                    || y_offset + pitch * image_height > image.data_size as usize
                    || uv_offset + uv_pitch * image_height / 2 > image.data_size as usize
                {
                    return Err(Error::InvalidOutput);
                }
                let base = mapped as *const u8;
                let mut y = vec![0u8; width * height];
                for row in 0..height {
                    let src = unsafe { base.add(y_offset + (crop_top + row) * pitch + crop_left) };
                    y[row * width..(row + 1) * width]
                        .copy_from_slice(unsafe { std::slice::from_raw_parts(src, width) });
                }
                let cw = width / 2;
                let ch = height / 2;
                let mut u = vec![0u8; cw * ch];
                let mut v = vec![0u8; cw * ch];
                for row in 0..ch {
                    let src = unsafe {
                        base.add(uv_offset + (crop_top / 2 + row) * uv_pitch + (crop_left / 2) * 2)
                    };
                    let bytes = unsafe { std::slice::from_raw_parts(src, width) };
                    for col in 0..cw {
                        u[row * cw + col] = bytes[col * 2];
                        v[row * cw + col] = bytes[col * 2 + 1];
                    }
                }
                Ok(DecodedFrame {
                    width: width as u32,
                    height: height as u32,
                    y,
                    y_stride: width,
                    u,
                    u_stride: cw,
                    v,
                    v_stride: cw,
                    pts_us,
                })
            })();
            let status = unsafe { (self.fns.unmap_buffer)(display, image.buf) };
            copy_result.and_then(|frame| {
                if status == SUCCESS {
                    Ok(frame)
                } else {
                    Err(Error::Decode(status))
                }
            })
        })();
        unsafe {
            let _ = (self.fns.destroy_image)(display, image.image_id);
        }
        result
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    #[test]
    fn decode_buffer_layouts_match_libva() {
        assert_eq!(std::mem::size_of::<VaPictureH264>(), 36);
        assert_eq!(std::mem::size_of::<VaPictureParameterH264>(), 672);
        assert_eq!(std::mem::size_of::<VaIqMatrixH264>(), 240);
        assert_eq!(std::mem::size_of::<VaSliceParameterH264>(), 3128);
        assert_eq!(std::mem::size_of::<VaPictureHevc>(), 28);
        assert_eq!(std::mem::size_of::<VaPictureParameterHevc>(), 604);
        assert_eq!(std::mem::size_of::<VaSliceParameterHevc>(), 264);
        assert_eq!(std::mem::size_of::<VaImage>(), 120);
    }
}
