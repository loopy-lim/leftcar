#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod nvdec;
use crate::{
    cli::Pair,
    i18n::Lang,
    video::{self, Plane},
};
use egui::{ColorImage, Context};
use std::{
    path::Path,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use viewer_decoder::OpenH264Decoder;
pub use viewer_desktop::InputEvent;
use viewer_desktop::{
    AccessUnit, DecodedFrame, DecoderConfig, DesktopViewer, DesktopViewerHandle, EngineOptions,
    EnginePorts, FrameDecoder, HostTarget, PairingState, SourceSelector, ViewerCommand,
    ViewerEvent,
};
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Computer {
    pub name: String,
    pub host: String,
    pub port: u16,
}
impl Computer {
    pub fn target(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}
pub fn saved(dir: &Path) -> Result<(Vec<Computer>, Option<Computer>), String> {
    let ports = EnginePorts::open(dir).map_err(msg)?;
    let entries = ports
        .core
        .recent
        .entries()
        .map_err(msg)?
        .into_iter()
        .filter(|e| e.host_key.is_some())
        .map(|e| Computer {
            name: e.name.unwrap_or_else(|| e.host.clone()),
            host: e.host,
            port: e.port,
        })
        .collect::<Vec<_>>();
    let last = ports.last_target().map_err(msg)?.map(|t| {
        entries
            .iter()
            .find(|e| e.host == t.host && e.port == t.port)
            .cloned()
            .unwrap_or_else(|| Computer {
                name: t.host.clone(),
                host: t.host,
                port: t.port,
            })
    });
    Ok((entries, last))
}
fn msg(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn start(
    dir: &Path,
    host: &str,
    port: u16,
    decoder: Option<Box<dyn FrameDecoder>>,
) -> Result<DesktopViewerHandle, String> {
    let ports = EnginePorts::open(dir).map_err(msg)?;
    Ok(DesktopViewer::start(
        EngineOptions {
            target: HostTarget {
                host: host.into(),
                port,
            },
            decoder,
        },
        ports,
    ))
}
pub fn pair_cli(dir: &Path, p: Pair, lang: Lang) -> Result<(), String> {
    let h = start(dir, &p.host, p.port, None)?;
    h.send(ViewerCommand::PairByCode {
        code: p.code,
        device_name: p.name,
    })
    .map_err(msg)?;
    loop {
        match h
            .events
            .recv_timeout(Duration::from_secs(150))
            .map_err(msg)?
        {
            ViewerEvent::Pairing(PairingState::Paired(t)) => {
                println!("paired {}:{}", t.host, t.port);
                return Ok(());
            }
            ViewerEvent::Pairing(PairingState::Pending) => println!("{}", lang.wait()),
            ViewerEvent::Pairing(PairingState::Rejected) => return Err(lang.invalid().into()),
            ViewerEvent::Error(e) => return Err(e.to_string()),
            _ => {}
        }
    }
}
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
fn prefer_nvdec<T>(
    hardware: impl FnOnce() -> Result<T, viewer_decoder::DesktopDecodeError>,
    software: impl FnOnce() -> Result<T, viewer_decoder::DesktopDecodeError>,
) -> Result<(&'static str, T), viewer_decoder::DesktopDecodeError> {
    match hardware() {
        Ok(d) => Ok(("NVDEC", d)),
        Err(viewer_decoder::DesktopDecodeError::LibraryUnavailable(_)) => {
            software().map(|d| ("OpenH264", d))
        }
        Err(e) => Err(e),
    }
}
fn open_decoder(
) -> Result<(&'static str, Box<dyn FrameDecoder>), viewer_decoder::DesktopDecodeError> {
    let software = || OpenH264Decoder::open().map(|d| Box::new(d) as Box<dyn FrameDecoder>);
    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    {
        prefer_nvdec(
            || viewer_decoder::NvdecDecoder::open().map(|d| Box::new(nvdec::Nvdec(d)) as _),
            software,
        )
    }
    #[cfg(not(all(target_os = "linux", target_pointer_width = "64")))]
    software().map(|d| ("OpenH264", d))
}
struct TimedDecoder {
    decoder: Result<Box<dyn FrameDecoder>, String>,
    micros: Arc<AtomicU64>,
}
impl FrameDecoder for TimedDecoder {
    fn supports(&self, codec: viewer_desktop::VideoCodec) -> bool {
        self.decoder
            .as_ref()
            .map_or(codec == viewer_desktop::VideoCodec::H264, |d| {
                d.supports(codec)
            })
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
        let inner = self
            .decoder
            .as_mut()
            .map_err(|e| viewer_desktop::DecodeFailure::Fatal(e.clone()))?;
        let start = Instant::now();
        let frames = inner.decode_checked(au, config)?;
        self.micros
            .store(start.elapsed().as_micros() as u64, Ordering::Relaxed);
        Ok(frames)
    }
    fn reset_checked(&mut self) -> Result<(), viewer_desktop::DecodeFailure> {
        self.decoder
            .as_mut()
            .map_err(|e| viewer_desktop::DecodeFailure::Fatal(e.clone()))?
            .reset_checked()
    }
    fn flush(&mut self) {
        if let Ok(d) = &mut self.decoder {
            d.flush()
        }
    }
}
#[derive(Clone, Debug)]
pub struct Display {
    pub index: u32,
    pub name: String,
    pub width: u32,
    pub height: u32,
}
#[derive(Default)]
pub struct Stats {
    pub rtt: Option<u64>,
    pub aus: u64,
    pub gaps: u32,
}
pub enum Notice {
    Pending,
    Paired(String, u16),
    Rejected,
    Catalog(Vec<Display>),
    Started(u64),
    Input(bool),
    Stats(Stats),
    Ended(String),
    Failure(String),
}
#[cfg(all(test, target_os = "linux", target_pointer_width = "64"))]
mod tests {
    use super::*;
    use viewer_decoder::DesktopDecodeError::{Init, LibraryUnavailable};

    #[test]
    fn nvdec_unavailable_opens_software_decoder() {
        let selected = prefer_nvdec(|| Err(LibraryUnavailable("test".into())), || Ok(42));
        assert_eq!(selected.unwrap(), ("OpenH264", 42));
        assert!(matches!(
            prefer_nvdec(|| Err(Init(1)), || Ok(42)),
            Err(Init(1))
        ));
    }
}
pub struct Picture {
    pub generation: u64,
    pub image: ColorImage,
    pub decode_ms: f64,
}
pub enum Action {
    Pair(String),
    PairLink(String),
    Connect,
    Open(Display, u32),
    Control,
    Input(InputEvent),
    Presented,
    Stop,
}
pub struct Bridge {
    pub decoder_name: Option<&'static str>,
    handle: DesktopViewerHandle,
    pub notices: Receiver<Notice>,
    latest: Arc<Mutex<Option<Picture>>>,
    worker: Option<JoinHandle<()>>,
}
impl Bridge {
    pub fn new(dir: &Path, computer: &Computer, ctx: &Context) -> Result<Self, String> {
        let micros = Arc::new(AtomicU64::new(0));
        let decoder = open_decoder();
        let decoder_name = decoder.as_ref().ok().map(|(name, _)| *name);
        let mut handle = start(
            dir,
            &computer.host,
            computer.port,
            Some(Box::new(TimedDecoder {
                decoder: decoder.map(|(_, d)| d).map_err(msg),
                micros: micros.clone(),
            })),
        )?;
        let rx = std::mem::take(&mut handle.events);
        let (tx, notices) = mpsc::channel();
        let (video_tx, vid) = mpsc::sync_channel::<()>(1);
        let pending = Arc::new(Mutex::new(None::<(u64, DecodedFrame)>));
        let queued = pending.clone();
        let latest: Arc<Mutex<Option<Picture>>> = Default::default();
        let slot = latest.clone();
        let paint = ctx.clone();
        thread::spawn(move || {
            for () in vid {
                let Some((generation, f)) = queued.lock().unwrap().take() else {
                    continue;
                };
                let plane = |data, stride| Plane { data, stride };
                if let Some(image) = video::convert(
                    [f.width as usize, f.height as usize],
                    [
                        plane(&f.y, f.y_stride),
                        plane(&f.u, f.u_stride),
                        plane(&f.v, f.v_stride),
                    ],
                ) {
                    *slot.lock().unwrap() = Some(Picture {
                        generation,
                        image,
                        decode_ms: micros.load(Ordering::Relaxed) as f64 / 1000.,
                    });
                    paint.request_repaint()
                }
            }
        });
        let paint = ctx.clone();
        let worker = thread::spawn(move || {
            let mut generation = 0;
            while let Ok(e) = rx.recv() {
                let notice = match e {
                    ViewerEvent::Frame(f) => {
                        *pending.lock().unwrap() = Some((generation, f));
                        let _ = video_tx.try_send(());
                        continue;
                    }
                    ViewerEvent::AccessUnit(_) | ViewerEvent::DecoderConfig(_) => continue,
                    ViewerEvent::Pairing(p) => match p {
                        PairingState::Pending => Notice::Pending,
                        PairingState::Paired(t) => Notice::Paired(t.host, t.port),
                        PairingState::Rejected => Notice::Rejected,
                    },
                    ViewerEvent::Catalog(c) => Notice::Catalog(
                        c.displays
                            .into_iter()
                            .filter_map(|d| {
                                Some(Display {
                                    index: d.index.try_into().ok()?,
                                    name: d.name,
                                    width: d.width.try_into().ok()?,
                                    height: d.height.try_into().ok()?,
                                })
                            })
                            .collect(),
                    ),
                    ViewerEvent::StreamStarted { .. } => {
                        generation += 1;
                        Notice::Started(generation)
                    }
                    ViewerEvent::Stats(s) => Notice::Stats(Stats {
                        rtt: s.rtt_ms,
                        aus: s.access_units,
                        gaps: s.frame_gaps,
                    }),
                    ViewerEvent::InputStatus { enabled } => Notice::Input(enabled),
                    ViewerEvent::Terminated { reason } => Notice::Ended(reason),
                    ViewerEvent::Error(e) => Notice::Failure(e.to_string()),
                };
                if tx.send(notice).is_err() {
                    break;
                }
                paint.request_repaint()
            }
        });
        Ok(Self {
            decoder_name,
            handle,
            notices,
            latest,
            worker: Some(worker),
        })
    }
    pub fn picture(&self) -> Option<Picture> {
        self.latest.lock().unwrap().take()
    }
    pub fn send(&self, a: Action) -> Result<(), String> {
        self.handle
            .send(match a {
                Action::Pair(code) => ViewerCommand::PairByCode {
                    code,
                    device_name: "Leftcar desktop".into(),
                },
                Action::PairLink(payload) => ViewerCommand::PairWithQr { payload },
                Action::Connect => ViewerCommand::Connect,
                Action::Open(d, fps) => {
                    let scale = (1920. / d.width.max(1) as f64)
                        .min(1080. / d.height.max(1) as f64)
                        .min(1.);
                    let even = |n: u32| ((n as f64 * scale) as u32 & !1).max(2);
                    ViewerCommand::StartStream {
                        source: SourceSelector::Index(d.index),
                        width: even(d.width),
                        height: even(d.height),
                        fps,
                    }
                }
                Action::Control => ViewerCommand::RequestControl,
                Action::Presented => ViewerCommand::FramePresented,
                Action::Input(e) => ViewerCommand::SendInput(e),
                Action::Stop => ViewerCommand::StopStream,
            })
            .map_err(msg)
    }
    pub fn close(&mut self) {
        let _ = self.handle.send(ViewerCommand::Shutdown);
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}
