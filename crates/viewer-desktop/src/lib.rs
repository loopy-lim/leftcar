mod control;
mod events;
mod inputs;
mod peer;
pub use events::EventReceiver;
use events::Events;
use inputs::Inputs;
mod frames;
mod media;
#[cfg(not(target_os = "android"))]
mod openh264;
mod store;
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
pub use store::{EnginePorts, ViewerUdpPorts};
use viewer_app_core::pairing::CancelToken;
pub use viewer_app_core::{control::records::CatalogView, pairing::HostEndpoint as HostTarget};
pub use viewer_decoder::VideoCodec;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecoderConfig {
    pub generation: u64,
    pub codec: VideoCodec,
    pub vps: Option<Vec<u8>>,
    pub sps: Option<Vec<u8>>,
    pub pps: Option<Vec<u8>>,
}
impl DecoderConfig {
    fn from_wire(cfg: viewer_decoder::CodecConfig, generation: u64) -> Self {
        Self {
            generation,
            codec: cfg.codec,
            vps: cfg.vps,
            sps: cfg.sps,
            pps: cfg.pps,
        }
    }
    pub fn requires_decoder_reset(&self, current: Option<&Self>) -> bool {
        current != Some(self)
    }
    pub fn is_complete(&self) -> bool {
        self.sps.is_some()
            && self.pps.is_some()
            && (self.codec == VideoCodec::H264 || self.vps.is_some())
    }
}

