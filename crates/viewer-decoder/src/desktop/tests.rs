use super::*;
use std::ffi::c_void;

#[repr(C)]
struct EncoderParams {
    usage: i32,
    width: i32,
    height: i32,
    bitrate: i32,
    rc: i32,
    fps: f32,
}

#[repr(C)]
struct Source {
    format: i32,
    strides: [i32; 4],
    planes: [*mut u8; 4],
    width: i32,
    height: i32,
    timestamp: i64,
    psnr: [bool; 3],
}

#[repr(C)]
struct Layer {
    ids: [u8; 3],
    frame_type: i32,
    layer_type: u8,
    subseq: i32,
    count: i32,
    lengths: *mut i32,
    data: *mut u8,
}

#[repr(C)]
struct LayerWithPsnr {
    layer: Layer,
    psnr: [f32; 3],
}

#[repr(C)]
struct Bitstream<L> {
    count: i32,
    layers: [L; 128],
    frame_type: i32,
    bytes: i32,
    timestamp: i64,
}

type Encoder = *mut *const EncoderVtable;
#[repr(C)]
struct EncoderVtable {
    init: unsafe extern "C" fn(Encoder, *const EncoderParams) -> i32,
    _init_ext: unsafe extern "C" fn(),
    _default_params: unsafe extern "C" fn(),
    uninit: unsafe extern "C" fn(Encoder) -> i32,
    encode: unsafe extern "C" fn(Encoder, *const Source, *mut c_void) -> i32,
}

fn encoded(lib: &Library, width: i32, height: i32, levels: &[u8]) -> Vec<Vec<u8>> {
    // The loaded codec version determines the output struct stride, and the source planes live through EncodeFrame.
    unsafe {
        let mut version = [0; 4];
        lib.get::<ffi::GetVersion>(b"WelsGetCodecVersionEx")
            .unwrap()(&mut version);
        let create = lib
            .get::<unsafe extern "C" fn(*mut Encoder) -> i32>(b"WelsCreateSVCEncoder")
            .unwrap();
        let destroy = lib
            .get::<unsafe extern "C" fn(Encoder)>(b"WelsDestroySVCEncoder")
            .unwrap();
        let mut raw = ptr::null_mut();
        assert_eq!(create(&mut raw), 0);
        let vt = &**raw;
        let params = EncoderParams {
            usage: 0,
            width,
            height,
            bitrate: 1_000_000,
            rc: 1,
            fps: 30.0,
        };
        assert_eq!((vt.init)(raw, &params), 0);
        let n = (width * height) as usize;
        let mut aus = Vec::new();
        for (i, &level) in levels.iter().enumerate() {
            let mut y = vec![level; n];
            let mut u = vec![90u8; n / 4];
            let mut v = vec![170u8; n / 4];
            let source = Source {
                format: ffi::I420,
                strides: [width, width / 2, width / 2, 0],
                planes: [
                    y.as_mut_ptr(),
                    u.as_mut_ptr(),
                    v.as_mut_ptr(),
                    ptr::null_mut(),
                ],
                width,
                height,
                timestamp: i as i64 * 33,
                psnr: [false; 3],
            };
            // OpenH264 2.6 added three PSNR floats to each element of SFrameBSInfo.sLayerInfo.
            let (data, len) = if version[1] >= 6 {
                let mut info: Bitstream<LayerWithPsnr> = std::mem::zeroed();
                assert_eq!((vt.encode)(raw, &source, (&raw mut info).cast()), 0);
                (info.layers[0].layer.data, info.bytes)
            } else {
                let mut info: Bitstream<Layer> = std::mem::zeroed();
                assert_eq!((vt.encode)(raw, &source, (&raw mut info).cast()), 0);
                (info.layers[0].data, info.bytes)
            };
            assert!(len > 0 && !data.is_null());
            aus.push(slice::from_raw_parts(data, len as usize).to_vec());
        }
        assert_eq!((vt.uninit)(raw), 0);
        destroy(raw);
        aus
    }
}

