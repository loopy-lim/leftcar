use super::{decoder, keys::Key, msg, viewer::build_core_ports};
use nsh_core::{element::ImageSrc, prelude::*};
use serde::Deserialize;
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc, LazyLock, Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc::RecvTimeoutError,
    },
    time::{Duration, Instant},
};
use viewer_desktop::{
    DecodedFrame, DesktopViewer, DesktopViewerHandle, EngineOptions, EnginePorts, HostTarget,
    InputEvent, SourceSelector, ViewerCommand, ViewerEvent,
};
use yuv::{YuvPlanarImage, YuvRange, YuvStandardMatrix, yuv420_to_rgba};

#[derive(Clone, Default, Debug, JsObject)]
pub struct StreamState {
    pub width: u32,
    pub height: u32,
    pub enabled: bool,
    pub pending: bool,
    pub error: Option<String>,
    pub decoder: String,
    pub rtt_ms: Option<u32>,
    pub decode_us: Option<u32>,
    pub frame_gaps: u32,
    pub input_drops: u32,
}

type SpareBuffer = Arc<Mutex<Option<Vec<u8>>>>;

struct Picture {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
    spare: SpareBuffer,
}

impl AsRef<[u8]> for Picture {
    fn as_ref(&self) -> &[u8] {
        &self.pixels
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        if let Ok(mut slot) = self.spare.try_lock()
            && slot.is_none()
        {
            *slot = Some(std::mem::take(&mut self.pixels));
        }
    }
}

impl Picture {
    fn decode(frame: DecodedFrame, spare: &SpareBuffer) -> Result<Self, String> {
        let (width, height) = (frame.width, frame.height);
        if width == 0 || height == 0 || width > 8192 || height > 8192 || width * height > 16_777_216
        {
            return Err("Invalid picture dimensions".into());
        }
        let mut pixels = spare.lock().unwrap().take().unwrap_or_default();
        pixels.resize((width * height * 4) as usize, 0);
        let planes = YuvPlanarImage {
            width,
            height,
            y_plane: &frame.y,
            y_stride: frame.y_stride.try_into().map_err(msg)?,
            u_plane: &frame.u,
            u_stride: frame.u_stride.try_into().map_err(msg)?,
            v_plane: &frame.v,
            v_stride: frame.v_stride.try_into().map_err(msg)?,
        };
        yuv420_to_rgba(
            &planes,
            &mut pixels,
            width * 4,
            YuvRange::Limited,
            YuvStandardMatrix::Bt709,
        )
        .map_err(msg)?;
        Ok(Self {
            width,
            height,
            pixels,
            spare: spare.clone(),
        })
    }
}

#[cfg(test)]
#[test]
fn software_h264_picture_is_opaque_white() {
    use viewer_desktop::{AccessUnit, FrameDecoder};
    let Ok(mut decoder) = viewer_decoder::OpenH264Decoder::open() else {
        return;
    };
    let au = AccessUnit {
        generation: 1,
        pts_us: 0,
        keyframe: true,
        data: vec![
            0, 0, 0, 1, 103, 66, 192, 10, 218, 37, 176, 17, 0, 0, 3, 0, 1, 0, 0, 3, 0, 2, 143, 18,
            38, 160, 0, 0, 0, 1, 104, 206, 15, 200, 0, 0, 1, 101, 136, 132, 58, 38, 40, 0, 8, 246,
            73, 215, 94,
        ],
    };
    let frame = FrameDecoder::decode(&mut decoder, &au, None)
        .unwrap()
        .pop()
        .unwrap();
    let picture = Picture::decode(frame, &SpareBuffer::default()).unwrap();
    assert_eq!((picture.width, picture.height), (32, 32));
    assert!(
        picture
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| p[0..3].iter().all(|v| *v >= 250) && p[3] == 255)
    );
}

#[cfg(test)]
#[test]
fn pixels_are_recycled_only_after_the_last_image_reference_is_gone() {
    let spare = SpareBuffer::default();
    let picture = Picture {
        width: 1,
        height: 1,
        pixels: vec![1, 2, 3, 255],
        spare: spare.clone(),
    };
    let address = picture.pixels.as_ptr();
    let src = ImageSrc::rgba(1, 1, picture);
    let displayed = src.clone();
    drop(src);
    assert!(spare.lock().unwrap().is_none());
    drop(displayed);
    assert_eq!(spare.lock().unwrap().as_ref().unwrap().as_ptr(), address);
}

