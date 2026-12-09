// ffnvcodec n12.2.72.0 dynlink_{cuviddec,nvcuvid}.h: the parser consumes in-band parameter sets and invokes callbacks synchronously inside cuvidParseVideoData.
use super::{nvdec_ffi as ffi, DecodedFrame, DesktopDecodeError as Error};
use crate::{split_annexb, VideoCodec};
use ffi::Handle;
use libloading::Library;
use std::{cell::RefCell, ffi::c_void, path::Path, ptr, rc::Rc};

type Result<T> = std::result::Result<T, Error>;

fn unavailable(error: impl std::fmt::Display) -> Error {
    Error::LibraryUnavailable(format!(
        "NVDEC requires libcuda.so.1 and libnvcuvid.so.1: {error}"
    ))
}

fn library(paths: &[&Path]) -> Result<Library> {
    let mut errors = Vec::new();
    for path in paths {
        // These paths select native CUDA/CUVID drivers, including their load-time initializers.
        match unsafe { Library::new(path) } {
            Ok(lib) => return Ok(lib),
            Err(e) => errors.push(format!("{}: {e}", path.display())),
        }
    }
    Err(unavailable(errors.join("; ")))
}

impl ffi::Driver {
    fn load(cuda: Library, cuvid: Library) -> Result<Self> {
        macro_rules! symbol {
            ($lib:ident, $name:literal) => {
                *$lib
                    .get(concat!($name, "\0").as_bytes())
                    .map_err(unavailable)?
            };
        }
        // The typed slots match the Linux driver ABI, and the libraries outlive every copied function pointer.
        unsafe {
            Ok(Self {
                init: symbol!(cuda, "cuInit"),
                device: symbol!(cuda, "cuDeviceGet"),
                create: symbol!(cuda, "cuCtxCreate_v2"),
                destroy: symbol!(cuda, "cuCtxDestroy_v2"),
                pop: symbol!(cuda, "cuCtxPopCurrent_v2"),
                get: symbol!(cuda, "cuCtxGetCurrent"),
                set: symbol!(cuda, "cuCtxSetCurrent"),
                parser_create: symbol!(cuvid, "cuvidCreateVideoParser"),
                parse: symbol!(cuvid, "cuvidParseVideoData"),
                parser_destroy: symbol!(cuvid, "cuvidDestroyVideoParser"),
                decode: ffi::DecodeFns {
                    create: symbol!(cuvid, "cuvidCreateDecoder"),
                    destroy: symbol!(cuvid, "cuvidDestroyDecoder"),
                    picture: symbol!(cuvid, "cuvidDecodePicture"),
                    map: symbol!(cuvid, "cuvidMapVideoFrame64"),
                    unmap: symbol!(cuvid, "cuvidUnmapVideoFrame64"),
                    copy: symbol!(cuda, "cuMemcpyDtoH_v2"),
                },
                libraries: Some((cuda, cuvid)),
            })
        }
    }
}

fn check(result: i32) -> Result<()> {
    if result == 0 {
        Ok(())
    } else {
        Err(Error::Decode(result))
    }
}

fn check_context(result: i32) -> Result<()> {
    check(result).map_err(|_| Error::Context(result))
}

struct RestoreContext {
    previous: Option<Handle>,
    set: unsafe extern "C" fn(Handle) -> i32,
}

impl RestoreContext {
    fn restore(&mut self) -> Result<()> {
        if let Some(previous) = self.previous {
            // previous is the caller's CUcontext (possibly null) captured on this thread before binding.
            check_context(unsafe { (self.set)(previous) })?;
            self.previous = None;
        }
        Ok(())
    }
}

impl Drop for RestoreContext {
    fn drop(&mut self) {
        let _ = self.restore();
    }
}

pub struct NvdecDecoder {
    driver: ffi::Driver,
    ctx: Handle,
    parser: Handle,
    codec: Option<VideoCodec>,
    callbacks: Rc<RefCell<Callbacks>>,
}