fn decoder() -> Option<OpenH264Decoder> {
    match OpenH264Decoder::open() {
        Ok(decoder) => Some(decoder),
        Err(DesktopDecodeError::LibraryUnavailable(reason))
            if std::env::var_os("LEFTCAR_OPENH264_PATH").is_none()
                && !CANDIDATES
                    .iter()
                    // Only probe the platform codec candidates; do not retain symbols from this temporary load.
                    .any(|name| unsafe { Library::new(name) }.is_ok()) =>
        {
            eprintln!("libopenh264 missing; skipping: {reason}");
            None
        }
        Err(e) => panic!("{e}"),
    }
}

fn check_picture(
    decoder: &mut OpenH264Decoder,
    au: &[u8],
    pts: i64,
    width: usize,
    height: usize,
    level: u8,
) {
    let frames = decoder.decode(au, pts).unwrap();
    assert_eq!(frames.len(), 1);
    let f = &frames[0];
    assert_eq!(
        (f.width as usize, f.height as usize, f.pts_us),
        (width, height, pts)
    );
    for (plane, stride, w, h, value) in [
        (&f.y, f.y_stride, width, height, level),
        (&f.u, f.u_stride, width / 2, height / 2, 90),
        (&f.v, f.v_stride, width / 2, height / 2, 170),
    ] {
        assert!(stride >= w);
        assert_eq!(plane.len(), stride * h);
        for (row, pixels) in plane.chunks_exact(stride).enumerate() {
            for (col, &s) in pixels[..w].iter().enumerate() {
                assert!(
                    s.abs_diff(value) <= 4,
                    "pts={pts}, ({col},{row}): {s}, expected {value}"
                );
            }
        }
    }
}

#[test]
fn round_trip_yuv_and_pts() {
    let Some(mut decoder) = decoder() else { return };
    let levels = [43, 88, 133, 200, 77];
    let aus = encoded(&decoder.library, 96, 72, &levels);
    for (i, au) in aus.iter().enumerate() {
        check_picture(&mut decoder, au, -17 + i as i64 * 73_511, 96, 72, levels[i]);
    }
}

#[test]
fn resolution_changes_at_idr() {
    let Some(mut decoder) = decoder() else { return };
    for (w, h) in [(64, 64), (128, 96)] {
        let aus = encoded(&decoder.library, w, h, &[70, 100]);
        for (i, au) in aus.iter().enumerate() {
            check_picture(
                &mut decoder,
                au,
                w as i64 + i as i64,
                w as usize,
                h as usize,
                [70, 100][i],
            );
        }
    }
}

#[test]
fn recovers_at_next_idr_after_bad_slice_and_flush() {
    let Some(mut decoder) = decoder() else { return };
    let aus = encoded(&decoder.library, 64, 64, &[88, 99]);
    check_picture(&mut decoder, &aus[0], 0, 64, 64, 88);
    assert!(decoder
        .decode(&[0, 0, 1, 0x65, 0xff], 1)
        .unwrap_or_default()
        .is_empty());
    check_picture(&mut decoder, &aus[0], 2, 64, 64, 88);
    decoder.flush().unwrap();
    assert!(decoder.decode(&aus[1], 3).unwrap_or_default().is_empty());
    check_picture(&mut decoder, &aus[0], 4, 64, 64, 88);
}

#[test]
fn rejects_hevc_parameter_sets_idr_and_delta() {
    let Some(mut decoder) = decoder() else { return };
    for header in [0x40, 0x42, 0x44, 0x26, 0x02, 0x06] {
        assert!(matches!(
            decoder.decode(&[0, 0, 1, header, 1, 0x80], 0),
            Err(DesktopDecodeError::UnsupportedCodec(VideoCodec::Hevc))
        ));
    }
    let aus = encoded(&decoder.library, 64, 64, &[77]);
    check_picture(&mut decoder, &aus[0], 18, 64, 64, 77);
}

#[test]
fn decoder_can_move_to_a_worker() {
    fn assert_send<T: Send>() {}
    assert_send::<OpenH264Decoder>();
}