#[derive(Default)]
struct Session {
    engine: Option<Arc<DesktopViewerHandle>>,
    state: StreamState,
    picture: Option<Picture>,
    requested: Option<Instant>,
}

#[derive(Default)]
struct Stream {
    session: Mutex<Session>,
    closed: AtomicBool,
}

static STREAMS: LazyLock<Mutex<HashMap<u32, Arc<Stream>>>> = LazyLock::new(Default::default);
static NEXT: AtomicU32 = AtomicU32::new(1);

fn stream(id: u32) -> Result<Arc<Stream>, String> {
    STREAMS
        .lock()
        .unwrap()
        .get(&id)
        .cloned()
        .ok_or_else(|| "Stream closed".into())
}

pub fn open(
    dir: PathBuf,
    host: String,
    port: u16,
    source_id: Option<String>,
    index: u32,
) -> Result<u32, String> {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let stream = Arc::new(Stream::default());
    STREAMS.lock().unwrap().insert(id, stream.clone());
    let target = HostTarget { host, port };
    let source = source_id.map_or(SourceSelector::Index(index), SourceSelector::Id);
    if let Err(error) = std::thread::Builder::new()
        .name(format!("viewer-{id}"))
        .spawn(move || {
            let result = run(&stream, dir, target, source);
            let mut session = stream.session.lock().unwrap();
            session.state = StreamState {
                error: result.err(),
                ..Default::default()
            };
            session.picture = None;
            let engine = session.engine.take();
            drop(session);
            drop(engine);
        })
    {
        close(id);
        return Err(msg(error));
    }
    Ok(id)
}

fn run(
    stream: &Stream,
    dir: PathBuf,
    target: HostTarget,
    source: SourceSelector,
) -> Result<(), String> {
    let ports = EnginePorts::from_core(build_core_ports(&dir)).map_err(msg)?;
    let (metrics, decoder) = decoder::open()?;
    let mut engine = DesktopViewer::start(
        EngineOptions {
            target,
            decoder: Some(decoder),
        },
        ports,
    );
    let events = std::mem::take(&mut engine.events);
    let engine = Arc::new(engine);
    stream.session.lock().unwrap().engine = Some(engine.clone());
    engine.send(ViewerCommand::Connect).map_err(msg)?;
    let start = Instant::now();
    let spare = SpareBuffer::default();
    let mut waiting = true;
    while !stream.closed.load(Ordering::Acquire) {
        if waiting && start.elapsed() > Duration::from_secs(20) {
            return Err("First frame timeout".into());
        }
        match events.recv_timeout(Duration::from_millis(40)) {
            Ok(ViewerEvent::Catalog(catalog)) => {
                let display = catalog
                    .displays
                    .iter()
                    .find(|d| match &source {
                        SourceSelector::Id(id) => d.source_id.as_ref() == Some(id),
                        SourceSelector::Index(index) => d.index == i64::from(*index),
                    })
                    .ok_or("Display no longer shared")?;
                let scale = (1920.0 / display.width as f64)
                    .min(1080.0 / display.height as f64)
                    .min(1.0);
                let dimension = |value: i64| ((value as f64 * scale) as u32).max(2) & !1;
                if stream.closed.load(Ordering::Acquire) {
                    break;
                }
                engine
                    .send(ViewerCommand::StartStream {
                        source: source.clone(),
                        width: dimension(display.width),
                        height: dimension(display.height),
                        fps: 60,
                    })
                    .map_err(msg)?;
            }
            Ok(ViewerEvent::Frame(frame)) => {
                let picture = Picture::decode(frame, &spare)?;
                let mut session = stream.session.lock().unwrap();
                session.state.width = picture.width;
                session.state.height = picture.height;
                if waiting {
                    session.state.decoder = metrics.name().into();
                }
                session.picture = Some(picture);
                waiting = false;
            }
            Ok(ViewerEvent::Stats(stats)) => {
                let mut session = stream.session.lock().unwrap();
                let state = &mut session.state;
                state.rtt_ms = stats.rtt_ms.and_then(|ms| u32::try_from(ms).ok());
                state.frame_gaps = stats.frame_gaps;
                state.input_drops = stats.reliable_input_drops;
                if !waiting {
                    state.decoder = metrics.name().into();
                    state.decode_us = u32::try_from(metrics.micros.load(Ordering::Relaxed)).ok();
                }
            }
            Ok(ViewerEvent::InputStatus { enabled }) => {
                let mut session = stream.session.lock().unwrap();
                session.state.enabled = enabled;
                session.state.pending = false;
                session.requested = None;
            }
            Ok(ViewerEvent::Terminated { reason }) => return Err(reason),
            Ok(ViewerEvent::Error(error)) => return Err(msg(error)),
            Err(RecvTimeoutError::Disconnected) => return Err("Stream disconnected".into()),
            _ => {}
        }
    }
    let _ = engine.send(ViewerCommand::SendInput(InputEvent::ReleaseAll));
    Ok(())
}

