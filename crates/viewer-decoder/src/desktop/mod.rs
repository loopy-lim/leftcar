mod ffi;
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod nvdec;
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod nvdec_ffi;
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod vaapi;
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
pub use nvdec::NvdecDecoder;
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
pub use vaapi::VaapiDecoder;
#[cfg(test)]
mod tests;

use crate::{split_annexb, VideoCodec};
use libloading::Library;
use std::{path::Path, ptr, slice};

#[derive(Debug)]
pub struct DecodedFrame {
    pub width: u32,
    pub height: u32,
    pub y: Vec<u8>,
    pub y_stride: usize,
    pub u: Vec<u8>,
    pub u_stride: usize,
    pub v: Vec<u8>,
    pub v_stride: usize,
    pub pts_us: i64,
}

#[derive(Debug, thiserror::Error)]
pub enum DesktopDecodeError {
    #[error("Decoder library unavailable: {0}")]
    LibraryUnavailable(String),
    #[error("Decoder initialization failed: {0}")]
    Init(i32),
    #[error("Decode failed: {0:#x}")]
    Decode(i32),
    #[error("Decoder context failed: {0:#x}")]
    Context(i32),
    #[error("Decoder reset failed: {0}")]
    Reset(#[source] Box<Self>),
    #[error("Invalid decoder output format or surface")]
    InvalidOutput,
    #[error("OpenH264 cannot decode {0:?}")]
    UnsupportedCodec(VideoCodec),
}

pub struct OpenH264Decoder {
    decoder: DecoderHandle,
    library: Library,
    hevc_stream: bool,
}

// The native context and its library move together; all decoder calls require exclusive access.
unsafe impl Send for OpenH264Decoder {}

struct DecoderHandle {
    raw: ffi::Handle,
    destroy: ffi::Destroy,
}

impl DecoderHandle {
    fn create(lib: &Library) -> Result<Self, DesktopDecodeError> {
        let unavailable =
            |e: libloading::Error| DesktopDecodeError::LibraryUnavailable(e.to_string());
        // The version-checked library owns both factory functions and the initialized decoder vtable.
        unsafe {
            let create = lib
                .get::<ffi::Create>(b"WelsCreateDecoder")
                .map_err(unavailable)?;
            let destroy = *lib
                .get::<ffi::Destroy>(b"WelsDestroyDecoder")
                .map_err(unavailable)?;
            let mut raw = ptr::null_mut();
            let status = create(&mut raw);
            if status != 0 || raw.is_null() {
                return Err(DesktopDecodeError::Init(status as i32));
            }
            let status = ((**raw).initialize)(raw, &ffi::Params::AVC);
            if status != 0 {
                destroy(raw);
                return Err(DesktopDecodeError::Init(status as i32));
            }
            Ok(Self { raw, destroy })
        }
    }
}

impl Drop for DecoderHandle {
    fn drop(&mut self) {
        // The handle is initialized and its factory library outlives this destructor.
        unsafe {
            ((**self.raw).uninitialize)(self.raw);
            (self.destroy)(self.raw);
        }
    }
}

#[cfg(target_os = "macos")]
const CANDIDATES: &[&str] = &[
    "/opt/homebrew/opt/openh264/lib/libopenh264.dylib",
    "/opt/homebrew/lib/libopenh264.dylib",
    "/usr/local/opt/openh264/lib/libopenh264.dylib",
    "libopenh264.dylib",
    "libopenh264.8.dylib",
    "libopenh264.7.dylib",
];
#[cfg(windows)]
const CANDIDATES: &[&str] = &["openh264.dll", "libopenh264.dll"];
#[cfg(not(any(target_os = "macos", windows)))]
const CANDIDATES: &[&str] = &[
    "libopenh264.so.8",
    "libopenh264.so",
    "libopenh264.so.7",
    "libopenh264.so.6",
    "libopenh264.so.5",
    "libopenh264.so.4",
    "libopenh264.so.3",
    "libopenh264.so.2",
    "libopenh264.so.1",
    "libopenh264.so.0",
];

impl OpenH264Decoder {
    pub fn open() -> Result<Self, DesktopDecodeError> {
        if let Some(path) = std::env::var_os("LEFTCAR_OPENH264_PATH") {
            return Self::open_with_library(Path::new(&path));
        }
        let mut errors = Vec::new();
        for path in CANDIDATES {
            match Self::open_with_library(Path::new(path)) {
                Err(DesktopDecodeError::LibraryUnavailable(reason)) => errors.push(reason),
                result => return result,
            }
        }
        Err(DesktopDecodeError::LibraryUnavailable(errors.join("; ")))
    }

