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
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver},
        Arc, Mutex,
    },
    thread,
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
    fn name_key(&self) -> String {
        format!("desktop.computerName.{}", self.target())
    }
    pub fn remember_name(&self, dir: &Path) -> Result<(), String> {
        if self.name != self.host {
            EnginePorts::open(dir)
                .map_err(msg)?
                .core
                .store
                .set(&self.name_key(), self.name.clone())
                .map_err(msg)?;
        }
        Ok(())
    }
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
        .map(|e| {
            let mut c = Computer {
                name: e.name.unwrap_or_else(|| e.host.clone()),
                host: e.host,
                port: e.port,
            };
            if let Some(name) = ports.core.store.get(&c.name_key()).map_err(msg)? {
                c.name = name;
            }
            Ok::<_, String>(c)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut last = ports.last_target().map_err(msg)?.map(|t| {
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
    if let Some(c) = &mut last {
        if c.name == c.host {
            if let Some(name) = ports.core.store.get(&c.name_key()).map_err(msg)? {
                c.name = name;
            }
        }
    }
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
                if let Some(name) = p.computer_name {
                    Computer {
                        name,
                        host: t.host.clone(),
                        port: t.port,
                    }
                    .remember_name(dir)?;
                }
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
        Err(reason) => {
            eprintln!("leftcar-viewer: NVDEC unavailable ({reason}); using OpenH264");
            software().map(|d| ("OpenH264", d))
        }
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
/// A hardware decoder that silently stalls must not leave the picture empty:
/// the software decoder takes over after this many access units without a
/// frame, or after this long without the first one.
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

#[derive(Clone, Debug)]
pub struct Display {
    pub source_id: Option<String>,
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
    pub input_drops: u32,
}
pub enum Notice {
    Pending,
    Paired(String, u16),
    Rejected,
    Catalog(Vec<Display>),
    Started {
        generation: u64,
        session: u32,
        width: u32,
        height: u32,
        fps: u32,
    },
    Reconfigured(u32, u32, u32, u32),
    Input(bool),
    Stats(Stats),
    InputDropped(u32),
    Ended(String),
    Recovery(Option<String>),
    Failure(String),
}
#[cfg(all(test, target_os = "linux", target_pointer_width = "64"))]
mod tests {
    use super::*;
    use viewer_decoder::DesktopDecodeError::{Init, LibraryUnavailable};

    #[test]
    fn any_nvdec_open_failure_opens_the_software_decoder() {
        let selected = prefer_nvdec(|| Err(LibraryUnavailable("test".into())), || Ok(42));
        assert_eq!(selected.unwrap(), ("OpenH264", 42));
        let selected = prefer_nvdec(|| Err(Init(100)), || Ok(42));
        assert_eq!(selected.unwrap(), ("OpenH264", 42));
        let both: Result<(&str, u8), _> = prefer_nvdec(|| Err(Init(1)), || Err(Init(2)));
        assert!(matches!(both, Err(Init(2))));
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
    ReleaseControl,
    Input(InputEvent),
    Presented,
}
static LIVE_ENGINES: Mutex<Vec<Arc<DesktopViewerHandle>>> = Mutex::new(Vec::new());

const _: fn() = || {
    fn assert_sync<T: Sync>() {}
    assert_sync::<DesktopViewerHandle>();
};

/// Stops every engine from a non-UI thread. An obscured window gets no frame
/// events, so the UI-driven close may never run; engine threads stop on their
/// own and the viewer must not outlive the Host that opened it. Returns true
/// once every engine has been shut down within `deadline`.
pub fn shutdown_every_engine(deadline: Duration) -> bool {
    let handles: Vec<Arc<DesktopViewerHandle>> = LIVE_ENGINES
        .lock()
        .unwrap()
        .iter()
        .map(Arc::clone)
        .collect();
    for handle in &handles {
        let _ = handle.send(ViewerCommand::Disconnect);
        let _ = handle.send(ViewerCommand::Shutdown);
    }
    let until = Instant::now() + deadline;
    while !LIVE_ENGINES.lock().unwrap().is_empty() {
        if Instant::now() >= until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    true
}

pub struct Bridge {
    pub decoder_name: Option<&'static str>,
    pub decoder_fell_back: Arc<AtomicBool>,
    handle: Arc<DesktopViewerHandle>,
    pub notices: Receiver<Notice>,
    latest: Arc<Mutex<Option<Picture>>>,
    worker_done: Receiver<()>,
}
impl Bridge {
    pub fn new(
        dir: &Path,
        computer: &Computer,
        ctx: &Context,
        viewport: egui::ViewportId,
    ) -> Result<Self, String> {
        let micros = Arc::new(AtomicU64::new(0));
        let decoder = (viewport != egui::ViewportId::ROOT)
            .then(open_decoder)
            .transpose()
            .map_err(msg)?;
        let decoder_name = decoder.as_ref().map(|(name, _)| *name);
        let decoder_fell_back = Arc::new(AtomicBool::new(false));
        let mut handle = start(
            dir,
            &computer.host,
            computer.port,
            decoder.map(|(_, decoder)| {
                Box::new(GuardedDecoder {
                    decoder: Box::new(TimedDecoder {
                        decoder,
                        micros: micros.clone(),
                    }),
                    micros: micros.clone(),
                    silent: 0,
                    silent_since: None,
                    fell_back: decoder_fell_back.clone(),
                    attempted: false,
                }) as Box<dyn FrameDecoder>
            }),
        )?;
        let rx = std::mem::take(&mut handle.events);
        let handle = Arc::new(handle);
        LIVE_ENGINES.lock().unwrap().push(handle.clone());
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
                    paint.request_repaint_of(viewport)
                }
            }
        });
        let paint = ctx.clone();
        let (finished, worker_done) = mpsc::channel();
        let endpoint = HostTarget {
            host: computer.host.clone(),
            port: computer.port,
        };
        let registered = handle.clone();
        thread::spawn(move || {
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
                                    source_id: d.source_id,
                                    index: d.index.try_into().ok()?,
                                    name: d.name,
                                    width: d.width.try_into().ok()?,
                                    height: d.height.try_into().ok()?,
                                })
                            })
                            .collect(),
                    ),
                    ViewerEvent::StreamStarted {
                        session,
                        width,
                        height,
                        fps,
                    } => {
                        generation += 1;
                        Notice::Started {
                            generation,
                            session,
                            width,
                            height,
                            fps,
                        }
                    }
                    ViewerEvent::Reconfigured {
                        session,
                        width,
                        height,
                        fps,
                    } => Notice::Reconfigured(session, width, height, fps),
                    ViewerEvent::Stats(s) => Notice::Stats(Stats {
                        rtt: s.rtt_ms,
                        aus: s.access_units,
                        gaps: s.frame_gaps,
                        input_drops: s.reliable_input_drops,
                    }),
                    ViewerEvent::InputStatus { enabled } => Notice::Input(enabled),
                    ViewerEvent::InputDropped { count } => Notice::InputDropped(count),
                    ViewerEvent::Terminated { reason } => Notice::Ended(reason),
                    ViewerEvent::RecoveryPending { host, detail } => {
                        if host != endpoint {
                            continue;
                        }
                        Notice::Recovery(detail)
                    }
                    ViewerEvent::Error(e) => Notice::Failure(e.to_string()),
                };
                if tx.send(notice).is_err() {
                    break;
                }
                paint.request_repaint_of(viewport)
            }
            let _ = finished.send(());
            LIVE_ENGINES
                .lock()
                .unwrap()
                .retain(|live| !Arc::ptr_eq(live, &registered));
        });
        Ok(Self {
            decoder_name,
            decoder_fell_back,
            handle,
            notices,
            latest,
            worker_done,
        })
    }
    #[cfg(test)]
    pub fn test_worker(dir: &Path) -> (Self, mpsc::Sender<Notice>, mpsc::Sender<()>) {
        let (tx, notices) = mpsc::channel();
        let (done, worker_done) = mpsc::channel();
        (
            Self {
                decoder_name: None,
                decoder_fell_back: Arc::new(AtomicBool::new(false)),
                handle: Arc::new(start(dir, "127.0.0.1", 1, None).unwrap()),
                notices,
                latest: Default::default(),
                worker_done,
            },
            tx,
            done,
        )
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
                        source: d
                            .source_id
                            .map_or(SourceSelector::Index(d.index), SourceSelector::Id),
                        width: even(d.width),
                        height: even(d.height),
                        fps,
                    }
                }
                Action::Control => ViewerCommand::RequestControl,
                Action::ReleaseControl => ViewerCommand::ReleaseControl,
                Action::Presented => ViewerCommand::FramePresented,
                Action::Input(e) => ViewerCommand::SendInput(e),
            })
            .map_err(msg)
    }
    pub fn close(&mut self) {
        LIVE_ENGINES
            .lock()
            .unwrap()
            .retain(|live| !Arc::ptr_eq(live, &self.handle));
        let _ = self.handle.send(ViewerCommand::Disconnect);
        let _ = self.handle.send(ViewerCommand::Shutdown);
        let _ = self.worker_done.recv_timeout(Duration::from_secs(3));
    }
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

