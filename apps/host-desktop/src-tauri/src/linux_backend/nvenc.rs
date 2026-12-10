//! Linux Host hardware H.264 encoder: NVIDIA NVENC through its stable C API,
//! loaded with libloading (`libcuda.so.1` + `libnvidia-encode.so.1`, both
//! shipped by the distro `nvidia-utils` package). Like the openh264 sibling
//! this module hand-copies the ABI instead of adding a codegen step; the
//! struct layouts, GUIDs and enum values are copied from
//! FFmpeg/nv-codec-headers **n12.2.72.0** `nvEncodeAPI.h` (MIT). Drivers ship
//! backward-compatible interface versions, so requesting API 12.2 works on
//! any driver ≥ 537.13.
//!
//! Input path: the classic system-memory input buffer (the one FFmpeg uses
//! for non-hwaccel frames). The capture frame is converted BGRA→NV12 on the
//! CPU directly into a driver-owned NV12 input surface via
//! `nvEncLockInputBuffer`, then encoded. The CUDADEVICEPTR register/map path
//! was measured broken on driver 615.78.08 (nvEncEncodePicture returns
//! NV_ENC_ERR_EVENT_NOT_REGISTERD in sync mode; see the plan evidence), while
//! this path encodes cleanly on the same driver. Sync mode (no async events):
//! one `nvEncEncodePicture` per frame completes the encode before returning.
//!
//! Contract with the shared media path (see `encoder.rs`): one Annex-B access
//! unit per output, no B-frames (`frameIntervalP = 1`), SPS/PPS in every IDR
//! (`repeatSPSPPS`), IDR on demand via `NV_ENC_PIC_FLAG_FORCEINTRA`
//! (docs/plans/2026-11-02-linux-nvenc-60fps.md 설계).

use std::ffi::c_void;
use std::slice;

use libloading::Library;

use super::convert::{self, BgraFrame};
use super::encoder::{EncodedAu, EncoderMeta, VideoEncoder};

// ---------------------------------------------------------------------------
// Constants copied from nvEncodeAPI.h (n12.2.72.0)
// ---------------------------------------------------------------------------

/// NVENCAPI_VERSION = major | minor<<24 for SDK 12.2.
const NVENCAPI_VERSION: u32 = 12 | (2 << 24);

/// NVENCAPI_STRUCT_VERSION(ver) = NVENCAPI_VERSION | ver<<16 | 0x7<<28.
/// Newer structs additionally OR `1<<31` — copied verbatim per struct.
const fn struct_version(ver: u32, extra_bit31: bool) -> u32 {
    NVENCAPI_VERSION | (ver << 16) | (0x7 << 28) | if extra_bit31 { 1 << 31 } else { 0 }
}

const NV_ENCODE_API_FUNCTION_LIST_VER: u32 = struct_version(2, false);
const NV_ENC_OPEN_ENCODE_SESSION_EX_PARAMS_VER: u32 = struct_version(1, false);
const NV_ENC_INITIALIZE_PARAMS_VER: u32 = struct_version(7, true);
const NV_ENC_CONFIG_VER: u32 = struct_version(9, true);
const NV_ENC_PRESET_CONFIG_VER: u32 = struct_version(5, true);
const NV_ENC_PIC_PARAMS_VER: u32 = struct_version(7, true);
const NV_ENC_LOCK_BITSTREAM_VER: u32 = struct_version(2, true);
const NV_ENC_LOCK_INPUT_BUFFER_VER: u32 = struct_version(1, false);
const NV_ENC_CREATE_INPUT_BUFFER_VER: u32 = struct_version(2, false);
const NV_ENC_CREATE_BITSTREAM_BUFFER_VER: u32 = struct_version(1, false);
const NV_ENC_RECONFIGURE_PARAMS_VER: u32 = struct_version(2, true);

const NV_ENC_DEVICE_TYPE_CUDA: u32 = 1;
const NV_ENC_BUFFER_FORMAT_NV12: u32 = 1;
const NV_ENC_PARAMS_RC_CBR: u32 = 2;
const NV_ENC_PIC_STRUCT_FRAME: u32 = 1;
/// Real IDR (valid only with PTD): the viewer releases its recovery gate on
/// an IDR NAL, never on a non-IDR all-intra picture.
const NV_ENC_PIC_FLAG_FORCEIDR: u32 = 0x2;
const NV_ENC_PIC_FLAG_OUTPUT_SPSPPS: u32 = 0x4;
const NV_ENC_TUNING_INFO_ULTRA_LOW_LATENCY: i32 = 3;
const NV_ENC_H264_ENTROPY_CODING_MODE_CAVLC: u32 = 0x2;
const NV_ENC_H264_ENTROPY_CODING_MODE_CABAC: u32 = 0x1;
/// NV_ENC_RC_PARAMS bitfield word: enableMinQP.
const NV_ENC_RC_ENABLE_MIN_QP_BIT: u32 = 1;
const NVENC_INFINITE_GOPLENGTH: u32 = 0xffff_ffff;
/// NV_ENC_CONFIG_H264 bitfield slot 12 of 25 (see header bitfield order).
const NV_ENC_CONFIG_H264_REPEAT_SPSPPS_BIT: u32 = 1 << 12;
const NV_ENC_CONFIG_H264_ENABLE_INTRA_REFRESH_BIT: u32 = 1 << 10;
/// NV_ENC_CONFIG_HEVC bitfield word: repeatSPSPPS is bit 7, enableIntraRefresh
/// bit 8 and chromaFormatIDC (4:2:0 = 1) occupies bits 9-10.
const NV_ENC_CONFIG_HEVC_REPEAT_SPSPPS_BIT: u32 = 1 << 7;
const NV_ENC_CONFIG_HEVC_ENABLE_INTRA_REFRESH_BIT: u32 = 1 << 8;
const NV_ENC_CONFIG_HEVC_CHROMA_FORMAT_IDC_420: u32 = 1 << 9;

const NV_ENC_CODEC_H264_GUID: Guid = Guid {
    data1: 0x6bc8_2762,
    data2: 0x4e63,
    data3: 0x4ca4,
    data4: [0xaa, 0x85, 0x1e, 0x50, 0xf3, 0x21, 0xf6, 0xbf],
};
const NV_ENC_H264_PROFILE_BASELINE_GUID: Guid = Guid {
    data1: 0x0727_bcaa,
    data2: 0x78c4,
    data3: 0x4c83,
    data4: [0x8c, 0x2f, 0xef, 0x3d, 0xff, 0x26, 0x7c, 0x6a],
};
// {790CDC88-4522-4d7B-9425-BDA9975F7603}
// {E7CBC309-4F7A-4B89-AF2A-D537C92BE310}
const NV_ENC_H264_PROFILE_HIGH_GUID: Guid = Guid {
    data1: 0xe7cb_c309,
    data2: 0x4f7a,
    data3: 0x4b89,
    data4: [0xaf, 0x2a, 0xd5, 0x37, 0xc9, 0x2b, 0xe3, 0x10],
};
const NV_ENC_CODEC_HEVC_GUID: Guid = Guid {
    data1: 0x790c_dc88,
    data2: 0x4522,
    data3: 0x4d7b,
    data4: [0x94, 0x25, 0xbd, 0xa9, 0x97, 0x5f, 0x76, 0x03],
};
// {B514C39A-B55B-40FA-878F-F1253B4DFDEC}
const NV_ENC_HEVC_PROFILE_MAIN_GUID: Guid = Guid {
    data1: 0xb514_c39a,
    data2: 0xb55b,
    data3: 0x40fa,
    data4: [0x87, 0x8f, 0xf1, 0x25, 0x3b, 0x4d, 0xfd, 0xec],
};
const NV_ENC_PRESET_P4_GUID: Guid = Guid {
    data1: 0x90a7_b826,
    data2: 0xdf06,
    data3: 0x4862,
    data4: [0xb9, 0xd2, 0xcd, 0x6d, 0x73, 0xa0, 0x86, 0x81],
};

/// CUDA_SUCCESS.
const CUDA_SUCCESS: i32 = 0;

const CUDA_LIBRARY_CANDIDATES: &[&str] = &["libcuda.so.1", "libcuda.so"];
const ENCODE_LIBRARY_CANDIDATES: &[&str] = &["libnvidia-encode.so.1", "libnvidia-encode.so"];

fn load_first_library(candidates: &[&str], what: &str) -> Result<Library, String> {
    let mut last = "no candidates".to_string();
    for name in candidates {
        match unsafe { Library::new(*name) } {
            Ok(lib) => return Ok(lib),
            Err(error) => last = format!("{name}: {error}"),
        }
    }
    Err(format!("{what} not found; last error: {last}"))
}

// ---------------------------------------------------------------------------
// ABI structs (field order and types copied from the header; unused function
// pointers stay `usize` placeholders and used ones are `Option<fn>` so the
// zero-filled table is a valid value before the driver fills it)
// ---------------------------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

type NvencStatus = i32;