// The callback allocation has exactly one owner; CUVID only borrows it during exclusive calls with this decoder's CUDA context current.
unsafe impl Send for NvdecDecoder {}

impl NvdecDecoder {
    pub fn open() -> Result<Self> {
        Self::open_with_libraries(
            &[Path::new("libcuda.so.1"), Path::new("libcuda.so")],
            &[Path::new("libnvcuvid.so.1"), Path::new("libnvcuvid.so")],
        )
    }

    pub(crate) fn open_with_libraries(cuda: &[&Path], nvcuvid: &[&Path]) -> Result<Self> {
        Self::create(ffi::Driver::load(library(cuda)?, library(nvcuvid)?)?)
    }

    fn create(driver: ffi::Driver) -> Result<Self> {
        let init = |status| {
            if status == 0 {
                Ok(())
            } else {
                Err(Error::Init(status))
            }
        };
        let mut device = 0;
        let mut ctx = ptr::null_mut();
        // Creation pushes the new context; pop it before handing a movable decoder back to the caller.
        unsafe {
            init((driver.init)(0))?;
            init((driver.device)(&mut device, 0))?;
            init((driver.create)(&mut ctx, 0, device))?;
            if let Err(e) = init((driver.pop)(&mut ptr::null_mut())) {
                init((driver.destroy)(ctx))?;
                return Err(e);
            }
        }
        Ok(Self {
            callbacks: Rc::new(RefCell::new(Callbacks {
                fns: driver.decode,
                decoder: ptr::null_mut(),
                width: 0,
                height: 0,
                mapped: None,
                frames: Vec::new(),
                error: None,
            })),
            driver,
            ctx,
            parser: ptr::null_mut(),
            codec: None,
        })
    }

    fn bind(&self) -> Result<RestoreContext> {
        let mut previous = ptr::null_mut();
        // ctx belongs to this decoder; capture and restore the caller's own current context on all return paths.
        unsafe {
            check_context((self.driver.get)(&mut previous))?;
            check_context((self.driver.set)(self.ctx))?;
        }
        Ok(RestoreContext {
            previous: Some(previous),
            set: self.driver.set,
        })
    }

    pub fn supports(codec: VideoCodec) -> bool {
        matches!(codec, VideoCodec::H264 | VideoCodec::Hevc)
    }

    pub fn decode(&mut self, access_unit: &[u8], pts_us: i64) -> Result<Vec<DecodedFrame>> {
        self.with_context(|d| d.decode_current(access_unit, pts_us))
    }

    fn with_context<T>(&mut self, run: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        let mut guard = self.bind()?;
        let result = run(self);
        guard.restore()?;
        result
    }

    fn decode_current(&mut self, access_unit: &[u8], pts_us: i64) -> Result<Vec<DecodedFrame>> {
        let nals = split_annexb(access_unit);
        if nals.is_empty() {
            return Ok(Vec::new());
        }
        let configured = nals.iter().find_map(|n| match n.bytes {
            [0x40 | 0x42 | 0x44, 1..=7, ..] => Some(VideoCodec::Hevc),
            [header, ..] if header & 0x9f == 7 => Some(VideoCodec::H264),
            _ => None,
        });
        if let Some(codec) = configured.filter(|c| Some(*c) != self.codec) {
            self.reset()?;
            let mut params = ffi::ParserParams {
                codec: match codec {
                    VideoCodec::H264 => ffi::H264,
                    VideoCodec::Hevc => ffi::HEVC,
                },
                surfaces: 1,
                clock_rate: 1_000_000,
                user: Rc::as_ptr(&self.callbacks).cast_mut().cast(),
                sequence: Some(sequence),
                picture: Some(picture),
                display: Some(display),
                ..Default::default()
            };
            // The stable Rc allocation and callback code outlive the parser; CUVID copies params on creation.
            check(unsafe { (self.driver.parser_create)(&mut self.parser, &mut params) })?;
            self.codec = Some(codec);
        }
        let Some(codec) = self.codec else {
            return Ok(Vec::new());
        };
        let has_picture = nals.iter().any(|n| match codec {
            VideoCodec::H264 => matches!(n.bytes[0] & 31, 1..=5),
            VideoCodec::Hevc => (n.bytes[0] >> 1) & 63 < 32,
        });
        self.parse(ffi::Packet {
            flags: ffi::PACKET_TIMESTAMP
                | if has_picture {
                    ffi::PACKET_END_OF_PICTURE
                } else {
                    0
                },
            length: access_unit.len() as _,
            payload: access_unit.as_ptr(),
            pts: pts_us,
        })
    }