pub fn state(id: u32) -> Result<StreamState, String> {
    let stream = stream(id)?;
    let mut s = stream.session.lock().unwrap();
    if s.requested
        .is_some_and(|at| at.elapsed() > Duration::from_secs(60))
    {
        s.state.pending = false;
        s.requested = None;
    }
    Ok(s.state.clone())
}

pub fn control(id: u32, enable: bool) -> Result<(), String> {
    let stream = stream(id)?;
    let mut s = stream.session.lock().unwrap();
    if s.state.width == 0 || s.state.pending || enable == s.state.enabled {
        return Ok(());
    }
    let engine = s.engine.as_ref().ok_or("Stream closed")?;
    let command = if enable {
        ViewerCommand::RequestControl
    } else {
        engine
            .send(ViewerCommand::SendInput(InputEvent::ReleaseAll))
            .map_err(msg)?;
        ViewerCommand::ReleaseControl
    };
    engine.send(command).map_err(msg)?;
    s.state.pending = true;
    s.requested = Some(Instant::now());
    Ok(())
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum Input {
    Move { x: u16, y: u16, buttons: u32 },
    Button { x: u16, y: u16, down: bool },
    Wheel { h: i32, v: i32 },
    Key(Key),
    Release,
}

pub fn input(id: u32, raw: &str) -> Result<(), String> {
    let stream = stream(id)?;
    let s = stream.session.lock().unwrap();
    if !s.state.enabled || s.state.pending || s.state.width == 0 {
        return Ok(());
    }
    let event = match serde_json::from_str::<Input>(raw).map_err(msg)? {
        Input::Move { x, y, buttons } => InputEvent::PointerMove { x, y, buttons },
        Input::Button { x, y, down } => InputEvent::PointerButton {
            x,
            y,
            button: 1,
            down,
        },
        Input::Wheel { h, v } => InputEvent::Scroll { h, v },
        Input::Key(key) => match key.input() {
            Some(event) => event,
            None => return Ok(()),
        },
        Input::Release => InputEvent::ReleaseAll,
    };
    s.engine
        .as_ref()
        .ok_or("Stream closed")?
        .send(ViewerCommand::SendInput(event))
        .map_err(msg)
}

pub fn close(id: u32) {
    if let Some(stream) = STREAMS.lock().unwrap().remove(&id) {
        stream.closed.store(true, Ordering::Release);
    }
}

#[derive(Debug, Clone, PartialEq, Props)]
pub struct RemotePictureProps {
    /// Session returned by openStream.
    pub stream_id: Prop<u32>,
}

/// Displays the latest decoded frame without passing pixels through JS.
#[component]
pub fn RemotePicture(props: RemotePictureProps, _cx: Scope<NoEvent>) -> impl IntoElement {
    let src = signal(ImageSrc::from(""));
    effect(move || {
        let Ok(stream) = stream(props.stream_id.get()) else {
            return;
        };
        let timer = set_interval(Duration::from_millis(8), move || {
            let mut session = stream.session.lock().unwrap();
            let Some(frame) = session.picture.take() else {
                return;
            };
            let engine = session.engine.clone();
            drop(session);
            src.set(ImageSrc::rgba(frame.width, frame.height, frame));
            if let Some(engine) = engine {
                let _ = engine.send(ViewerCommand::FramePresented);
            }
        });
        cleanup(move || timer.cancel());
    });
    image(move || src.get())
        .object_fit(nsh_core::ResizeMode::Contain)
        .fade_duration(0.0)
        .w_full()
        .h_full()
}
