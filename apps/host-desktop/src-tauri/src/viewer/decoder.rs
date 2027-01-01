#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod nvdec;
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod vaapi;
use super::msg;
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use viewer_decoder::OpenH264Decoder;
use viewer_desktop::{AccessUnit, DecodedFrame, DecoderConfig, FrameDecoder};
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
fn prefer_hardware(
    nvdec: impl FnOnce() -> Result<Box<dyn FrameDecoder>, viewer_decoder::DesktopDecodeError>,
    vaapi: impl FnOnce() -> Result<Box<dyn FrameDecoder>, viewer_decoder::DesktopDecodeError>,
    software: impl FnOnce() -> Result<Box<dyn FrameDecoder>, viewer_decoder::DesktopDecodeError>,
) -> Result<(&'static str, Box<dyn FrameDecoder>), viewer_decoder::DesktopDecodeError> {
    let nvdec_error = match nvdec() {
        Ok(decoder) => return Ok(("NVDEC", decoder)),
        Err(error) => error,
    };
    match vaapi() {
        Ok(decoder) => Ok(("VAAPI", decoder)),
        Err(vaapi_error) => {
            eprintln!(
                "leftcar-viewer: NVDEC unavailable ({nvdec_error}); VAAPI unavailable ({vaapi_error}); using OpenH264"
            );
            software().map(|decoder| ("OpenH264", decoder))
        }
    }
}
fn open_decoder(
) -> Result<(&'static str, Box<dyn FrameDecoder>), viewer_decoder::DesktopDecodeError> {
    let software = || OpenH264Decoder::open().map(|d| Box::new(d) as Box<dyn FrameDecoder>);
    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    {
        prefer_hardware(
            || viewer_decoder::NvdecDecoder::open().map(|d| Box::new(nvdec::Nvdec(d)) as _),
            || viewer_decoder::VaapiDecoder::open().map(|d| Box::new(vaapi::Vaapi(d)) as _),
            software,
        )
    }
    #[cfg(not(all(target_os = "linux", target_pointer_width = "64")))]
    software().map(|d| ("OpenH264", d))
}
struct TimedDecoder {
    decoder: Box<dyn FrameDecoder>,
    micros: Arc<AtomicU64>,
}
impl FrameDecoder for TimedDecoder {
    fn supports(&self, codec: viewer_desktop::VideoCodec) -> bool {
        self.decoder.supports(codec)
    }
    fn decode(
        &mut self,
        au: &AccessUnit,
        config: Option<&DecoderConfig>,
    ) -> Result<Vec<DecodedFrame>, String> {
        self.decode_checked(au, config).map_err(msg)
    }
    fn decode_checked(
        &mut self,
        au: &AccessUnit,
        config: Option<&DecoderConfig>,
    ) -> Result<Vec<DecodedFrame>, viewer_desktop::DecodeFailure> {
        let start = Instant::now();
        let frames = self.decoder.decode_checked(au, config)?;
        self.micros
            .store(start.elapsed().as_micros() as u64, Ordering::Relaxed);
        Ok(frames)
    }
    fn reset_checked(&mut self) -> Result<(), viewer_desktop::DecodeFailure> {
        self.decoder.reset_checked()
    }
    fn flush(&mut self) {
        self.decoder.flush()
    }
}
pub const SILENT_ACCESS_UNITS: u32 = 60;
pub const SILENT_FIRST_FRAME: Duration = Duration::from_secs(3);