pub struct EngineOptions {
    pub target: HostTarget,
    pub decoder: Option<Box<dyn FrameDecoder>>,
}
#[derive(Clone, Debug)]
pub enum SourceSelector {
    Index(u32),
    Id(String),
}
pub enum ViewerCommand {
    PairByCode {
        code: String,
        device_name: String,
    },
    PairWithQr {
        payload: String,
    },
    Connect,
    StartStream {
        source: SourceSelector,
        width: u32,
        height: u32,
        fps: u32,
    },
    Reconfigure {
        width: u32,
        height: u32,
        fps: u32,
    },
    RequestControl,
    ReleaseControl,
    FramePresented,
    SendInput(InputEvent),
    StopStream,
    Disconnect,
    Shutdown,
}
#[derive(Clone, Debug)]
pub enum InputEvent {
    PointerMove {
        x: u16,
        y: u16,
        buttons: u32,
    },
    PointerButton {
        x: u16,
        y: u16,
        button: u8,
        down: bool,
    },
    Scroll {
        h: i32,
        v: i32,
    },
    Key {
        key_code: u16,
        meta_state: u32,
        down: bool,
        repeat: u16,
    },
    Text(String),
    ReleaseAll,
}
#[derive(Debug)]
pub enum PairingState {
    Pending,
    Paired(HostTarget),
    Rejected,
}
#[derive(Debug)]
pub enum ViewerEvent {
    Pairing(PairingState),
    Catalog(Box<CatalogView>),
    RecoveryPending {
        host: HostTarget,
        detail: Option<String>,
    },
    StreamStarted {
        session: u32,
        width: u32,
        height: u32,
        fps: u32,
    },
    Reconfigured {
        session: u32,
        width: u32,
        height: u32,
        fps: u32,
    },
    DecoderConfig(DecoderConfig),
    AccessUnit(AccessUnit),
    Frame(DecodedFrame),
    Stats(StreamStats),
    InputStatus {
        enabled: bool,
    },
    InputDropped {
        count: u32,
    },
    Terminated {
        reason: String,
    },
    Error(EngineError),
}
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("{0}")]
    State(String),
    #[error("{codec} 스트림은 지원하지 않습니다. 이 빌드는 H.264만 디코딩합니다.")]
    UnsupportedCodec { codec: &'static str },
    #[error("unauthorized: 다시 페어링해 주세요.")]
    Unauthorized,
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Pair(#[from] viewer_app_core::pairing::PairingError),
    #[error(transparent)]
    Store(#[from] viewer_app_core::pairing::StoreError),
    #[error(transparent)]
    Session(#[from] viewer_app_core::session::SessionError),
    #[error(transparent)]
    Control(#[from] viewer_app_core::control::ControlError),
}
#[derive(Clone, Debug)]
pub struct AccessUnit {
    pub generation: u64,
    pub pts_us: i64,
    pub keyframe: bool,
    pub data: Vec<u8>,
}
#[derive(Clone, Debug)]
pub struct DecodedFrame {
    pub generation: u64,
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
pub enum DecodeFailure {
    #[error("{0}")]
    AccessUnit(String),
    #[error("{0}")]
    Fatal(String),
    #[error("{0:?} stream not supported")]
    Unsupported(VideoCodec),
}
thread_local! {
    static LEGACY_RESET_ERROR: std::cell::Cell<Option<DecodeFailure>> = const { std::cell::Cell::new(None) };
}
pub trait FrameDecoder: Send + 'static {
    fn supports(&self, _codec: VideoCodec) -> bool {
        true
    }
    fn decode_checked(
        &mut self,
        au: &AccessUnit,
        config: Option<&DecoderConfig>,
    ) -> Result<Vec<DecodedFrame>, DecodeFailure> {
        self.decode(au, config).map_err(DecodeFailure::AccessUnit)
    }
    fn decode(
        &mut self,
        au: &AccessUnit,
        config: Option<&DecoderConfig>,
    ) -> Result<Vec<DecodedFrame>, String>;
    fn reset_checked(&mut self) -> Result<(), DecodeFailure> {
        LEGACY_RESET_ERROR.set(None);
        self.flush();
        LEGACY_RESET_ERROR.take().map_or(Ok(()), Err)
    }
    fn flush(&mut self);
}
#[derive(Clone, Debug, Default)]
pub struct StreamStats {
    pub datagrams: u64,
    pub access_units: u64,
    pub au_event_drops: u64,
    pub keyframes: u64,
    pub max_gap_ms: f64,
    pub avg_gap_ms: f64,
    pub frame_gaps: u32,
    pub incomplete_aus: u32,
    pub decoder_drops: u32,
    pub reliable_input_drops: u32,
    pub feedback_sent: u64,
    pub naks_sent: u64,
    pub rtt_ms: Option<u64>,
}

type Submitted = (ViewerCommand, Option<Arc<CancelToken>>);
pub struct DesktopViewerHandle {
    commands: mpsc::SyncSender<Submitted>,
    inputs: Inputs,
    pairing: Mutex<Option<Arc<CancelToken>>>,
    pub events: EventReceiver,
}
impl DesktopViewerHandle {
    pub fn try_recv_event(&self) -> Result<ViewerEvent, mpsc::TryRecvError> {
        self.events.try_recv()
    }
    pub fn send(&self, command: ViewerCommand) -> Result<(), EngineError> {
        match command {
            ViewerCommand::FramePresented => {
                self.inputs.presented();
                return Ok(());
            }
            ViewerCommand::SendInput(event) => {
                return self.inputs.input(event);
            }
            _ => {}
        }
        let mut active = self.pairing.lock().unwrap();
        let pairing = matches!(
            command,
            ViewerCommand::PairByCode { .. } | ViewerCommand::PairWithQr { .. }
        );
        if pairing || matches!(command, ViewerCommand::Shutdown | ViewerCommand::Disconnect) {
            if let Some(token) = active.take() {
                token.cancel();
            }
        }
        let token = pairing.then(CancelToken::new);
        if pairing {
            *active = token.clone();
        }
        self.commands
            .send((command, token))
            .map_err(|_| EngineError::State("viewer has stopped".into()))
    }
}
impl Drop for DesktopViewerHandle {
    fn drop(&mut self) {
        let _ = self.send(ViewerCommand::Shutdown);
    }
}
pub struct DesktopViewer;
impl DesktopViewer {
    pub fn start(options: EngineOptions, ports: EnginePorts) -> DesktopViewerHandle {
        let (commands, rx) = mpsc::sync_channel(32);
        let (events, event_rx) = Events::channel();
        let inputs = Inputs::default();
        let sink = inputs.clone();
        thread::spawn(move || control::run(options, ports, rx, events, sink));
        DesktopViewerHandle {
            commands,
            inputs,
            pairing: Mutex::default(),
            events: event_rx,
        }
    }
}