#[repr(C)]
struct EncodeApiFunctionList {
    version: u32,
    reserved: u32,
    nv_enc_open_encode_session: usize,
    nv_enc_get_encode_guid_count: usize,
    nv_enc_get_encode_profile_guid_count: usize,
    nv_enc_get_encode_profile_guids: usize,
    nv_enc_get_encode_guids: usize,
    nv_enc_get_input_format_count: usize,
    nv_enc_get_input_formats: usize,
    nv_enc_get_encode_caps:
        Option<unsafe extern "C" fn(*mut c_void, Guid, *mut c_void, *mut i32) -> NvencStatus>,
    nv_enc_get_encode_preset_count: usize,
    nv_enc_get_encode_preset_guids: usize,
    nv_enc_get_encode_preset_config: usize,
    nv_enc_initialize_encoder:
        Option<unsafe extern "C" fn(*mut c_void, *mut InitializeParams) -> NvencStatus>,
    nv_enc_create_input_buffer:
        Option<unsafe extern "C" fn(*mut c_void, *mut CreateInputBuffer) -> NvencStatus>,
    nv_enc_destroy_input_buffer: Option<unsafe extern "C" fn(*mut c_void, usize) -> NvencStatus>,
    nv_enc_create_bitstream_buffer:
        Option<unsafe extern "C" fn(*mut c_void, *mut CreateBitstreamBuffer) -> NvencStatus>,
    nv_enc_destroy_bitstream_buffer:
        Option<unsafe extern "C" fn(*mut c_void, *mut c_void) -> NvencStatus>,
    nv_enc_encode_picture: Option<unsafe extern "C" fn(*mut c_void, *mut PicParams) -> NvencStatus>,
    nv_enc_lock_bitstream:
        Option<unsafe extern "C" fn(*mut c_void, *mut LockBitstream) -> NvencStatus>,
    nv_enc_unlock_bitstream: Option<unsafe extern "C" fn(*mut c_void, *mut c_void) -> NvencStatus>,
    nv_enc_lock_input_buffer:
        Option<unsafe extern "C" fn(*mut c_void, *mut LockInputBuffer) -> NvencStatus>,
    nv_enc_unlock_input_buffer: Option<unsafe extern "C" fn(*mut c_void, usize) -> NvencStatus>,
    nv_enc_get_encode_stats: usize,
    nv_enc_get_sequence_params: usize,
    nv_enc_register_async_event:
        Option<unsafe extern "C" fn(*mut c_void, *mut NvEncEventParams) -> NvencStatus>,
    nv_enc_unregister_async_event:
        Option<unsafe extern "C" fn(*mut c_void, *mut NvEncEventParams) -> NvencStatus>,
    nv_enc_map_input_resource: usize,
    nv_enc_unmap_input_resource: usize,
    nv_enc_destroy_encoder: Option<unsafe extern "C" fn(*mut c_void) -> NvencStatus>,
    nv_enc_invalidate_ref_frames: usize,
    nv_enc_open_encode_session_ex: Option<
        unsafe extern "C" fn(*mut OpenEncodeSessionExParams, *mut *mut c_void) -> NvencStatus,
    >,
    nv_enc_register_resource: usize,
    nv_enc_unregister_resource: usize,
    nv_enc_reconfigure_encoder:
        Option<unsafe extern "C" fn(*mut c_void, *mut ReconfigureParams) -> NvencStatus>,
    reserved1: usize,
    nv_enc_create_mv_buffer: usize,
    nv_enc_destroy_mv_buffer: usize,
    nv_enc_run_motion_estimation_only: usize,
    nv_enc_get_last_error_string:
        Option<unsafe extern "C" fn(*mut c_void) -> *const std::ffi::c_char>,
    nv_enc_set_io_cuda_streams: usize,
    nv_enc_get_encode_preset_config_ex: Option<
        unsafe extern "C" fn(*mut c_void, Guid, Guid, i32, *mut PresetConfig) -> NvencStatus,
    >,
    nv_enc_get_sequence_param_ex: usize,
    nv_enc_restore_encoder_state: usize,
    nv_enc_lookahead_picture: usize,
    reserved2: [usize; 275],
}

impl EncodeApiFunctionList {
    /// Zero-fills the table: every field is valid at zero (`Option<fn>` is
    /// `None`, placeholders are null) before the driver overwrites it.
    fn zeroed() -> Box<Self> {
        // SAFETY: plain-old-data with all-zero-valid fields; see above.
        unsafe { Box::new(std::mem::zeroed()) }
    }
}

/// The function pointers this encoder actually calls, extracted (and
/// null-checked) from the driver-filled table once, so every later call site
/// works with plain function pointers instead of `Option`s.
#[derive(Clone, Copy)]
struct NvencFns {
    open_encode_session_ex:
        unsafe extern "C" fn(*mut OpenEncodeSessionExParams, *mut *mut c_void) -> NvencStatus,
    get_encode_preset_config_ex:
        unsafe extern "C" fn(*mut c_void, Guid, Guid, i32, *mut PresetConfig) -> NvencStatus,
    initialize_encoder: unsafe extern "C" fn(*mut c_void, *mut InitializeParams) -> NvencStatus,
    create_bitstream_buffer:
        unsafe extern "C" fn(*mut c_void, *mut CreateBitstreamBuffer) -> NvencStatus,
    destroy_bitstream_buffer: unsafe extern "C" fn(*mut c_void, *mut c_void) -> NvencStatus,
    create_input_buffer: unsafe extern "C" fn(*mut c_void, *mut CreateInputBuffer) -> NvencStatus,
    destroy_input_buffer: unsafe extern "C" fn(*mut c_void, usize) -> NvencStatus,
    lock_input_buffer: unsafe extern "C" fn(*mut c_void, *mut LockInputBuffer) -> NvencStatus,
    unlock_input_buffer: unsafe extern "C" fn(*mut c_void, usize) -> NvencStatus,
    encode_picture: unsafe extern "C" fn(*mut c_void, *mut PicParams) -> NvencStatus,
    lock_bitstream: unsafe extern "C" fn(*mut c_void, *mut LockBitstream) -> NvencStatus,
    unlock_bitstream: unsafe extern "C" fn(*mut c_void, *mut c_void) -> NvencStatus,
    destroy_encoder: unsafe extern "C" fn(*mut c_void) -> NvencStatus,
    reconfigure_encoder: unsafe extern "C" fn(*mut c_void, *mut ReconfigureParams) -> NvencStatus,
    get_last_error_string: unsafe extern "C" fn(*mut c_void) -> *const std::ffi::c_char,
}

impl NvencFns {
    /// Check an NVENC status and append the driver's error string when the
    /// session can provide one.
    fn check(&self, encoder: *mut c_void, status: NvencStatus, call: &str) -> Result<(), String> {
        if status == 0 {
            return Ok(());
        }
        let detail = self.last_error(encoder);
        if detail.is_empty() {
            return Err(format!("NVENC {call} failed: {}", status_name(status)));
        }
        Err(format!(
            "NVENC {call} failed: {} ({detail})",
            status_name(status)
        ))
    }

    fn last_error(&self, encoder: *mut c_void) -> String {
        if encoder.is_null() {
            return String::new();
        }
        // SAFETY: the driver-owned error string is read while the session is
        // still valid.
        let message = unsafe { (self.get_last_error_string)(encoder) };
        if message.is_null() {
            return String::new();
        }
        // SAFETY: NVENC returns a NUL-terminated static string.
        let text = unsafe { std::ffi::CStr::from_ptr(message) };
        text.to_string_lossy().into_owned()
    }
}

#[repr(C)]
struct NvEncEventParams {
    version: u32,
    reserved: u32,
    completion_event: *mut c_void,
    reserved1: [u32; 254],
    reserved2: [usize; 64],
}