struct GuardedDecoder {
    decoder: Box<dyn FrameDecoder>,
    micros: Arc<AtomicU64>,
    silent: u32,
    silent_since: Option<Instant>,
    fell_back: Arc<AtomicBool>,
    attempted: bool,
}
impl GuardedDecoder {
    fn stalled(&self) -> bool {
        self.silent >= SILENT_ACCESS_UNITS
            || self
                .silent_since
                .is_some_and(|since| since.elapsed() >= SILENT_FIRST_FRAME)
    }
}
impl FrameDecoder for GuardedDecoder {
    fn supports(&self, codec: viewer_desktop::VideoCodec) -> bool {
        self.decoder.supports(codec)
    }
    fn decode(
        &mut self,
        au: &AccessUnit,
        config: Option<&DecoderConfig>,
    ) -> Result<Vec<DecodedFrame>, String> {
        self.decode_checked(au, config).map_err(msg)
    }
    fn decode_checked(
        &mut self,
        au: &AccessUnit,
        config: Option<&DecoderConfig>,
    ) -> Result<Vec<DecodedFrame>, viewer_desktop::DecodeFailure> {
        let result = self.decoder.decode_checked(au, config);
        if result.as_ref().is_ok_and(|f| !f.is_empty()) {
            self.silent = 0;
            self.silent_since = None;
        } else {
            self.silent += 1;
            self.silent_since.get_or_insert_with(Instant::now);
        }
        if self.stalled() && !self.attempted {
            self.attempted = true;
            if let Ok(software) = OpenH264Decoder::open() {
                eprintln!(
                    "leftcar-viewer: decoder produced no frame for {SILENT_ACCESS_UNITS} access units or {SILENT_FIRST_FRAME:?}; switching to OpenH264"
                );
                self.decoder = Box::new(TimedDecoder {
                    decoder: Box::new(software),
                    micros: self.micros.clone(),
                });
                self.silent = 0;
                self.fell_back.store(true, Ordering::Relaxed);
                return Err(viewer_desktop::DecodeFailure::AccessUnit(
                    "decoder produced no frame; switched to OpenH264".into(),
                ));
            }
        }
        result
    }
    fn reset_checked(&mut self) -> Result<(), viewer_desktop::DecodeFailure> {
        self.decoder.reset_checked()
    }
    fn flush(&mut self) {
        self.decoder.flush()
    }
}

#[derive(Default)]
pub struct Metrics {
    pub micros: Arc<AtomicU64>,
    fell_back: Arc<AtomicBool>,
    name: &'static str,
}
impl Metrics {
    pub fn name(&self) -> String {
        if self.fell_back.load(Ordering::Relaxed) {
            format!("{} → OpenH264", self.name)
        } else {
            self.name.to_string()
        }
    }
}
pub fn open() -> Result<(Metrics, Box<dyn FrameDecoder>), String> {
    let (name, decoder) = open_decoder().map_err(msg)?;
    let metrics = Metrics {
        name,
        ..Default::default()
    };
    let timed = Box::new(TimedDecoder {
        decoder,
        micros: metrics.micros.clone(),
    });
    let decoder: Box<dyn FrameDecoder> = if matches!(name, "NVDEC" | "VAAPI") {
        Box::new(GuardedDecoder {
            decoder: timed,
            micros: metrics.micros.clone(),
            silent: 0,
            silent_since: None,
            fell_back: metrics.fell_back.clone(),
            attempted: false,
        })
    } else {
        timed
    };
    Ok((metrics, decoder))
}
#[cfg(test)]
mod guarded_decoder_tests {
    use super::*;

    struct Silent;
    impl FrameDecoder for Silent {
        fn decode(
            &mut self,
            _: &AccessUnit,
            _: Option<&DecoderConfig>,
        ) -> Result<Vec<DecodedFrame>, String> {
            Ok(vec![])
        }
        fn flush(&mut self) {}
    }

    #[test]
    fn silent_decoder_switches_to_software_once_and_recovers_with_a_keyframe() {
        // The fallback opens the system OpenH264 runtime; without it there is no switch to assert.
        if OpenH264Decoder::open().is_err() {
            return;
        }
        let fell_back = Arc::new(AtomicBool::new(false));
        let mut guarded = GuardedDecoder {
            decoder: Box::new(Silent),
            micros: Arc::new(AtomicU64::new(0)),
            silent: 0,
            silent_since: None,
            fell_back: fell_back.clone(),
            attempted: false,
        };
        let au = AccessUnit {
            pts_us: 0,
            keyframe: true,
            generation: 1,
            data: vec![],
        };
        guarded.silent = 1;
        guarded.silent_since = Some(Instant::now() - SILENT_FIRST_FRAME);
        assert!(guarded.stalled(), "no first frame within the time bound");
        guarded.silent = 0;
        guarded.silent_since = None;
        for _ in 0..SILENT_ACCESS_UNITS - 1 {
            assert!(guarded.decode_checked(&au, None).unwrap().is_empty());
            assert!(!guarded.stalled());
        }
        assert!(!fell_back.load(Ordering::Relaxed));
        let switched = guarded.decode_checked(&au, None);
        assert!(matches!(
            switched,
            Err(viewer_desktop::DecodeFailure::AccessUnit(_))
        ));
        assert!(fell_back.load(Ordering::Relaxed));
        assert!(guarded.decode_checked(&au, None).is_ok());
    }
}