    pub fn drain(&mut self) -> Result<Vec<DecodedFrame>> {
        self.with_context(|d| {
            if d.codec.is_none() {
                return Ok(Vec::new());
            }
            d.parse(ffi::Packet {
                flags: ffi::PACKET_END_OF_STREAM,
                length: 0,
                payload: ptr::null(),
                pts: 0,
            })
        })
    }

    fn parse(&mut self, mut packet: ffi::Packet) -> Result<Vec<DecodedFrame>> {
        // The AU, callback state, parser and context stay live until all synchronous callbacks have returned.
        let status = unsafe { (self.driver.parse)(self.parser, &mut packet) };
        let error = self.callbacks.borrow_mut().error.take();
        if let Err(e) = error.map_or_else(|| check(status), Err) {
            self.reset()?;
            return Err(e);
        }
        Ok(std::mem::take(&mut self.callbacks.borrow_mut().frames))
    }

    pub fn flush(&mut self) -> Result<()> {
        self.with_context(Self::reset)
    }

    fn reset(&mut self) -> Result<()> {
        let failed = |cause| Error::Reset(Box::new(cause));
        self.codec = None;
        self.callbacks.borrow_mut().unmap().map_err(failed)?;
        if !self.parser.is_null() {
            // All synchronous parse callbacks have returned and the decoder's context is current.
            check(unsafe { (self.driver.parser_destroy)(self.parser) }).map_err(failed)?;
            self.parser = ptr::null_mut();
        }
        let mut state = self.callbacks.borrow_mut();
        state.frames.clear();
        state.error = None;
        state.clear_decoder().map_err(failed)
    }
}

impl Drop for NvdecDecoder {
    fn drop(&mut self) {
        if self.flush().is_err() && self.flush().is_err() {
            // CUVID may still hold mapped surfaces or call through parser userdata; keep its context, libraries and callback allocation alive.
            std::mem::forget(self.driver.libraries.take());
            std::mem::forget(Rc::clone(&self.callbacks));
            return;
        }
        // Both parser and decoder have been released from this owned context.
        let destroy = || unsafe { (self.driver.destroy)(self.ctx) };
        if destroy() != 0 {
            destroy();
        }
    }
}

struct Callbacks {
    fns: ffi::DecodeFns,
    decoder: Handle,
    width: usize,
    height: usize,
    mapped: Option<u64>,
    frames: Vec<DecodedFrame>,
    error: Option<Error>,
}

fn callback(user: Handle, run: impl FnOnce(&mut Callbacks) -> Result<i32>) -> i32 {
    // CUVID returns our Rc::as_ptr value unchanged; the parser is destroyed before this allocation.
    let cell = unsafe { &*user.cast::<RefCell<Callbacks>>() };
    let Ok(mut state) = cell.try_borrow_mut() else {
        return 0;
    };
    if state.error.is_some() {
        return 0;
    }
    match run(&mut state) {
        Ok(value) => value,
        Err(e) => {
            state.error = Some(e);
            0
        }
    }
}

unsafe extern "C" fn sequence(user: Handle, format: *mut ffi::Format) -> i32 {
    // CUVID supplies one initialized CUVIDEOFORMAT for the duration of this callback.
    callback(user, |state| state.configure(unsafe { &*format }))
}