#[repr(C)]
struct OpenEncodeSessionExParams {
    version: u32,
    device_type: u32,
    device: *mut c_void,
    reserved: *mut c_void,
    api_version: u32,
    reserved1: [u32; 253],
    reserved2: [usize; 64],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Qp {
    qp_inter_p: u32,
    qp_inter_b: u32,
    qp_intra: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RcParams {
    version: u32,
    rate_control_mode: u32,
    const_qp: Qp,
    average_bit_rate: u32,
    max_bit_rate: u32,
    vbv_buffer_size: u32,
    vbv_initial_delay: u32,
    /// enableMinQP..reservedBitFields, all zero (no lookahead, no AQ).
    bitfields: u32,
    min_qp: Qp,
    max_qp: Qp,
    initial_rc_qp: Qp,
    temporal_layer_idx_mask: u32,
    temporal_layer_qp: [u8; 8],
    target_quality: u8,
    target_quality_lsb: u8,
    lookahead_depth: u16,
    low_delay_key_frame_scale: u8,
    y_dc_qp_index_offset: i8,
    u_dc_qp_index_offset: i8,
    v_dc_qp_index_offset: i8,
    qp_map_mode: u32,
    multi_pass: u32,
    alpha_layer_bitrate_ratio: u32,
    cb_qp_index_offset: i8,
    cr_qp_index_offset: i8,
    reserved2: u16,
    lookahead_level: u32,
    reserved: [u32; 3],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct VuiParameters {
    overscan_info_present_flag: u32,
    overscan_info: u32,
    video_signal_type_present_flag: u32,
    video_format: u32,
    video_full_range_flag: u32,
    colour_description_present_flag: u32,
    colour_primaries: u32,
    transfer_characteristics: u32,
    colour_matrix: u32,
    chroma_sample_location_flag: u32,
    chroma_sample_location_top: u32,
    chroma_sample_location_bot: u32,
    bitstream_restriction_flag: u32,
    timing_info_present_flag: u32,
    num_unit_in_ticks: u32,
    time_scale: u32,
    reserved: [u32; 12],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct H264Config {
    /// enableTemporalSVC..reservedBitFields (see header bitfield order).
    bitfields: u32,
    level: u32,
    idr_period: u32,
    separate_colour_plane_flag: u32,
    disable_deblocking_filter_idc: u32,
    num_temporal_layers: u32,
    sps_id: u32,
    pps_id: u32,
    adaptive_transform_mode: u32,
    fmo_mode: u32,
    bdirect_mode: u32,
    entropy_coding_mode: u32,
    stereo_mode: u32,
    intra_refresh_period: u32,
    intra_refresh_cnt: u32,
    max_num_ref_frames: u32,
    slice_mode: u32,
    slice_mode_data: u32,
    h264_vui_parameters: VuiParameters,
    ltr_num_frames: u32,
    ltr_trust_mode: u32,
    chroma_format_idc: u32,
    max_temporal_layers: u32,
    use_bframes_as_ref: u32,
    num_ref_l0: u32,
    num_ref_l1: u32,
    output_bit_depth: u32,
    input_bit_depth: u32,
    reserved1: [u32; 265],
    reserved2: [usize; 64],
}

/// NV_ENC_CONFIG_HEVC (n12.2.72.0): one bitfield word, then the fields the
/// encoder pins, the VUI block, and the trailing reserved arrays. Offsets are
/// asserted against the C header layout in the tests below.
#[repr(C)]
#[derive(Clone, Copy)]
struct HevcConfig {
    level: u32,
    tier: u32,
    min_cu_size: u32,
    max_cu_size: u32,
    /// useConstrainedIntraPred..reserved bitfield word.
    bitfields: u32,
    idr_period: u32,
    intra_refresh_period: u32,
    intra_refresh_cnt: u32,
    max_num_ref_frames_in_dpb: u32,
    ltr_num_frames: u32,
    vps_id: u32,
    sps_id: u32,
    pps_id: u32,
    slice_mode: u32,
    slice_mode_data: u32,
    max_temporal_layers_minus1: u32,
    hevc_vui_parameters: VuiParameters,
    ltr_trust_mode: u32,
    use_bframes_as_ref: u32,
    num_ref_l0: u32,
    num_ref_l1: u32,
    tf_level: u32,
    disable_deblocking_filter_idc: u32,
    output_bit_depth: u32,
    input_bit_depth: u32,
    reserved1: [u32; 210],
    reserved2: [usize; 64],
}

/// NV_ENC_CODEC_CONFIG union. The H.264 member is the largest, so it alone
/// fixes the `NV_ENC_CONFIG` size; the HEVC member overlays its first 1560
/// bytes exactly as in C.
#[repr(C)]
#[derive(Clone, Copy)]
union CodecConfig {
    h264_config: H264Config,
    hevc_config: HevcConfig,
}

/// `NV_ENC_RECONFIGURE_PARAMS`: the initialization parameters again, with
/// `forceIDR`/`resetEncoder` both zero so a rate change keeps the reference chain.
#[repr(C)]
struct ReconfigureParams {
    version: u32,
    reserved: u32,
    re_init_encode_params: InitializeParams,
    force_idr: u32,
    reset_encoder: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct EncodeConfig {
    version: u32,
    profile_guid: Guid,
    gop_length: u32,
    frame_interval_p: i32,
    monochrome_encoding: u32,
    frame_field_mode: u32,
    mv_precision: u32,
    rc_params: RcParams,
    encode_codec_config: CodecConfig,
    reserved: [u32; 278],
    reserved2: [usize; 64],
}

#[repr(C)]
struct PresetConfig {
    version: u32,
    reserved: u32,
    preset_cfg: EncodeConfig,
    reserved1: [u32; 256],
    reserved2: [usize; 64],
}

impl PresetConfig {
    fn zeroed() -> Box<Self> {
        // SAFETY: plain-old-data; the driver overwrites the contents.
        unsafe { Box::new(std::mem::zeroed()) }
    }
}

/// NVENC_EXTERNAL_ME_HINT_COUNTS_PER_BLOCKTYPE (all-zero: no external ME).
#[repr(C)]
#[derive(Clone, Copy)]
struct MeHintCountsPerBlock {
    bitfields: u32,
    reserved1: [u32; 3],
}

impl MeHintCountsPerBlock {
    const ZERO: MeHintCountsPerBlock = MeHintCountsPerBlock {
        bitfields: 0,
        reserved1: [0; 3],
    };
}

#[repr(C)]
#[derive(Clone, Copy)]
struct InitializeParams {
    version: u32,
    encode_guid: Guid,
    preset_guid: Guid,
    encode_width: u32,
    encode_height: u32,
    dar_width: u32,
    dar_height: u32,
    frame_rate_num: u32,
    frame_rate_den: u32,
    enable_encode_async: u32,
    enable_ptd: u32,
    /// reportSliceOffsets..reservedBitFields, all zero (sync, no subframe).
    bitfields: u32,
    priv_data_size: u32,
    reserved: u32,
    priv_data: *mut c_void,
    encode_config: *mut EncodeConfig,
    max_encode_width: u32,
    max_encode_height: u32,
    max_me_hint_counts_per_block: [MeHintCountsPerBlock; 2],
    tuning_info: i32,
    buffer_format: i32,
    num_state_buffers: u32,
    output_stats_level: u32,
    reserved1: [u32; 284],
    reserved2: [usize; 64],
}

#[repr(C)]
struct CreateBitstreamBuffer {
    version: u32,
    size: u32,
    memory_heap: u32,
    reserved: u32,
    bitstream_buffer: usize,
    bitstream_buffer_ptr: *mut c_void,
    reserved1: [u32; 58],
    reserved2: [usize; 64],
}

#[repr(C)]
struct PicParams {
    version: u32,
    input_width: u32,
    input_height: u32,
    input_pitch: u32,
    encode_pic_flags: u32,
    frame_idx: u32,
    input_time_stamp: u64,
    input_duration: u64,
    input_buffer: *mut c_void,
    output_bitstream: *mut c_void,
    completion_event: *mut c_void,
    buffer_fmt: u32,
    picture_struct: u32,
    picture_type: u32,
    /// NV_ENC_CODEC_PIC_PARAMS union (1544 bytes, align 8); zeroed because
    /// enablePTD decides the picture type and no codec-level picture params
    /// are passed. The size must match the C union so the fields after it
    /// land on the header's offsets.
    codec_pic_params: [u64; 193],
    me_hint_counts_per_block: [MeHintCountsPerBlock; 2],
    me_external_hints: *mut c_void,
    reserved2: [u32; 7],
    reserved5: [usize; 2],
    qp_delta_map: *mut i8,
    qp_delta_map_size: u32,
    reserved_bit_fields: u32,
    me_hint_ref_pic_dist: [u16; 2],
    reserved4: u32,
    alpha_buffer: *mut c_void,
    me_external_sb_hints: *mut c_void,
    me_sb_hints_count: u32,
    state_buffer_idx: u32,
    output_recon_buffer: *mut c_void,
    reserved3: [u32; 284],
    reserved6: [usize; 57],
}

#[repr(C)]
struct LockBitstream {
    version: u32,
    /// doNotWait:1 (0 = wait for completion), ltrFrame:1, getRCStats:1.
    bitfields: u32,
    output_bitstream: *mut c_void,
    slice_offsets: *mut u32,
    frame_idx: u32,
    hw_encode_status: u32,
    num_slices: u32,
    bitstream_size_in_bytes: u32,
    output_time_stamp: u64,
    output_duration: u64,
    bitstream_buffer_ptr: *mut c_void,
    picture_type: u32,
    picture_struct: u32,
    frame_avg_qp: u32,
    frame_satd: u32,
    ltr_frame_idx: u32,
    ltr_frame_bitmap: u32,
    temporal_id: u32,
    intra_mb_count: u32,
    inter_mb_count: u32,
    average_mv_x: i32,
    average_mv_y: i32,
    alpha_layer_size_in_bytes: u32,
    output_stats_ptr_size: u32,
    reserved: u32,
    output_stats_ptr: *mut c_void,
    frame_idx_display: u32,
    reserved1: [u32; 219],
    reserved2: [usize; 63],
    reserved_internal: [u32; 8],
}

/// NV_ENC_CREATE_INPUT_BUFFER, interface version 2 (n12.2.72.0 layout).
#[repr(C)]
struct CreateInputBuffer {
    version: u32,
    width: u32,
    height: u32,
    memory_heap: u32,
    buffer_fmt: u32,
    reserved: u32,
    input_buffer: usize,
    p_sys_mem_buffer: *mut c_void,
    reserved1: [u32; 58],
    reserved2: [usize; 63],
}

/// NV_ENC_LOCK_INPUT_BUFFER.
#[repr(C)]
struct LockInputBuffer {
    version: u32,
    /// doNotWait:1 (0 = wait).
    bitfields: u32,
    input_buffer: usize,
    buffer_data_ptr: *mut c_void,
    pitch: u32,
    reserved1: [u32; 251],
    reserved2: [usize; 64],
}

// ---------------------------------------------------------------------------
// CUDA driver API subset (libcuda.so.1)
// ---------------------------------------------------------------------------

type CuResult = i32;

struct CudaApi {
    _lib: Library,
    init: unsafe extern "C" fn(u32) -> CuResult,
    device_get: unsafe extern "C" fn(*mut i32, i32) -> CuResult,
    ctx_create: unsafe extern "C" fn(*mut *mut c_void, u32, i32) -> CuResult,
    ctx_destroy: unsafe extern "C" fn(*mut c_void) -> CuResult,
}

impl CudaApi {
    fn load() -> Result<Self, String> {
        let lib = load_first_library(CUDA_LIBRARY_CANDIDATES, "libcuda (CUDA driver)")?;
        // SAFETY: each symbol is looked up once at load time and stored in
        // this struct; the library outlives every call through it.
        unsafe {
            let api = Self {
                init: symbol(&lib, b"cuInit")?,
                device_get: symbol(&lib, b"cuDeviceGet")?,
                ctx_create: symbol(&lib, b"cuCtxCreate")?,
                ctx_destroy: symbol(&lib, b"cuCtxDestroy")?,
                _lib: lib,
            };
            Ok(api)
        }
    }

    fn check(&self, result: CuResult, call: &str) -> Result<(), String> {
        if result == CUDA_SUCCESS {
            return Ok(());
        }
        Err(format!("CUDA {call} failed with CUresult {result}"))
    }
}

unsafe fn symbol<T: Copy>(lib: &Library, name: &[u8]) -> Result<T, String> {
    lib.get::<T>(name).map(|symbol| *symbol).map_err(|error| {
        format!(
            "symbol {:?} unavailable: {error}",
            String::from_utf8_lossy(name)
        )
    })
}

// ---------------------------------------------------------------------------
// Encoder
// ---------------------------------------------------------------------------

/// Names for the NVENC status codes whose order is verified against the
/// header enum; anything beyond falls back to the numeric value.
fn status_name(status: NvencStatus) -> String {
    let name = match status {
        0 => "NV_ENC_SUCCESS",
        1 => "NV_ENC_ERR_NO_ENCODE_DEVICE",
        2 => "NV_ENC_ERR_UNSUPPORTED_DEVICE",
        3 => "NV_ENC_ERR_INVALID_ENCODERDEVICE",
        4 => "NV_ENC_ERR_INVALID_DEVICE",
        _ => return format!("NVENC status {status}"),
    };
    name.to_string()
}

/// Resources created so far inside `NvencEncoder::new`. On a mid-init failure
/// every non-zero entry is released in reverse dependency order (the same
/// sequence as the encoder's Drop) so a failed hardware probe on an
/// NVENC-less machine leaves nothing behind.
struct Pending {
    encoder: *mut c_void,
    input_buffer: usize,
    pitch: u32,
    bitstream_buffer: usize,
}

impl Pending {
    fn abort(&mut self, fns: &NvencFns) {
        // SAFETY: same teardown order as NvencEncoder::teardown (bitstream →
        // input buffer → encoder); each step is best-effort so one failure
        // cannot skip the rest.
        unsafe {
            if self.bitstream_buffer != 0 {
                let _ = (fns.destroy_bitstream_buffer)(
                    self.encoder,
                    self.bitstream_buffer as *mut c_void,
                );
                self.bitstream_buffer = 0;
            }
            if self.input_buffer != 0 {
                let _ = (fns.destroy_input_buffer)(self.encoder, self.input_buffer);
                self.input_buffer = 0;
            }
            if !self.encoder.is_null() {
                let _ = (fns.destroy_encoder)(self.encoder);
                self.encoder = std::ptr::null_mut();
            }
        }
    }
}

/// Loads the NVENC function table from libnvidia-encode and extracts the
/// pointers this encoder calls. The table itself is dropped here; the driver
/// does not retain pointers into it.
fn create_api_function_list() -> Result<(NvencFns, Library), String> {
    let lib = load_first_library(
        ENCODE_LIBRARY_CANDIDATES,
        "libnvidia-encode (NVENC runtime)",
    )?;
    // SAFETY: NvEncodeAPICreateInstance is the documented entry point; it
    // fills the zeroed table with the driver's function pointers.
    unsafe {
        let create_instance: unsafe extern "C" fn(*mut EncodeApiFunctionList) -> NvencStatus =
            symbol(&lib, b"NvEncodeAPICreateInstance")?;
        let mut list = EncodeApiFunctionList::zeroed();
        list.version = NV_ENCODE_API_FUNCTION_LIST_VER;
        let status = create_instance(&mut *list);
        if status != 0 {
            return Err(format!(
                "NvEncodeAPICreateInstance failed: {}",
                status_name(status)
            ));
        }
        let fns = NvencFns {
            open_encode_session_ex: list
                .nv_enc_open_encode_session_ex
                .ok_or("driver did not provide nvEncOpenEncodeSessionEx")?,
            get_encode_preset_config_ex: list
                .nv_enc_get_encode_preset_config_ex
                .ok_or("driver did not provide nvEncGetEncodePresetConfigEx")?,
            initialize_encoder: list
                .nv_enc_initialize_encoder
                .ok_or("driver did not provide nvEncInitializeEncoder")?,
            create_bitstream_buffer: list
                .nv_enc_create_bitstream_buffer
                .ok_or("driver did not provide nvEncCreateBitstreamBuffer")?,
            destroy_bitstream_buffer: list
                .nv_enc_destroy_bitstream_buffer
                .ok_or("driver did not provide nvEncDestroyBitstreamBuffer")?,
            create_input_buffer: list
                .nv_enc_create_input_buffer
                .ok_or("driver did not provide nvEncCreateInputBuffer")?,
            destroy_input_buffer: list
                .nv_enc_destroy_input_buffer
                .ok_or("driver did not provide nvEncDestroyInputBuffer")?,
            lock_input_buffer: list
                .nv_enc_lock_input_buffer
                .ok_or("driver did not provide nvEncLockInputBuffer")?,
            unlock_input_buffer: list
                .nv_enc_unlock_input_buffer
                .ok_or("driver did not provide nvEncUnlockInputBuffer")?,
            encode_picture: list
                .nv_enc_encode_picture
                .ok_or("driver did not provide nvEncEncodePicture")?,
            lock_bitstream: list
                .nv_enc_lock_bitstream
                .ok_or("driver did not provide nvEncLockBitstream")?,
            unlock_bitstream: list
                .nv_enc_unlock_bitstream
                .ok_or("driver did not provide nvEncUnlockBitstream")?,
            destroy_encoder: list
                .nv_enc_destroy_encoder
                .ok_or("driver did not provide nvEncDestroyEncoder")?,
            reconfigure_encoder: list
                .nv_enc_reconfigure_encoder
                .ok_or("driver did not provide nvEncReconfigureEncoder")?,
            get_last_error_string: list
                .nv_enc_get_last_error_string
                .ok_or("driver did not provide nvEncGetLastErrorString")?,
        };
        Ok((fns, lib))
    }
}

/// Session-shaping choices the host makes per stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NvencOptions {
    pub codec: crate::wire::VideoCodec,
    /// Cyclic intra refresh: every picture carries a band of intra
    /// macroblocks so a lost picture heals within one refresh period instead
    /// of a full IDR burst. The viewer keeps decoding through the gap.
    pub intra_refresh: bool,
    /// H.264 High profile with CABAC instead of Baseline with CAVLC.
    pub h264_cabac: bool,
    /// Lower bound on the intra (IDR) QP. NVENC's HEVC rate control leaves
    /// an IDR unconstrained otherwise — measured 0.9 MB (70 frame budgets) at
    /// a 6 Mbps 1080p60 target on an RTX 40 — which is exactly the burst that
    /// collapses a lossy link. QP 28 brings it to about eight frame budgets.
    pub min_intra_qp: Option<u32>,
    /// VBV size in frame budgets. H.264 holds its target with one frame;
    /// HEVC overshoots by half on detailed content unless it gets two.
    pub vbv_frames: u32,
}

pub(crate) struct NvencEncoder {
    cuda: CudaApi,
    _encode_lib: Library,
    fns: NvencFns,
    encoder: *mut c_void,
    cuda_context: *mut c_void,
    /// Driver-owned NV12 input surface handle (classic sysmem path).
    input_buffer: usize,
    /// The driver's NV12 surface pitch, returned by the first input lock.
    pitch: u32,
    bitstream_buffer: usize,
    width: u32,
    height: u32,
    fps: u32,
    bitrate: u32,
    options: NvencOptions,
    /// Copies of the initialized parameters; `set_bitrate` re-sends them with
    /// new rate-control fields. The config pointer is null in the copy.
    init_params: InitializeParams,
    config: EncodeConfig,
    force_idr: bool,
    frame_index: u64,
    meta: EncoderMeta,
}

// SAFETY: every field is used exclusively from the capture thread that owns
// the encoder (mirrors the OpenH264Encoder arrangement); the CUDA context and
// NVENC session are thread-bound, and the resources move together.
unsafe impl Send for NvencEncoder {}

impl NvencEncoder {
    /// H.264 session (the original contract).
    #[cfg(test)]
    pub(crate) fn new(width: u32, height: u32, fps: u32, bitrate: u32) -> Result<Self, String> {
        Self::with_options(
            width,
            height,
            fps,
            bitrate,
            NvencOptions {
                codec: crate::wire::VideoCodec::H264,
                intra_refresh: false,
                h264_cabac: false,
                min_intra_qp: None,
                vbv_frames: 1,
            },
        )
    }

    /// `width`/`height` are the encode dimensions (must be even, matching the
    /// even-dimension rule the other encoders apply).
    pub(crate) fn with_options(
        width: u32,
        height: u32,
        fps: u32,
        bitrate: u32,
        options: NvencOptions,
    ) -> Result<Self, String> {
        if width == 0 || height == 0 || !width.is_multiple_of(2) || !height.is_multiple_of(2) {
            return Err(format!(
                "encoder dimensions must be even and nonzero: {width}x{height}"
            ));
        }
        if fps == 0 {
            return Err("encoder fps must be positive".into());
        }
        let cuda = CudaApi::load()?;
        cuda.check(unsafe { (cuda.init)(0) }, "cuInit")?;
        let mut device = 0i32;
        cuda.check(unsafe { (cuda.device_get)(&mut device, 0) }, "cuDeviceGet")?;
        let mut cuda_context: *mut c_void = std::ptr::null_mut();
        // Creating the context leaves it current on this thread; every later
        // NVENC call below happens on the same capture thread.
        cuda.check(
            unsafe { (cuda.ctx_create)(&mut cuda_context, 0, device) },
            "cuCtxCreate",
        )?;

        let (fns, encode_lib) = match create_api_function_list() {
            Ok(pair) => pair,
            Err(error) => {
                // The context exists by now; do not leak it on this exit path
                // (Auto selection retries as software right after).
                let _ = unsafe { (cuda.ctx_destroy)(cuda_context) };
                return Err(error);
            }
        };

        // Session open → preset config → overrides → initialize, each stage
        // descriptive so Auto selection can fall back with a real reason.
        let mut session_params = Box::new(OpenEncodeSessionExParams {
            version: NV_ENC_OPEN_ENCODE_SESSION_EX_PARAMS_VER,
            device_type: NV_ENC_DEVICE_TYPE_CUDA,
            device: cuda_context,
            reserved: std::ptr::null_mut(),
            api_version: NVENCAPI_VERSION,
            reserved1: [0; 253],
            reserved2: [0; 64],
        });
        let mut pending = Pending {
            encoder: std::ptr::null_mut(),
            input_buffer: 0,
            pitch: 0,
            bitstream_buffer: 0,
        };
        let outcome = (|| {
            fns.check(
                pending.encoder,
                unsafe { (fns.open_encode_session_ex)(&mut *session_params, &mut pending.encoder) },
                "nvEncOpenEncodeSessionEx",
            )?;

            let mut preset = PresetConfig::zeroed();
            preset.version = NV_ENC_PRESET_CONFIG_VER;
            // The driver validates the nested config's version on input too.
            preset.preset_cfg.version = NV_ENC_CONFIG_VER;
            let (codec_guid, profile_guid) = match options.codec {
                crate::wire::VideoCodec::H264 if options.h264_cabac => {
                    (NV_ENC_CODEC_H264_GUID, NV_ENC_H264_PROFILE_HIGH_GUID)
                }
                crate::wire::VideoCodec::H264 => {
                    (NV_ENC_CODEC_H264_GUID, NV_ENC_H264_PROFILE_BASELINE_GUID)
                }
                crate::wire::VideoCodec::Hevc => {
                    (NV_ENC_CODEC_HEVC_GUID, NV_ENC_HEVC_PROFILE_MAIN_GUID)
                }
            };
            fns.check(
                pending.encoder,
                unsafe {
                    (fns.get_encode_preset_config_ex)(
                        pending.encoder,
                        codec_guid,
                        NV_ENC_PRESET_P4_GUID,
                        NV_ENC_TUNING_INFO_ULTRA_LOW_LATENCY,
                        &mut *preset,
                    )
                },
                "nvEncGetEncodePresetConfigEx",
            )?;

            // Start from the preset's tuned config, then pin the session
            // contract: no B-frames, no automatic IDR, parameter sets in
            // every IDR, CBR with a one-frame VBV for the lowest possible
            // latency. H.264 is Baseline + CAVLC (the openh264 contract) or
            // High + CABAC.
            let mut config = preset.preset_cfg;
            config.profile_guid = profile_guid;
            config.gop_length = NVENC_INFINITE_GOPLENGTH;
            config.frame_interval_p = 1;
            let vbv_per_frame = (bitrate / fps).max(1);
            let vbv_size = vbv_per_frame * options.vbv_frames.max(1);
            config.rc_params.rate_control_mode = NV_ENC_PARAMS_RC_CBR;
            config.rc_params.average_bit_rate = bitrate;
            config.rc_params.max_bit_rate = bitrate;
            config.rc_params.vbv_buffer_size = vbv_size;
            config.rc_params.vbv_initial_delay = vbv_per_frame;
            if let Some(min_intra_qp) = options.min_intra_qp {
                config.rc_params.bitfields |= NV_ENC_RC_ENABLE_MIN_QP_BIT;
                config.rc_params.min_qp = Qp {
                    qp_inter_p: 0,
                    qp_inter_b: 0,
                    qp_intra: min_intra_qp,
                };
            }
            // Cyclic refresh: one full picture per second, spread over every
            // frame of the period so the intra cost is flat under CBR.
            let (refresh_period, refresh_cnt) = (fps, fps - 1);
            // SAFETY: the union is a copy of the driver's preset config; only
            // the selected codec member is read or written.
            unsafe {
                match options.codec {
                    crate::wire::VideoCodec::H264 => {
                        let h264 = &mut config.encode_codec_config.h264_config;
                        h264.bitfields |= NV_ENC_CONFIG_H264_REPEAT_SPSPPS_BIT;
                        h264.entropy_coding_mode = if options.h264_cabac {
                            NV_ENC_H264_ENTROPY_CODING_MODE_CABAC
                        } else {
                            NV_ENC_H264_ENTROPY_CODING_MODE_CAVLC
                        };
                        h264.idr_period = NVENC_INFINITE_GOPLENGTH;
                        if options.intra_refresh {
                            h264.bitfields |= NV_ENC_CONFIG_H264_ENABLE_INTRA_REFRESH_BIT;
                            h264.intra_refresh_period = refresh_period;
                            h264.intra_refresh_cnt = refresh_cnt;
                        }
                    }
                    crate::wire::VideoCodec::Hevc => {
                        let hevc = &mut config.encode_codec_config.hevc_config;
                        hevc.bitfields |= NV_ENC_CONFIG_HEVC_REPEAT_SPSPPS_BIT
                            | NV_ENC_CONFIG_HEVC_CHROMA_FORMAT_IDC_420;
                        hevc.idr_period = NVENC_INFINITE_GOPLENGTH;
                        if options.intra_refresh {
                            hevc.bitfields |= NV_ENC_CONFIG_HEVC_ENABLE_INTRA_REFRESH_BIT;
                            hevc.intra_refresh_period = refresh_period;
                            hevc.intra_refresh_cnt = refresh_cnt;
                        }
                    }
                }
            }

            let mut init = InitializeParams {
                version: NV_ENC_INITIALIZE_PARAMS_VER,
                encode_guid: codec_guid,
                preset_guid: NV_ENC_PRESET_P4_GUID,
                encode_width: width,
                encode_height: height,
                dar_width: width,
                dar_height: height,
                frame_rate_num: fps,
                frame_rate_den: 1,
                enable_encode_async: 0,
                enable_ptd: 1,
                bitfields: 0,
                priv_data_size: 0,
                reserved: 0,
                priv_data: std::ptr::null_mut(),
                encode_config: &mut config,
                max_encode_width: 0,
                max_encode_height: 0,
                max_me_hint_counts_per_block: [MeHintCountsPerBlock::ZERO; 2],
                tuning_info: NV_ENC_TUNING_INFO_ULTRA_LOW_LATENCY,
                buffer_format: 0,
                num_state_buffers: 0,
                output_stats_level: 0,
                reserved1: [0; 284],
                reserved2: [0; 64],
            };
            fns.check(
                pending.encoder,
                unsafe { (fns.initialize_encoder)(pending.encoder, &mut init) },
                "nvEncInitializeEncoder",
            )?;

            let mut input = CreateInputBuffer {
                version: NV_ENC_CREATE_INPUT_BUFFER_VER,
                width,
                height,
                memory_heap: 0,
                buffer_fmt: NV_ENC_BUFFER_FORMAT_NV12,
                reserved: 0,
                input_buffer: 0,
                p_sys_mem_buffer: std::ptr::null_mut(),
                reserved1: [0; 58],
                reserved2: [0; 63],
            };
            fns.check(
                pending.encoder,
                unsafe { (fns.create_input_buffer)(pending.encoder, &mut input) },
                "nvEncCreateInputBuffer",
            )?;
            pending.input_buffer = input.input_buffer;

            // The lock reports the surface pitch the encode call must repeat.
            let mut first_lock = LockInputBuffer {
                version: NV_ENC_LOCK_INPUT_BUFFER_VER,
                bitfields: 0,
                input_buffer: input.input_buffer,
                buffer_data_ptr: std::ptr::null_mut(),
                pitch: 0,
                reserved1: [0; 251],
                reserved2: [0; 64],
            };
            fns.check(
                pending.encoder,
                unsafe { (fns.lock_input_buffer)(pending.encoder, &mut first_lock) },
                "nvEncLockInputBuffer",
            )?;
            pending.pitch = first_lock.pitch;
            fns.check(
                pending.encoder,
                unsafe { (fns.unlock_input_buffer)(pending.encoder, input.input_buffer) },
                "nvEncUnlockInputBuffer",
            )?;

            let mut bitstream = CreateBitstreamBuffer {
                version: NV_ENC_CREATE_BITSTREAM_BUFFER_VER,
                size: 0,
                memory_heap: 0,
                reserved: 0,
                bitstream_buffer: 0,
                bitstream_buffer_ptr: std::ptr::null_mut(),
                reserved1: [0; 58],
                reserved2: [0; 64],
            };
            fns.check(
                pending.encoder,
                unsafe { (fns.create_bitstream_buffer)(pending.encoder, &mut bitstream) },
                "nvEncCreateBitstreamBuffer",
            )?;
            pending.bitstream_buffer = bitstream.bitstream_buffer;

            // The copy outlives `config`; reconfigure re-arms the pointer.
            init.encode_config = std::ptr::null_mut();
            Ok((config, init))
        })();

        let (config, init_params) = match outcome {
            Ok(parts) => parts,
            Err(error) => {
                // Any stage after the session open may have left GPU or NVENC
                // resources behind; release what was created before surfacing
                // the failure (the Auto selection path falls back from here).
                pending.abort(&fns);
                let _ = unsafe { (cuda.ctx_destroy)(cuda_context) };
                return Err(error);
            }
        };

        let meta = EncoderMeta {
            mode: "nvenc",
            id: match options.codec {
                crate::wire::VideoCodec::H264 => "nvenc",
                crate::wire::VideoCodec::Hevc => "nvenc-hevc",
            },
            hardware: true,
            preset: "p4-ultraLowLatency",
            profile: match (options.codec, options.h264_cabac) {
                (crate::wire::VideoCodec::H264, false) => "baseline",
                (crate::wire::VideoCodec::H264, true) => "high",
                (crate::wire::VideoCodec::Hevc, _) => "main",
            },
            codec: options.codec,
            intra_refresh: options.intra_refresh,
        };
        Ok(Self {
            cuda,
            _encode_lib: encode_lib,
            fns,
            encoder: pending.encoder,
            cuda_context,
            input_buffer: pending.input_buffer,
            pitch: pending.pitch,
            bitstream_buffer: pending.bitstream_buffer,
            width,
            height,
            fps,
            bitrate,
            options,
            init_params,
            config,
            force_idr: false,
            frame_index: 0,
            meta,
        })
    }

    fn check(&self, status: NvencStatus, call: &str) -> Result<(), String> {
        self.fns.check(self.encoder, status, call)
    }

    fn teardown(&mut self) {
        // SAFETY: each call tears down a resource created in new(); the order
        // is the documented one (bitstream buffer → input buffer → encoder →
        // context), and every step is best-effort so one failure cannot skip
        // the rest.
        unsafe {
            if self.bitstream_buffer != 0 {
                let _ = (self.fns.destroy_bitstream_buffer)(
                    self.encoder,
                    self.bitstream_buffer as *mut c_void,
                );
                self.bitstream_buffer = 0;
            }
            if self.input_buffer != 0 {
                let _ = (self.fns.destroy_input_buffer)(self.encoder, self.input_buffer);
                self.input_buffer = 0;
            }
            if !self.encoder.is_null() {
                let _ = (self.fns.destroy_encoder)(self.encoder);
                self.encoder = std::ptr::null_mut();
            }
            if !self.cuda_context.is_null() {
                let _ = (self.cuda.ctx_destroy)(self.cuda_context);
                self.cuda_context = std::ptr::null_mut();
            }
        }
    }
}

impl VideoEncoder for NvencEncoder {
    fn encode(&mut self, source: &BgraFrame) -> Result<EncodedAu, String> {
        // Convert into the driver-owned NV12 surface, then hand the handle to
        // the encoder. The lock returns CPU access to the surface; the pitch
        // it reported at creation is the one the encode call must repeat.
        let mut input_lock = LockInputBuffer {
            version: NV_ENC_LOCK_INPUT_BUFFER_VER,
            bitfields: 0, // doNotWait = 0: wait until the surface is free.
            input_buffer: self.input_buffer,
            buffer_data_ptr: std::ptr::null_mut(),
            pitch: 0,
            reserved1: [0; 251],
            reserved2: [0; 64],
        };
        self.check(
            unsafe { (self.fns.lock_input_buffer)(self.encoder, &mut input_lock) },
            "nvEncLockInputBuffer",
        )?;
        let nv12_len = (self.pitch * self.height * 3 / 2) as usize;
        // SAFETY: the driver reports `pitch * height * 3 / 2` writable bytes
        // through bufferDataPtr until the matching unlock below.
        let host =
            unsafe { slice::from_raw_parts_mut(input_lock.buffer_data_ptr as *mut u8, nv12_len) };
        convert::bgra_to_nv12(host, self.pitch, self.width, self.height, source);
        self.check(
            unsafe { (self.fns.unlock_input_buffer)(self.encoder, self.input_buffer) },
            "nvEncUnlockInputBuffer",
        )?;

        let flags = if self.force_idr {
            self.force_idr = false;
            NV_ENC_PIC_FLAG_FORCEIDR | NV_ENC_PIC_FLAG_OUTPUT_SPSPPS
        } else {
            0
        };
        let mut pic = PicParams {
            version: NV_ENC_PIC_PARAMS_VER,
            input_width: self.width,
            input_height: self.height,
            input_pitch: self.pitch,
            encode_pic_flags: flags,
            frame_idx: self.frame_index as u32,
            // 10 MHz ticks keep timestamps monotonic and compressible.
            input_time_stamp: self.frame_index * 10_000_000 / u64::from(self.fps),
            input_duration: 0,
            input_buffer: self.input_buffer as *mut c_void,
            output_bitstream: self.bitstream_buffer as *mut c_void,
            completion_event: std::ptr::null_mut(),
            buffer_fmt: NV_ENC_BUFFER_FORMAT_NV12,
            picture_struct: NV_ENC_PIC_STRUCT_FRAME,
            picture_type: 0,
            codec_pic_params: [0; 193],
            me_hint_counts_per_block: [MeHintCountsPerBlock::ZERO; 2],
            me_external_hints: std::ptr::null_mut(),
            reserved2: [0; 7],
            reserved5: [0; 2],
            qp_delta_map: std::ptr::null_mut(),
            qp_delta_map_size: 0,
            reserved_bit_fields: 0,
            me_hint_ref_pic_dist: [0; 2],
            reserved4: 0,
            alpha_buffer: std::ptr::null_mut(),
            me_external_sb_hints: std::ptr::null_mut(),
            me_sb_hints_count: 0,
            state_buffer_idx: 0,
            output_recon_buffer: std::ptr::null_mut(),
            reserved3: [0; 284],
            reserved6: [0; 57],
        };
        self.check(
            unsafe { (self.fns.encode_picture)(self.encoder, &mut pic) },
            "nvEncEncodePicture",
        )?;

        let mut lock = LockBitstream {
            version: NV_ENC_LOCK_BITSTREAM_VER,
            bitfields: 0, // doNotWait = 0: block until the AU is ready.
            output_bitstream: self.bitstream_buffer as *mut c_void,
            slice_offsets: std::ptr::null_mut(),
            frame_idx: 0,
            hw_encode_status: 0,
            num_slices: 0,
            bitstream_size_in_bytes: 0,
            output_time_stamp: 0,
            output_duration: 0,
            bitstream_buffer_ptr: std::ptr::null_mut(),
            picture_type: 0,
            picture_struct: 0,
            frame_avg_qp: 0,
            frame_satd: 0,
            ltr_frame_idx: 0,
            ltr_frame_bitmap: 0,
            temporal_id: 0,
            intra_mb_count: 0,
            inter_mb_count: 0,
            average_mv_x: 0,
            average_mv_y: 0,
            alpha_layer_size_in_bytes: 0,
            output_stats_ptr_size: 0,
            reserved: 0,
            output_stats_ptr: std::ptr::null_mut(),
            frame_idx_display: 0,
            reserved1: [0; 219],
            reserved2: [0; 63],
            reserved_internal: [0; 8],
        };
        self.check(
            unsafe { (self.fns.lock_bitstream)(self.encoder, &mut lock) },
            "nvEncLockBitstream",
        )?;
        // NOTE: `hwEncodeStatus` is deliberately not checked here. In sync
        // mode driver 615.78.08 fills it with an internal (non-NVENCSTATUS)
        // value even for successful encodes — a byte-exact client identical
        // to this one produces a valid Annex-B AU with hwEncodeStatus = 2.
        // The call return status plus the reported size are the contract.
        // SAFETY: the driver reports `bitstreamSizeInBytes` valid bytes inside
        // its own bitstream buffer, valid until the matching unlock below.
        let data = unsafe {
            slice::from_raw_parts(
                lock.bitstream_buffer_ptr as *const u8,
                lock.bitstream_size_in_bytes as usize,
            )
        }
        .to_vec();
        // The wire's keyframe/CFG gate and the viewer's recovery gate both
        // test the bitstream for a random-access NAL, so the AU is classified
        // the same way here. A forced picture that is not an IDR is reported
        // as an ordinary frame and the caller re-arms the request.
        let keyframe = self.options.codec.random_access(&data);
        self.check(
            unsafe {
                (self.fns.unlock_bitstream)(self.encoder, self.bitstream_buffer as *mut c_void)
            },
            "nvEncUnlockBitstream",
        )?;
        self.frame_index += 1;
        Ok(EncodedAu { data, keyframe })
    }

    fn force_keyframe(&mut self) -> Result<(), String> {
        self.force_idr = true;
        Ok(())
    }

    fn set_bitrate(&mut self, bitrate: u32) -> Result<(), String> {
        if bitrate == self.bitrate {
            return Ok(());
        }
        let mut config = self.config;
        let vbv_per_frame = (bitrate / self.fps).max(1);
        config.rc_params.average_bit_rate = bitrate;
        config.rc_params.max_bit_rate = bitrate;
        config.rc_params.vbv_buffer_size = vbv_per_frame * self.options.vbv_frames.max(1);
        config.rc_params.vbv_initial_delay = vbv_per_frame;
        let mut init = self.init_params;
        init.encode_config = &mut config;
        let mut reconfigure = ReconfigureParams {
            version: NV_ENC_RECONFIGURE_PARAMS_VER,
            reserved: 0,
            re_init_encode_params: init,
            force_idr: 0,
            reset_encoder: 0,
        };
        self.check(
            unsafe { (self.fns.reconfigure_encoder)(self.encoder, &mut reconfigure) },
            "nvEncReconfigureEncoder",
        )?;
        self.config = config;
        self.bitrate = bitrate;
        Ok(())
    }

    fn meta(&self) -> EncoderMeta {
        self.meta
    }
}

impl Drop for NvencEncoder {
    fn drop(&mut self) {
        self.teardown();
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// ABI guard: these sizes were measured from C programs that include the
    /// ffnvcodec n12.2.72.0 `nvEncodeAPI.h` (sizeof, x86-64). A drift here
    /// means the hand-copied struct layouts no longer match the driver's —
    /// fix the Rust struct, never the constant.
    #[test]
    fn abi_struct_sizes_match_ffnvcodec_12_2() {
        for (actual, expected) in [
            (std::mem::offset_of!(HevcConfig, level), 0),
            (std::mem::offset_of!(HevcConfig, max_cu_size), 12),
            (std::mem::offset_of!(HevcConfig, bitfields), 16),
            (std::mem::offset_of!(HevcConfig, idr_period), 20),
            (std::mem::offset_of!(HevcConfig, intra_refresh_period), 24),
            (std::mem::offset_of!(HevcConfig, intra_refresh_cnt), 28),
            (
                std::mem::offset_of!(HevcConfig, max_num_ref_frames_in_dpb),
                32,
            ),
            (std::mem::offset_of!(HevcConfig, slice_mode_data), 56),
            (
                std::mem::offset_of!(HevcConfig, max_temporal_layers_minus1),
                60,
            ),
            (std::mem::offset_of!(HevcConfig, hevc_vui_parameters), 64),
            (std::mem::offset_of!(HevcConfig, ltr_trust_mode), 176),
            (std::mem::offset_of!(HevcConfig, num_ref_l0), 184),
            (std::mem::offset_of!(HevcConfig, input_bit_depth), 204),
            (std::mem::offset_of!(HevcConfig, reserved1), 208),
            (std::mem::offset_of!(HevcConfig, reserved2), 1048),
            (std::mem::offset_of!(H264Config, intra_refresh_period), 52),
            (std::mem::offset_of!(H264Config, max_num_ref_frames), 60),
            (
                std::mem::offset_of!(ReconfigureParams, re_init_encode_params),
                8,
            ),
            (std::mem::offset_of!(ReconfigureParams, force_idr), 1808),
            (std::mem::offset_of!(ReconfigureParams, reset_encoder), 1812),
            // The HEVC member overlays the H.264 one at the union base.
            (std::mem::offset_of!(CodecConfig, hevc_config), 0),
        ] {
            assert_eq!(actual, expected);
        }
    }

    fn nvenc_available() -> bool {
        // NVENC is a documented runtime requirement (nvidia-utils); skip on
        // machines without the runtime instead of failing them. Tests stay at
        // or above the NVENC H.264 minimum dimensions (145x49 measured on
        // driver 615).
        CudaApi::load().is_ok() && load_first_library(ENCODE_LIBRARY_CANDIDATES, "nvenc").is_ok()
    }

    /// One hardware session at a time: concurrent 1080p NVENC sessions plus a
    /// live desktop can exhaust GPU memory and fail `cuCtxCreate` spuriously.
    pub(crate) fn hardware_guard() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn solid_frame(b: u8, g: u8, r: u8, width: usize, height: usize) -> Vec<u8> {
        let mut frame = vec![0u8; width * height * 4];
        for px in frame.as_chunks_mut::<4>().0 {
            px[0] = b;
            px[1] = g;
            px[2] = r;
            px[3] = 255;
        }
        frame
    }

    #[test]
    fn encodes_solid_frame_as_annexb_with_spspps() {
        let _hardware = hardware_guard();
        if !nvenc_available() {
            println!("NVENC runtime missing; skipping");
            return;
        }
        let mut enc = NvencEncoder::new(256, 256, 60, 500_000).expect("nvenc init");
        let frame = solid_frame(40, 120, 200, 256, 256);
        let source = BgraFrame::new(&frame, 256, 256, 256 * 4).expect("source");
        let au = enc.encode(&source).expect("encode");
        assert!(
            !au.data.is_empty(),
            "NVENC must emit an access unit for the first frame"
        );
        assert!(
            au.data.starts_with(&[0, 0, 0, 1]) || au.data.starts_with(&[0, 0, 1]),
            "unexpected leading bytes: {:02x?}",
            &au.data[..au.data.len().min(4)]
        );
        let sets = crate::wire::h264_parameter_sets(&au.data);
        assert!(
            !sets.is_empty(),
            "SPS/PPS must be present in the first IDR: {:02x?}",
            &au.data[..au.data.len().min(32)]
        );
        assert!(au.keyframe, "first frame must be flagged as IDR");
        assert!(crate::wire::normalize_h264(&au.data).is_some());
    }

    /// NAL types of an Annex-B access unit, without start codes.
    fn nal_types(au: &[u8], hevc: bool) -> Vec<u8> {
        let mut types = Vec::new();
        let mut offset = 0;
        while offset + 4 <= au.len() {
            let prefix = if au[offset..].starts_with(&[0, 0, 0, 1]) {
                4
            } else if au[offset..].starts_with(&[0, 0, 1]) {
                3
            } else {
                offset += 1;
                continue;
            };
            let first = au[offset + prefix];
            types.push(if hevc {
                (first >> 1) & 0x3f
            } else {
                first & 0x1f
            });
            offset += prefix;
        }
        types
    }

    #[test]
    fn forced_keyframe_is_a_real_idr_not_an_all_intra_p_picture() {
        let _hardware = hardware_guard();
        if !nvenc_available() {
            println!("NVENC runtime missing; skipping");
            return;
        }
        let mut enc = NvencEncoder::new(256, 256, 60, 200_000).expect("nvenc init");
        let frame = solid_frame(90, 90, 90, 256, 256);
        let source = BgraFrame::new(&frame, 256, 256, 256 * 4).expect("source");
        let first = enc.encode(&source).expect("encode 1");
        assert_eq!(
            nal_types(&first.data, false)[0],
            7,
            "first AU starts with SPS"
        );
        assert_eq!(
            nal_types(&first.data, false)[2],
            5,
            "first AU carries an IDR slice"
        );
        let second = enc.encode(&source).expect("encode 2");
        assert!(!second.keyframe, "second AU must be a P frame");
        enc.force_keyframe().expect("force keyframe");
        let third = enc.encode(&source).expect("encode 3");
        let types = nal_types(&third.data, false);
        assert!(
            types.contains(&7) && types.contains(&8),
            "forced recovery must re-send SPS/PPS: {types:?}"
        );
        assert!(
            third.keyframe && types.contains(&5),
            "forced recovery must be an IDR NAL (type 5) — the viewer's recovery gate rejects anything else: {types:?}"
        );
    }

    #[test]
    fn hevc_session_emits_vps_sps_pps_and_random_access_on_demand() {
        let _hardware = hardware_guard();
        if !nvenc_available() {
            println!("NVENC runtime missing; skipping");
            return;
        }
        let mut enc = NvencEncoder::with_options(
            256,
            256,
            60,
            200_000,
            NvencOptions {
                codec: crate::wire::VideoCodec::Hevc,
                intra_refresh: false,
                h264_cabac: false,
                min_intra_qp: None,
                vbv_frames: 1,
            },
        )
        .expect("nvenc hevc init");
        let frame = solid_frame(70, 130, 180, 256, 256);
        let source = BgraFrame::new(&frame, 256, 256, 256 * 4).expect("source");
        let first = enc.encode(&source).expect("encode 1");
        let types = nal_types(&first.data, true);
        assert!(
            [32, 33, 34].iter().all(|set| types.contains(set)),
            "first HEVC AU must carry VPS/SPS/PPS: {types:?}"
        );
        assert_eq!(
            crate::wire::VideoCodec::Hevc.parameter_sets(&first.data)[0][0] >> 1,
            32
        );
        assert!(first.keyframe, "first HEVC AU is random access");
        assert!(matches!(types.last(), Some(19..=21)), "{types:?}");
        let second = enc.encode(&source).expect("encode 2");
        assert!(!second.keyframe, "second AU is inter");
        assert_eq!(nal_types(&second.data, true)[0], 1, "TRAIL_R slice");
        enc.force_keyframe().expect("force keyframe");
        let third = enc.encode(&source).expect("encode 3");
        let types = nal_types(&third.data, true);
        assert!(
            third.keyframe && matches!(types.last(), Some(19..=21)),
            "forced HEVC recovery must be an IRAP picture: {types:?}"
        );
        assert!(
            [32, 33, 34].iter().all(|set| types.contains(set)),
            "forced HEVC recovery re-sends VPS/SPS/PPS: {types:?}"
        );
        assert_eq!(enc.meta().codec, crate::wire::VideoCodec::Hevc);
        assert_eq!(enc.meta().profile, "main");
    }

    #[test]
    fn intra_refresh_sessions_keep_forced_idr_recovery() {
        let _hardware = hardware_guard();
        if !nvenc_available() {
            println!("NVENC runtime missing; skipping");
            return;
        }
        for codec in [crate::wire::VideoCodec::H264, crate::wire::VideoCodec::Hevc] {
            let mut enc = NvencEncoder::with_options(
                256,
                256,
                60,
                400_000,
                NvencOptions {
                    codec,
                    intra_refresh: true,
                    h264_cabac: false,
                    min_intra_qp: None,
                    vbv_frames: 1,
                },
            )
            .unwrap_or_else(|error| panic!("nvenc {codec:?} intra-refresh init: {error}"));
            let frame = solid_frame(60, 100, 160, 256, 256);
            let source = BgraFrame::new(&frame, 256, 256, 256 * 4).expect("source");
            let first = enc.encode(&source).expect("encode 1");
            assert!(first.keyframe, "{codec:?}: first picture is random access");
            let second = enc.encode(&source).expect("encode 2");
            assert!(!second.keyframe, "{codec:?}: refresh picture is inter");
            enc.force_keyframe().expect("force keyframe");
            let third = enc.encode(&source).expect("encode 3");
            assert!(
                third.keyframe,
                "{codec:?}: a forced IDR must still be random access with intra refresh on"
            );
            assert!(enc.meta().intra_refresh);
        }
    }

    #[test]
    fn reconfigure_changes_the_rate_without_breaking_the_reference_chain() {
        let _hardware = hardware_guard();
        if !nvenc_available() {
            println!("NVENC runtime missing; skipping");
            return;
        }
        let (width, height) = (640u32, 360u32);
        let mut enc = NvencEncoder::new(width, height, 60, 2_000_000).expect("nvenc init");
        let mut frame = solid_frame(50, 60, 70, width as usize, height as usize);
        let encode_band = |enc: &mut NvencEncoder, frame: &mut Vec<u8>, step: u32| {
            // Noisy band: every pixel differs frame to frame, so the encoder
            // spends its rate budget instead of emitting skip runs.
            let band = (step * 11 % height) as usize;
            for y in band..(band + 24).min(height as usize) {
                for x in 0..width as usize {
                    let p = (y * width as usize + x) * 4;
                    let noise = ((x as u32 * 7 + y as u32 * 13 + step * 29) % 251) as u8;
                    frame[p] = noise;
                    frame[p + 1] = noise.wrapping_add(40);
                    frame[p + 2] = noise.wrapping_add(90);
                }
            }
            let source = BgraFrame::new(frame, width, height, width * 4).expect("source");
            enc.encode(&source).expect("encode").data.len() as u64
        };
        enc.set_bitrate(2_000_000).expect("same bitrate is a no-op");
        let low: u64 = (0..60)
            .map(|step| encode_band(&mut enc, &mut frame, step))
            .sum();
        enc.set_bitrate(8_000_000).expect("raise bitrate");
        let high: u64 = (60..120)
            .map(|step| encode_band(&mut enc, &mut frame, step))
            .sum();
        // Each window is one second of 60 fps output.
        println!(
            "reconfigure: 2Mbps window={low}B (~{} kbps) 8Mbps window={high}B (~{} kbps)",
            low * 8 / 1000,
            high * 8 / 1000
        );
        assert!(
            high > low * 2,
            "CBR target must follow the reconfigured rate: low={low} high={high}"
        );
        assert!(
            high < low * 8,
            "an IDR/reset storm would overshoot the new target: low={low} high={high}"
        );
    }

    /// Dumps bitstreams of the same synthetic 1080p60 clip (striped
    /// background, scrolling band) for an external quality comparison:
    ///
    /// LEFTCAR_CODEC_EXPERIMENT_DIR=… LEFTCAR_CODEC_EXPERIMENT_VARIANT=hevc-minqp32 \
    ///   LEFTCAR_CODEC_EXPERIMENT_BITRATE=6200000 \
    ///   cargo test codec_quality -- --ignored --nocapture
    /// ffmpeg -f hevc -i hevc-minqp32-6200000.bin -i ref.y4m -lavfi ssim -f null -
    ///
    /// The reference is reconstructed from the same frames the encoder saw.
    #[test]
    #[ignore = "writes bitstreams for an external SSIM comparison; run explicitly"]
    fn codec_quality_experiment_writes_bitstreams() {
        let Some(dir) = std::env::var("LEFTCAR_CODEC_EXPERIMENT_DIR").ok() else {
            println!("LEFTCAR_CODEC_EXPERIMENT_DIR unset; skipping");
            return;
        };
        let _hardware = hardware_guard();
        let (width, height, fps, frames) = (1920u32, 1080u32, 60u32, 180u32);
        std::fs::create_dir_all(&dir).unwrap();
        let bitrate: u32 = std::env::var("LEFTCAR_CODEC_EXPERIMENT_BITRATE")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(12_400_000);
        let variants: [(&str, NvencOptions); 5] = [
            (
                "h264-base",
                NvencOptions {
                    codec: crate::wire::VideoCodec::H264,
                    intra_refresh: false,
                    h264_cabac: false,
                    min_intra_qp: None,
                    vbv_frames: 1,
                },
            ),
            (
                "h264-high",
                NvencOptions {
                    codec: crate::wire::VideoCodec::H264,
                    intra_refresh: false,
                    h264_cabac: true,
                    min_intra_qp: None,
                    vbv_frames: 1,
                },
            ),
            (
                "hevc-preset",
                NvencOptions {
                    codec: crate::wire::VideoCodec::Hevc,
                    intra_refresh: false,
                    h264_cabac: false,
                    min_intra_qp: None,
                    vbv_frames: 1,
                },
            ),
            (
                "hevc-minqp28",
                NvencOptions {
                    codec: crate::wire::VideoCodec::Hevc,
                    intra_refresh: false,
                    h264_cabac: false,
                    min_intra_qp: Some(28),
                    vbv_frames: 2,
                },
            ),
            (
                "hevc-minqp32",
                NvencOptions {
                    codec: crate::wire::VideoCodec::Hevc,
                    intra_refresh: false,
                    h264_cabac: false,
                    min_intra_qp: Some(32),
                    vbv_frames: 1,
                },
            ),
        ];
        let only = std::env::var("LEFTCAR_CODEC_EXPERIMENT_VARIANT").unwrap_or_default();
        for (name, options) in variants
            .into_iter()
            .filter(|(name, _)| only.is_empty() || only == *name)
        {
            let mut enc = NvencEncoder::with_options(width, height, fps, bitrate, options)
                .expect("nvenc init");
            let mut stream = Vec::new();
            let mut reference = Vec::new();
            let mut encode_ns = 0u128;
            let mut sizes = Vec::new();
            let mut frame = solid_frame(30, 35, 40, width as usize, height as usize);
            for step in 0..frames {
                // Scrolling textured band plus a moving box: desktop-like
                // motion with enough detail to stress the codec.
                for y in 0..height as usize {
                    for x in 0..width as usize {
                        let p = (y * width as usize + x) * 4;
                        let v = ((x as u32 * 3 + y as u32 * 5) % 97) as u8;
                        frame[p] = v;
                        frame[p + 1] = v / 2;
                        frame[p + 2] = 255 - v;
                    }
                }
                let band = (step * 9 % height) as usize;
                for y in band..(band + 90).min(height as usize) {
                    for x in 0..width as usize {
                        let p = (y * width as usize + x) * 4;
                        frame[p] = 230;
                        frame[p + 1] = 200;
                        frame[p + 2] = 60;
                    }
                }
                if step == 90 {
                    enc.force_keyframe().expect("force");
                }
                let source = BgraFrame::new(&frame, width, height, width * 4).expect("source");
                let started = std::time::Instant::now();
                let au = enc.encode(&source).expect("encode");
                encode_ns += started.elapsed().as_nanos();
                sizes.push(au.data.len());
                stream.extend_from_slice(&au.data);
                reference.extend_from_slice(&frame);
            }
            std::fs::write(format!("{dir}/{name}-{bitrate}.bin"), &stream).unwrap();
            // The clip is deterministic, so one reference serves every run:
            // BGRA converted to I420 with the same walk the encoder uses.
            let reference_path = format!("{dir}/ref.y4m");
            if !std::path::Path::new(&reference_path).exists() {
                let mut y4m = format!("YUV4MPEG2 W{width} H{height} F{fps}:1 Ip A1:1 C420jpeg\n")
                    .into_bytes();
                let mut i420 = vec![0u8; (width * height * 3 / 2) as usize];
                for index in 0..frames as usize {
                    let bgra = &reference[index * (width * height * 4) as usize..]
                        [..(width * height * 4) as usize];
                    let source = BgraFrame::new(bgra, width, height, width * 4).expect("source");
                    convert::bgra_to_i420(&mut i420, width, height, &source);
                    y4m.extend_from_slice(b"FRAME\n");
                    y4m.extend_from_slice(&i420);
                }
                std::fs::write(&reference_path, &y4m).unwrap();
            }
            let steady = &sizes[10..90];
            println!(
                "{name} @{bitrate}: {} frames, {} B (~{} kbps), first IDR={} B, forced IDR={} B, steady {} kbps, avg encode {} us",
                frames,
                stream.len(),
                stream.len() as u64 * 8 / u64::from(frames) * u64::from(fps) / 1000,
                sizes[0],
                sizes[90],
                steady.iter().sum::<usize>() * 8 * 60 / steady.len() / 1000,
                encode_ns / u128::from(frames) / 1000
            );
        }
    }

    /// 1080p60 encode-throughput budget: conversion + H2D + encode + lock
    /// must fit inside the 16.6 ms frame period with headroom. Hardware
    /// test with a moving pattern, run explicitly like the stream smoke:
    /// `cargo test nvenc -- --ignored --nocapture`
    #[test]
    #[ignore = "hardware throughput budget; run explicitly on an NVENC machine"]
    fn throughput_1080p60_stays_inside_frame_budget() {
        let _hardware = hardware_guard();
        if !nvenc_available() {
            println!("NVENC runtime missing; skipping");
            return;
        }
        for options in [
            NvencOptions {
                codec: crate::wire::VideoCodec::H264,
                intra_refresh: false,
                h264_cabac: true,
                min_intra_qp: None,
                vbv_frames: 1,
            },
            NvencOptions {
                codec: crate::wire::VideoCodec::Hevc,
                intra_refresh: false,
                h264_cabac: false,
                min_intra_qp: Some(28),
                vbv_frames: 2,
            },
        ] {
            println!("codec: {:?}", options.codec);
            let (width, height, fps) = (1920u32, 1080u32, 60u32);
            let bitrate = crate::media_adaptive::initial_bitrate(width, height, fps, options.codec);
            let mut enc = NvencEncoder::with_options(width, height, fps, bitrate, options)
                .expect("nvenc init");
            let mut frame = solid_frame(80, 90, 100, width as usize, height as usize);
            // Warm up (first frame allocates internal surfaces).
            enc.encode(&BgraFrame::new(&frame, width, height, width * 4).expect("source"))
                .expect("warmup");
            let frame_period_us = 1_000_000 / fps;
            let mut samples = Vec::with_capacity(120);
            for step in 0..120u32 {
                // Move a bright band down the frame so every AU has real motion.
                let band = (step * 7 % height) as usize;
                for y in band..(band + 32).min(height as usize) {
                    for x in 0..width as usize {
                        let p = (y * width as usize + x) * 4;
                        frame[p] = 200;
                        frame[p + 1] = 220;
                        frame[p + 2] = 240;
                    }
                }
                let started = std::time::Instant::now();
                let au = enc
                    .encode(&BgraFrame::new(&frame, width, height, width * 4).expect("source"))
                    .expect("encode");
                let elapsed_us = started.elapsed().as_micros() as u64;
                assert!(!au.data.is_empty(), "frame {step} produced no AU");
                samples.push(elapsed_us);
            }
            let average = samples.iter().sum::<u64>() / samples.len() as u64;
            let maximum = samples.iter().copied().max().unwrap_or(0);
            samples.sort_unstable();
            let p95 = samples[(samples.len() as f64 * 0.95) as usize % samples.len()];
            println!(
                "1080p60 throughput: avg={average}us max={maximum}us p95={p95}us budget={frame_period_us}us"
            );
            assert!(
                average <= frame_period_us as u64,
                "average per-frame encode {average}us exceeds the 60fps budget {frame_period_us}us"
            );
            assert!(
                p95 <= frame_period_us as u64 * 2,
                "p95 per-frame encode {p95}us exceeds 2x the 60fps budget"
            );
        }
    }
}

#[cfg(test)]
mod rate_diagnostics {
    //! Hardware record behind the session tuning in [`NvencOptions`]
    //! (driver 615.78.08, RTX 4070 Ti SUPER, 1080p60, striped background with
    //! a scrolling band):
    //!
    //! | configuration | target | IDR / forced IDR | steady rate |
    //! | --- | --- | --- | --- |
    //! | H.264 Baseline CAVLC, VBV 1f | 6.2 Mbps | 70 / 81 KB | 5.6 Mbps |
    //! | H.264 High CABAC, VBV 1f | 6.2 Mbps | 43 / 50 KB | 5.2 Mbps |
    //! | HEVC, VBV 1f (preset RC) | 6.2 Mbps | 907 / 574 KB | 6.8 Mbps |
    //! | HEVC, VBV 1f, min intra QP 28 | 6.2 Mbps | 110 / 111 KB | 9.1 Mbps |
    //! | HEVC, VBV 2f, min intra QP 28 | 6.2 Mbps | 110 / 111 KB | 5.8 Mbps |
    //!
    //! One frame budget at this target is 12.9 KB. So: the HEVC IDR needs the
    //! intra QP floor (otherwise it is 70 frame budgets), HEVC needs the
    //! two-frame VBV to hold its target, and H.264 High/CABAC beats
    //! Baseline/CAVLC on every row.
    //!
    //! `LEFTCAR_RATE_DIAGNOSTICS=1 cargo test rate_diagnostics -- --ignored --nocapture`
    use super::*;

    fn solid_frame(b: u8, g: u8, r: u8, width: usize, height: usize) -> Vec<u8> {
        let mut frame = vec![0u8; width * height * 4];
        for px in frame.as_chunks_mut::<4>().0 {
            px[0] = b;
            px[1] = g;
            px[2] = r;
            px[3] = 255;
        }
        frame
    }

    #[test]
    #[ignore = "hardware diagnostic; run explicitly"]
    fn prints_preset_rate_control_and_per_frame_sizes() {
        if !std::env::var("LEFTCAR_RATE_DIAGNOSTICS").is_ok() {
            println!("LEFTCAR_RATE_DIAGNOSTICS unset; skipping");
            return;
        }
        let _hardware = crate::linux_backend::nvenc::tests::hardware_guard();
        let (width, height, fps) = (1920u32, 1080u32, 60u32);
        let bitrate = 6_200_000;
        let frame_bytes = bitrate / fps;
        let mut clip = Vec::with_capacity(90);
        let mut frame = solid_frame(30, 35, 40, width as usize, height as usize);
        for step in 0..90u32 {
            for y in 0..height as usize {
                for x in 0..width as usize {
                    let p = (y * width as usize + x) * 4;
                    let v = ((x as u32 * 3 + y as u32 * 5) % 97) as u8;
                    frame[p] = v;
                    frame[p + 1] = v / 2;
                    frame[p + 2] = 255 - v;
                }
            }
            let band = (step * 9 % height) as usize;
            for y in band..(band + 90).min(height as usize) {
                for x in 0..width as usize {
                    let p = (y * width as usize + x) * 4;
                    frame[p] = 230;
                    frame[p + 1] = 200;
                    frame[p + 2] = 60;
                }
            }
            clip.push(frame.clone());
        }
        let variants: [(&str, NvencOptions); 4] = [
            (
                "h264-baseline",
                NvencOptions {
                    codec: crate::wire::VideoCodec::H264,
                    intra_refresh: false,
                    h264_cabac: false,
                    min_intra_qp: None,
                    vbv_frames: 1,
                },
            ),
            (
                "h264-high",
                NvencOptions {
                    codec: crate::wire::VideoCodec::H264,
                    intra_refresh: false,
                    h264_cabac: true,
                    min_intra_qp: None,
                    vbv_frames: 1,
                },
            ),
            (
                "hevc-preset",
                NvencOptions {
                    codec: crate::wire::VideoCodec::Hevc,
                    intra_refresh: false,
                    h264_cabac: false,
                    min_intra_qp: None,
                    vbv_frames: 1,
                },
            ),
            (
                "hevc-session",
                NvencOptions {
                    codec: crate::wire::VideoCodec::Hevc,
                    intra_refresh: false,
                    h264_cabac: false,
                    min_intra_qp: Some(28),
                    vbv_frames: 2,
                },
            ),
        ];
        for (label, options) in variants {
            let mut enc = NvencEncoder::with_options(width, height, fps, bitrate, options)
                .expect("nvenc init");
            let mut sizes = Vec::new();
            for (step, frame) in clip.iter().enumerate() {
                if step == 45 {
                    enc.force_keyframe().expect("force");
                }
                let source = BgraFrame::new(frame, width, height, width * 4).expect("source");
                sizes.push(enc.encode(&source).expect("encode").data.len());
            }
            let steady = &sizes[10..45];
            println!(
                "{label} @{bitrate}: first IDR={} B, forced IDR={} B, steady p50={} B (target frame {frame_bytes} B) => steady {} kbps",
                sizes[0],
                sizes[45],
                {
                    let mut sorted = steady.to_vec();
                    sorted.sort_unstable();
                    sorted[sorted.len() / 2]
                },
                steady.iter().sum::<usize>() * 8 * 60 / steady.len() / 1000,
            );
        }
    }
}