#[cfg(test)]
mod shutdown_tests {
    use super::*;

    #[test]
    fn shutdown_every_engine_stops_engines_without_the_ui_thread() {
        let dir = std::env::temp_dir().join(format!("leftcar-shutdown-{}", std::process::id()));
        let ctx = Context::default();
        let computer = Computer {
            name: "Nowhere".into(),
            host: "127.0.0.1".into(),
            port: 1,
        };
        let mut bridge = Bridge::new(&dir, &computer, &ctx, egui::ViewportId::ROOT).unwrap();
        assert_eq!(LIVE_ENGINES.lock().unwrap().len(), 1);
        assert!(shutdown_every_engine(Duration::from_secs(3)));
        assert!(bridge
            .worker_done
            .recv_timeout(Duration::from_secs(3))
            .is_ok());
        bridge.close();
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[cfg(test)]
mod computer_tests {
    use super::*;

    #[test]
    fn code_paired_computer_reopens_with_its_name_not_address() {
        let dir =
            std::env::temp_dir().join(format!("leftcar-computer-name-{}", std::process::id()));
        let c = Computer {
            name: "Studio".into(),
            host: "127.0.0.1".into(),
            port: 8045,
        };
        let ports = EnginePorts::open(&dir).unwrap();
        ports
            .core
            .store
            .set(
                "desktop.lastTarget",
                r#"{"host":"127.0.0.1","port":8045}"#.into(),
            )
            .unwrap();
        c.remember_name(&dir).unwrap();
        assert_eq!(saved(&dir).unwrap().1, Some(c));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