unsafe extern "C" fn picture(user: Handle, params: *mut c_void) -> i32 {
    callback(user, |s| {
        if s.decoder.is_null() {
            return Err(Error::InvalidOutput);
        }
        // CUVID owns the opaque picture parameters; pass them unchanged to the decoder for this sequence.
        check(unsafe { (s.fns.picture)(s.decoder, params) })?;
        Ok(1)
    })
}

unsafe extern "C" fn display(user: Handle, info: *mut ffi::Display) -> i32 {
    callback(user, |s| {
        // CUVID supplies one initialized display record; no NOTIFY_EOS packet is sent.
        s.receive(unsafe { &*info })?;
        Ok(1)
    })
}

impl Callbacks {
    fn clear_decoder(&mut self) -> Result<()> {
        self.unmap()?;
        if !self.decoder.is_null() {
            // No surface remains mapped and this handle belongs to the current context.
            check(unsafe { (self.fns.destroy)(self.decoder) })?;
            self.decoder = ptr::null_mut();
        }
        Ok(())
    }

    fn configure(&mut self, f: &ffi::Format) -> Result<i32> {
        let [l, t, r, b] = f.display;
        if !(0 <= l
            && l < r
            && r <= i16::MAX.into()
            && r as u32 <= f.coded_width
            && 0 <= t
            && t < b
            && b <= i16::MAX.into()
            && b as u32 <= f.coded_height)
            || (r - l) % 2 != 0
            || (b - t) % 2 != 0
            || f.chroma != ffi::CHROMA_420
            || f.luma_depth_minus8 != 0
            || f.chroma_depth_minus8 != 0
            || f.min_surfaces == 0
        {
            return Err(Error::InvalidOutput);
        }
        self.clear_decoder()?;
        self.width = (r - l) as usize;
        self.height = (b - t) as usize;
        let mut params = ffi::DecodeParams {
            width: f.coded_width.into(),
            height: f.coded_height.into(),
            surfaces: f.min_surfaces.into(),
            codec: f.codec,
            chroma: f.chroma,
            flags: ffi::PREFER_CUVID,
            display: f.display.map(|v| v as i16),
            target_width: self.width as _,
            target_height: self.height as _,
            output_surfaces: 1,
            ..Default::default()
        };
        // The validated crop fits the coded surface; create one NV12 output with the parser's required DPB size.
        check(unsafe { (self.fns.create)(&mut self.decoder, &mut params) })?;
        Ok(f.min_surfaces.into())
    }

    fn receive(&mut self, info: &ffi::Display) -> Result<()> {
        if self.decoder.is_null() || self.mapped.is_some() {
            return Err(Error::InvalidOutput);
        }
        // All-zero is valid for these scalar, pointer and reserved fields; reserved fields must stay zero.
        let mut proc: ffi::ProcParams = unsafe { std::mem::zeroed() };
        proc.progressive = info.progressive;
        proc.top_first = info.top_first;
        proc.unpaired = i32::from(info.repeat < 0);
        let (mut device, mut pitch) = (0, 0);
        // info.index names this decoder's live display surface; map yields a device pointer, never a host slice.
        check(unsafe {
            (self.fns.map)(self.decoder, info.index, &mut device, &mut pitch, &mut proc)
        })?;
        self.mapped = Some(device);
        let frame = self.copy_nv12(device, pitch as usize, info.pts);
        self.unmap()?;
        self.frames.push(frame?);
        Ok(())
    }

    fn unmap(&mut self) -> Result<()> {
        if let Some(device) = self.mapped {
            // The stored device pointer came from mapping this decoder and is cleared only on success.
            check(unsafe { (self.fns.unmap)(self.decoder, device) })?;
            self.mapped = None;
        }
        Ok(())
    }