    pub fn open_with_library(path: &Path) -> Result<Self, DesktopDecodeError> {
        let unavailable = |e: libloading::Error| {
            DesktopDecodeError::LibraryUnavailable(format!("{}: {e}", path.display()))
        };
        // This path selects a native codec, whose initializers run when the library is loaded.
        let library = unsafe { Library::new(path) }.map_err(unavailable)?;
        let mut version = [0; 4];
        // WelsGetCodecVersionEx writes four u32 fields to the caller's version record.
        unsafe {
            library
                .get::<ffi::GetVersion>(b"WelsGetCodecVersionEx")
                .map_err(unavailable)?(&mut version)
        };
        // ISVCDecoder in 1.x has no FlushFrame slot for immediate High-profile output.
        if !matches!((version[0], version[1]), (2, 0..=7)) {
            return Err(DesktopDecodeError::LibraryUnavailable(format!(
                "{}: unsupported OpenH264 ABI {}.{}",
                path.display(),
                version[0],
                version[1]
            )));
        }
        Ok(Self {
            decoder: DecoderHandle::create(&library)?,
            library,
            hevc_stream: false,
        })
    }

    pub fn decode(
        &mut self,
        access_unit: &[u8],
        pts_us: i64,
    ) -> Result<Vec<DecodedFrame>, DesktopDecodeError> {
        let len = i32::try_from(access_unit.len())
            .map_err(|_| DesktopDecodeError::Decode(ffi::INVALID_ARGUMENT))?;
        let nals = split_annexb(access_unit);
        if nals.is_empty() {
            return Ok(Vec::new());
        }
        // Layer-zero HEVC has an even first byte. Some standalone NALs (e.g. 0x06) also look like AVC SEI.
        if nals
            .iter()
            .any(|nal| matches!(crate::nal_type(nal.bytes), Some(1 | 5 | 7)))
        {
            self.hevc_stream = false;
        } else if nals.iter().any(|nal| {
            matches!(nal.bytes, [first, 1..=7, ..]
            if first & 1 == 0 && matches!(first >> 1, 0..=2 | 4..=9 | 16..=21 | 32..=40))
        }) {
            self.hevc_stream = true;
        }
        if self.hevc_stream {
            return Err(DesktopDecodeError::UnsupportedCodec(VideoCodec::Hevc));
        }
        let mut info = ffi::BufferInfo {
            input_timestamp: pts_us as u64,
            ..Default::default()
        };
        let mut planes = [ptr::null_mut(); 3];
        let raw = self.decoder.raw;
        // DecodeFrameNoDelay borrows the input and fills three plane pointers and one SBufferInfo.
        let status = unsafe {
            ((**raw).decode_no_delay)(
                raw,
                access_unit.as_ptr(),
                len,
                planes.as_mut_ptr(),
                &mut info,
            )
        };
        if status & !ffi::FRAME_PENDING != 0 {
            return Err(DesktopDecodeError::Decode(status));
        }
        if info.status == 0 {
            // DecodeFrameNoDelay can still park a complete Main/High picture for display reordering.
            let status = unsafe { ((**raw).flush_frame)(raw, planes.as_mut_ptr(), &mut info) };
            if status != 0 {
                return Err(DesktopDecodeError::Decode(status));
            }
            if info.status == 0 {
                return Ok(Vec::new());
            }
        }
        if info.status != 1 || info.format != ffi::I420 || info.width <= 0 || info.height <= 0 {
            return Err(DesktopDecodeError::InvalidOutput);
        }
        let (w, h) = (info.width as usize, info.height as usize);
        let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
        let copy_plane = |src: *mut u8, stride: i32, width: usize, height: usize| {
            let stride = usize::try_from(stride).map_err(|_| DesktopDecodeError::InvalidOutput)?;
            if src.is_null()
                || stride < width
                || stride
                    .checked_mul(height)
                    .is_none_or(|len| len > isize::MAX as usize)
            {
                return Err(DesktopDecodeError::InvalidOutput);
            }
            let mut plane = Vec::with_capacity(width * height);
            for row in 0..height {
                // The returned pointers may start at a crop offset; only visible samples belong to this row.
                plane.extend_from_slice(unsafe {
                    slice::from_raw_parts(src.add(row * stride), width)
                });
            }
            Ok(plane)
        };
        Ok(vec![DecodedFrame {
            width: w as u32,
            height: h as u32,
            y: copy_plane(planes[0], info.strides[0], w, h)?,
            y_stride: w,
            u: copy_plane(planes[1], info.strides[1], cw, ch)?,
            u_stride: cw,
            v: copy_plane(planes[2], info.strides[1], cw, ch)?,
            v_stride: cw,
            pts_us: info.output_timestamp as i64,
        }])
    }

    pub fn flush(&mut self) -> Result<(), DesktopDecodeError> {
        self.decoder = DecoderHandle::create(&self.library)?;
        self.hevc_stream = false;
        Ok(())
    }
}