#[test]
fn high_profile_idr_does_not_wait_for_the_next_picture() {
    let Some(mut decoder) = decoder() else { return };
    let idr = [
        0, 0, 0, 1, 0x67, 0x64, 0, 0x0a, 0xac, 0xb2, 0x12, 0xd8, 8, 0x80, 0, 0, 3, 0, 0x80, 0, 0,
        0x1e, 0x47, 0x89, 0x13, 0x24, 0, 0, 0, 1, 0x68, 0xeb, 0xc3, 0xcb, 0x22, 0xc0, 0, 0, 1,
        0x65, 0x88, 0x84, 4, 0xbf, 0xfe, 0xf7, 0xad, 0xdf, 0x81, 0x36, 0x81, 0x5a, 0xed, 0xf7,
        0x6d, 0xd3, 0xf1,
    ];
    let frames = decoder.decode(&idr, 91).unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(
        (frames[0].width, frames[0].height, frames[0].pts_us),
        (32, 32, 91)
    );
}

#[test]
fn missing_library_is_reported() {
    assert!(matches!(
        OpenH264Decoder::open_with_library(Path::new("/no-such-leftcar-lib/openh264")),
        Err(DesktopDecodeError::LibraryUnavailable(_))
    ));
}

#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
#[test]
fn vaapi_round_trip_matches_yuv_and_pts() {
    let Some(mut reference) = decoder() else {
        return;
    };
    let mut vaapi = match super::VaapiDecoder::open() {
        Ok(decoder) => decoder,
        Err(error) => {
            eprintln!("VAAPI unavailable; skipping: {error}");
            return;
        }
    };
    let levels = [43, 88, 133, 200, 77];
    let aus = encoded(&reference.library, 96, 72, &levels);
    for (index, (au, level)) in aus.iter().zip(levels).enumerate() {
        let pts = -17 + index as i64 * 73_511;
        let expected = reference.decode(au, pts).unwrap();
        assert_eq!(expected.len(), 1);
        let frames = vaapi.decode(au, pts).unwrap();
        assert_eq!(frames.len(), 1, "frame {index}");
        let got = &frames[0];
        let want = &expected[0];
        assert_eq!(
            (got.width, got.height, got.pts_us),
            (want.width, want.height, want.pts_us)
        );
        assert_eq!(
            (got.y_stride, got.u_stride, got.v_stride),
            (want.y_stride, want.u_stride, want.v_stride)
        );
        for (plane, expected_plane) in [(&got.y, &want.y), (&got.u, &want.u), (&got.v, &want.v)] {
            assert_eq!(plane.len(), expected_plane.len());
            let max_diff = plane
                .iter()
                .zip(expected_plane)
                .map(|(a, b)| a.abs_diff(*b))
                .max()
                .unwrap_or(0);
            assert!(
                max_diff <= 2,
                "frame {index} level {level}: max diff {max_diff}"
            );
        }
        assert!(got.y.iter().all(|&sample| sample.abs_diff(level) <= 4));
    }
    vaapi.flush().unwrap();
    let frames = vaapi.decode(&aus[0], 999).unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].pts_us, 999);
}

#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
#[test]
fn vaapi_handles_resolution_change_at_idr() {
    let Some(mut reference) = decoder() else {
        return;
    };
    let Ok(mut vaapi) = super::VaapiDecoder::open() else {
        return;
    };
    for (w, h) in [(64, 64), (128, 96)] {
        let aus = encoded(&reference.library, w, h, &[70, 100]);
        for (index, au) in aus.iter().enumerate() {
            let pts = w as i64 + index as i64;
            let expected = reference.decode(au, pts).unwrap();
            let frames = vaapi.decode(au, pts).unwrap();
            assert_eq!(frames.len(), 1);
            assert_eq!(
                (frames[0].width, frames[0].height),
                (expected[0].width, expected[0].height)
            );
            assert_eq!(frames[0].y.len(), expected[0].y.len());
        }
    }
}
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
#[test]
fn vaapi_decodes_high_profile_cabac_fixture() {
    let Ok(mut decoder) = super::VaapiDecoder::open() else {
        return;
    };
    let bytes = include_bytes!("../../tests/fixtures/vaapi-high-64x64.264");
    let mut aus: Vec<Vec<u8>> = Vec::new();
    let mut current = Vec::new();
    let mut has_slice = false;
    for nal in split_annexb(bytes) {
        let kind = nal.bytes[0] & 0x1f;
        let slice = matches!(kind, 1 | 5);
        if slice && has_slice {
            aus.push(std::mem::take(&mut current));
            has_slice = false;
        }
        current.extend_from_slice(&[0, 0, 0, 1]);
        current.extend_from_slice(nal.bytes);
        if slice {
            has_slice = true;
        }
    }
    if !current.is_empty() {
        aus.push(current);
    }
    assert_eq!(aus.len(), 3);
    let mut frames = 0;
    for (index, au) in aus.iter().enumerate() {
        for frame in decoder.decode(au, index as i64).unwrap() {
            assert_eq!((frame.width, frame.height), (64, 64));
            if index == 0 && frames == 0 {
                assert!(frame.y.iter().all(|&v| v.abs_diff(81) <= 6));
                assert!(frame.u.iter().all(|&v| v.abs_diff(90) <= 6));
                assert!(frame.v.iter().all(|&v| v.abs_diff(240) <= 6));
            }
            frames += 1;
        }
    }
    assert_eq!(frames, 3);
}