    fn copy_nv12(&self, device: u64, pitch: usize, pts_us: i64) -> Result<DecodedFrame> {
        let (w, h) = (self.width, self.height);
        if pitch < w || device == 0 {
            return Err(Error::InvalidOutput);
        }
        let mut nv12 = vec![0u8; pitch * (h + h / 2)];
        // The mapped NV12 surface has h luma rows plus h/2 chroma rows of identical pitch, and remains mapped during this copy.
        check(unsafe { (self.fns.copy)(nv12.as_mut_ptr().cast(), device, nv12.len()) })?;
        let (luma, chroma) = nv12.split_at(pitch * h);
        let mut y = Vec::with_capacity(w * h);
        let mut u = Vec::with_capacity(w * h / 4);
        let mut v = Vec::with_capacity(w * h / 4);
        for row in luma.chunks_exact(pitch) {
            y.extend_from_slice(&row[..w]);
        }
        for row in chroma.chunks_exact(pitch) {
            for &[cb, cr] in row[..w].as_chunks::<2>().0 {
                u.push(cb);
                v.push(cr);
            }
        }
        Ok(DecodedFrame {
            width: w as _,
            height: h as _,
            y,
            y_stride: w,
            u,
            u_stride: w / 2,
            v,
            v_stride: w / 2,
            pts_us,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::Write,
        process::{Command, Stdio},
    };

    const HEVC: &[u8] = include_bytes!("../../tests/fixtures/nvdec-320x240.265");
    const HEVC_AUS: [usize; 10] = [10223, 3837, 4136, 3614, 3673, 3709, 4003, 3505, 3595, 3371];

    fn hardware() -> Option<(std::sync::MutexGuard<'static, ()>, NvdecDecoder)> {
        static GPU: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let guard = GPU.lock().unwrap_or_else(|e| e.into_inner());
        match NvdecDecoder::open() {
            Ok(decoder) => Some((guard, decoder)),
            Err(Error::LibraryUnavailable(e)) => {
                eprintln!("SKIP NVDEC: {e}");
                None
            }
            Err(e) => panic!("NVDEC driver installed but initialization failed: {e}"),
        }
    }

    fn check_frame(f: &DecodedFrame, (w, h): (usize, usize), pts: i64, check_pattern: bool) {
        assert_eq!((f.width as usize, f.height as usize, f.pts_us), (w, h, pts));
        assert_eq!((f.y_stride, f.u_stride, f.v_stride), (w, w / 2, w / 2));
        assert_eq!(
            (f.y.len(), f.u.len(), f.v.len()),
            (w * h, w * h / 4, w * h / 4)
        );
        if check_pattern {
            for (x, expected) in [(w / 12, [81, 90, 240]), (w * 5 / 12, [210, 16, 146])] {
                let luma = (h / 2) * w + x;
                let uv = (h / 4) * (w / 2) + x / 2;
                let sample = [f.y[luma], f.u[uv], f.v[uv]];
                assert!(
                    sample
                        .into_iter()
                        .zip(expected)
                        .all(|(a, b)| a.abs_diff(b) <= 5),
                    "{sample:?} != {expected:?}"
                );
            }
        }
    }

    fn decode_stream(
        decoder: &mut NvdecDecoder,
        mut stream: &[u8],
        sizes: &[usize],
        dimensions: &[(usize, usize)],
    ) {
        assert_eq!(sizes.len(), dimensions.len());
        for (i, (&size, &dimensions)) in sizes.iter().zip(dimensions).enumerate() {
            let (au, rest) = stream.split_at(size);
            stream = rest;
            let pts = 1_234_567 + i as i64 * 33_333;
            let frames = decoder.decode(au, pts).unwrap();
            assert_eq!(frames.len(), 1, "AU {i}");
            check_frame(&frames[0], dimensions, pts, i == 0);
        }
        assert!(stream.is_empty());
    }

    #[test]
    fn fixture_moves_between_threads_and_flush_discards_reference_pictures() {
        fn is_send<T: Send>() {}
        is_send::<NvdecDecoder>();
        let Some((_gpu, mut decoder)) = hardware() else {
            return;
        };
        assert!(
            NvdecDecoder::supports(VideoCodec::H264) && NvdecDecoder::supports(VideoCodec::Hevc)
        );
        let mut decoder = std::thread::spawn(move || {
            decode_stream(&mut decoder, HEVC, &HEVC_AUS, &[(320, 240); 10]);
            decoder
        })
        .join()
        .unwrap();
        decoder.flush().unwrap();
        assert!(decoder
            .decode(&HEVC[HEVC_AUS[0]..HEVC_AUS[0] + HEVC_AUS[1]], 99)
            .unwrap()
            .is_empty());
        decode_stream(&mut decoder, HEVC, &HEVC_AUS, &[(320, 240); 10]);
    }

    #[test]
    fn separate_hevc_parameter_sets_do_not_take_picture_pts() {
        let Some((_gpu, mut decoder)) = hardware() else {
            return;
        };
        let (mut headers, mut picture) = (Vec::new(), Vec::new());
        for n in split_annexb(&HEVC[..HEVC_AUS[0]]) {
            let dst = if (n.bytes[0] >> 1) & 63 < 32 {
                &mut picture
            } else {
                &mut headers
            };
            dst.extend_from_slice(&[0, 0, 0, 1]);
            dst.extend_from_slice(n.bytes);
        }
        assert!(decoder.decode(&headers, 44).unwrap().is_empty());
        let frames = decoder.decode(&picture, 2718).unwrap();
        assert_eq!(frames.len(), 1);
        check_frame(&frames[0], (320, 240), 2718, true);
    }

    #[test]
    fn restore_failure_is_returned_to_caller() {
        extern "C" fn reject_restore(context: Handle) -> i32 {
            if context.is_null() {
                83
            } else {
                0
            }
        }
        let Some((_gpu, mut decoder)) = hardware() else {
            return;
        };
        let set = std::mem::replace(&mut decoder.driver.set, reject_restore);
        let result = decoder.decode(&[], 0);
        decoder.driver.set = set;
        assert!(matches!(result, Err(Error::Context(83))));
    }

    #[test]
    fn failed_unmap_blocks_destroy_and_can_be_retried() {
        extern "C" fn reject_unmap(_: Handle, _: u64) -> i32 {
            84
        }
        extern "C" fn simulated_map(
            _: Handle,
            _: i32,
            _: *mut u64,
            _: *mut u32,
            _: *mut ffi::ProcParams,
        ) -> i32 {
            0
        }
        extern "C" fn release_simulated_map(_: Handle, _: u64) -> i32 {
            0
        }
        let Some((_gpu, mut decoder)) = hardware() else {
            return;
        };
        decoder.decode(&HEVC[..HEVC_AUS[0]], 1).unwrap();
        let handle = decoder.callbacks.borrow().decoder;
        {
            let mut s = decoder.callbacks.borrow_mut();
            s.fns.map = simulated_map;
            s.fns.unmap = reject_unmap;
        }
        let next = &HEVC[HEVC_AUS[0]..HEVC_AUS[0] + HEVC_AUS[1]];
        assert!(
            matches!(decoder.decode(next, 2), Err(Error::Reset(cause)) if matches!(*cause, Error::Decode(84)))
        );
        assert_eq!(decoder.callbacks.borrow().decoder, handle);
        assert!(
            matches!(decoder.flush(), Err(Error::Reset(cause)) if matches!(*cause, Error::Decode(84)))
        );
        decoder.callbacks.borrow_mut().fns.unmap = release_simulated_map;
        decoder.flush().unwrap();
        assert!(decoder.callbacks.borrow().decoder.is_null());
    }

    #[test]
    fn drop_retries_failed_surface_release() {
        thread_local! { static ATTEMPTS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) }; }
        extern "C" fn retry(_: Handle, device: u64) -> i32 {
            if device != 42 {
                return 91;
            }
            ATTEMPTS.with(|n| {
                let first = n.get() == 0;
                n.set(n.get() + 1);
                i32::from(first)
            })
        }
        let Some((_gpu, decoder)) = hardware() else {
            return;
        };
        decoder.callbacks.borrow_mut().mapped = Some(42);
        decoder.callbacks.borrow_mut().fns.unmap = retry;
        drop(decoder);
        assert_eq!(ATTEMPTS.get(), 2);
    }

    #[test]
    fn drop_after_two_failed_releases_leaks_instead_of_destroying_context() {
        thread_local! {
            static UNMAPS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
            static DESTROYS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
        }
        extern "C" fn reject(_: Handle, _: u64) -> i32 {
            UNMAPS.set(UNMAPS.get() + 1);
            91
        }
        extern "C" fn destroy(_: Handle) -> i32 {
            DESTROYS.set(DESTROYS.get() + 1);
            0
        }
        let Some((_gpu, mut decoder)) = hardware() else {
            return;
        };
        decoder.decode(&HEVC[..HEVC_AUS[0]], 1).unwrap();
        let callbacks = Rc::downgrade(&decoder.callbacks);
        decoder.callbacks.borrow_mut().mapped = Some(42);
        decoder.callbacks.borrow_mut().fns.unmap = reject;
        decoder.driver.destroy = destroy;
        drop(decoder);
        assert_eq!((UNMAPS.get(), DESTROYS.get()), (2, 0));
        assert_eq!(callbacks.upgrade().unwrap().borrow().mapped, Some(42));
    }

    #[test]
    fn destroy_failures_preserve_handles_for_retry() {
        extern "C" fn reject(_: Handle) -> i32 {
            85
        }
        let Some((_gpu, mut d)) = hardware() else {
            return;
        };
        d.decode(&HEVC[..HEVC_AUS[0]], 1).unwrap();
        let parser = d.parser;
        let decoder = d.callbacks.borrow().decoder;
        let destroy = std::mem::replace(&mut d.driver.parser_destroy, reject);
        let result = d.flush();
        d.driver.parser_destroy = destroy;
        assert!(matches!(result, Err(Error::Reset(cause)) if matches!(*cause, Error::Decode(85))));
        assert_eq!(d.parser, parser);
        let destroy = std::mem::replace(&mut d.callbacks.borrow_mut().fns.destroy, reject);
        let result = d.flush();
        d.callbacks.borrow_mut().fns.destroy = destroy;
        assert!(matches!(result, Err(Error::Reset(cause)) if matches!(*cause, Error::Decode(85))));
        assert_eq!(d.callbacks.borrow().decoder, decoder);
        d.flush().unwrap();
    }