#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
#[test]
fn vaapi_decodes_hevc_fixture() {
    let Ok(mut decoder) = super::VaapiDecoder::open() else {
        return;
    };
    if !decoder.supports(VideoCodec::Hevc) {
        return;
    }
    const HEVC: &[u8] = include_bytes!("../../tests/fixtures/nvdec-320x240.265");
    const HEVC_AUS: [usize; 10] = [10223, 3837, 4136, 3614, 3673, 3709, 4003, 3505, 3595, 3371];
    let mut stream = HEVC;
    for (index, size) in HEVC_AUS.into_iter().enumerate() {
        let (au, rest) = stream.split_at(size);
        stream = rest;
        let frames = decoder.decode(au, index as i64).unwrap();
        assert_eq!(frames.len(), 1, "AU {index}");
        let frame = &frames[0];
        assert_eq!((frame.width, frame.height), (320, 240));
        assert_eq!(frame.pts_us, index as i64);
        assert_eq!(frame.y.len(), 320 * 240);
        if index == 0 {
            for (x, expected) in [(320 / 12, [81u8, 90, 240]), (320 * 5 / 12, [210, 16, 146])] {
                let luma = (240 / 2) * 320 + x;
                let uv = (240 / 4) * 160 + x / 2;
                let sample = [frame.y[luma], frame.u[uv], frame.v[uv]];
                assert!(
                    sample
                        .into_iter()
                        .zip(expected)
                        .all(|(a, b)| a.abs_diff(b) <= 5),
                    "sample {sample:?} != {expected:?}"
                );
            }
        }
    }
    assert!(stream.is_empty());
}

#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
#[test]
fn vaapi_decodes_x265_wpp_fixture() {
    let Ok(mut decoder) = super::VaapiDecoder::open() else {
        return;
    };
    if !decoder.supports(VideoCodec::Hevc) {
        return;
    }
    let bytes = include_bytes!("../../tests/fixtures/vaapi-x265-wpp.265");
    let mut aus: Vec<Vec<u8>> = Vec::new();
    let mut current = Vec::new();
    let mut has_slice = false;
    for nal in split_annexb(bytes) {
        let kind = (nal.bytes[0] >> 1) & 0x3f;
        let slice = kind <= 31;
        if slice && has_slice {
            aus.push(std::mem::take(&mut current));
            has_slice = false;
        }
        current.extend_from_slice(&[0, 0, 0, 1]);
        current.extend_from_slice(nal.bytes);
        if slice {
            has_slice = true;
        }
    }
    if !current.is_empty() {
        aus.push(current);
    }
    assert_eq!(aus.len(), 4);
    for (index, au) in aus.iter().enumerate() {
        let frames = decoder.decode(au, index as i64).unwrap();
        assert_eq!(frames.len(), 1, "AU {index}");
        let frame = &frames[0];
        assert_eq!((frame.width, frame.height), (128, 96));
        if index == 0 {
            assert!(frame.y.iter().all(|&v| v.abs_diff(41) <= 6));
            assert!(frame.u.iter().all(|&v| v.abs_diff(240) <= 6));
            assert!(frame.v.iter().all(|&v| v.abs_diff(110) <= 6));
        }
    }
}