    #[test]
    fn garbage_then_idr_recovers() {
        let Some((_gpu, mut decoder)) = hardware() else {
            return;
        };
        let idr = &HEVC[..HEVC_AUS[0]];
        assert_eq!(decoder.decode(idr, 42).unwrap().len(), 1);
        for garbage in [&[0xff; 32][..], &[0, 0, 1, 0xff, 0, 0xff, 0xff]] {
            assert!(decoder
                .decode(garbage, 55)
                .ok()
                .is_none_or(|frames| frames.is_empty()));
        }
        let frames = decoder.decode(idr, 67).unwrap();
        assert_eq!(frames.len(), 1);
        check_frame(&frames[0], (320, 240), 67, true);
    }

    #[test]
    fn missing_library_names_both_drivers() {
        let missing = Path::new("/does/not/exist/leftcar-driver.so");
        let result = NvdecDecoder::open_with_libraries(&[missing], &[missing]);
        assert!(
            matches!(result, Err(Error::LibraryUnavailable(e)) if e.contains("libcuda.so.1") && e.contains("libnvcuvid.so.1"))
        );
    }

    fn encode(codec: &str, size: &str, seconds: &str) -> Option<Vec<u8>> {
        let mut cmd = Command::new("ffmpeg");
        cmd.args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            &format!("testsrc2=size={size}:rate=30"),
            "-t",
            seconds,
            "-c:v",
            &format!("{codec}_nvenc"),
        ]);
        if codec == "h264" {
            cmd.args(["-profile:v", "baseline"]);
        }
        let result = cmd
            .args([
                "-preset", "p4", "-tune", "ll", "-bf", "0", "-g", "30", "-f", codec, "pipe:1",
            ])
            .output();
        if let Err(e) = &result {
            if e.kind() == std::io::ErrorKind::NotFound {
                eprintln!("SKIP NVDEC dynamic fixture: ffmpeg not on PATH");
                return None;
            }
        }
        let out = result.unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        Some(out.stdout)
    }

    fn probe(codec: &str, stream: &[u8]) -> (Vec<usize>, usize) {
        let mut child = Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-f",
                codec,
                "-count_frames",
                "-show_entries",
                "packet=size:stream=nb_read_frames",
                "-of",
                "default=nw=1",
                "pipe:0",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(stream).unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success());
        let text = std::str::from_utf8(&out.stdout).unwrap();
        let values = |key| {
            text.lines()
                .filter_map(move |line| line.strip_prefix(key))
                .map(|v| v.parse::<usize>().unwrap())
        };
        (
            values("size=").collect(),
            values("nb_read_frames=").next().unwrap(),
        )
    }

    fn round_trip(codec: &str) {
        let Some((_gpu, mut decoder)) = hardware() else {
            return;
        };
        let Some(bytes) = encode(codec, "1280x720", "2") else {
            return;
        };
        let (sizes, count) = probe(codec, &bytes);
        assert_eq!(count, 60);
        decode_stream(&mut decoder, &bytes, &sizes, &vec![(1280, 720); count]);
    }

    #[test]
    fn eos_delivers_both_delayed_b_frame_outputs() {
        let Some((_gpu, mut decoder)) = hardware() else {
            return;
        };
        let out = Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=320x240:rate=30",
                "-frames:v",
                "16",
                "-c:v",
                "libx264",
                "-x264-params",
                "bframes=2:b-adapt=0",
                "-f",
                "h264",
                "pipe:1",
            ])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let (sizes, count) = probe("h264", &out.stdout);
        let mut rest = out.stdout.as_slice();
        let mut pts = Vec::new();
        for (i, size) in sizes.into_iter().enumerate() {
            let (au, tail) = rest.split_at(size);
            pts.extend(
                decoder
                    .decode(au, i as i64)
                    .unwrap()
                    .into_iter()
                    .map(|f| f.pts_us),
            );
            rest = tail;
        }
        assert_eq!((count, pts.len()), (16, 14));
        let delayed = decoder.drain().unwrap();
        assert_eq!(delayed.len(), 2);
        pts.extend(delayed.into_iter().map(|f| f.pts_us));
        pts.sort_unstable();
        assert_eq!(pts, (0..16).collect::<Vec<_>>());
    }

    #[test]
    fn nvenc_hevc_round_trip() {
        round_trip("hevc");
    }
    #[test]
    fn nvenc_avc_round_trip() {
        round_trip("h264");
    }
    #[test]
    fn new_hevc_sequence_changes_resolution_on_first_idr() {
        let Some((_gpu, mut decoder)) = hardware() else {
            return;
        };
        let Some(mut bytes) = encode("hevc", "640x360", "1") else {
            return;
        };
        bytes.extend(encode("hevc", "1280x720", "1").unwrap());
        let (sizes, count) = probe("hevc", &bytes);
        assert_eq!(count, 60);
        let dimensions = [[(640, 360); 30], [(1280, 720); 30]].concat();
        decode_stream(&mut decoder, &bytes, &sizes, &dimensions);
    }
}
