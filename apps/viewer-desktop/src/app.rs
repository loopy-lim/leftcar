mod control;
mod pages;
use control::Control;
mod stream;
use crate::{
    cli::Options,
    discovery::Discovery,
    engine_bridge::{self, Action, Bridge, Computer, Display, Notice, Stats},
    i18n::Lang,
    input::Capture,
};
use egui::{Color32, Context, Rect, TextureHandle, TextureOptions};
use std::{path::PathBuf, time::Instant};
#[derive(PartialEq, Eq, Clone, Copy)]
enum Page {
    Home,
    Add,
    Displays,
    Stream,
}
#[derive(Default)]
struct Form {
    focus_next: Option<&'static str>,
    manual: bool,
    host: String,
    port: String,
    code: String,
    link_mode: bool,
    link: String,
    chosen: Option<Computer>,
}
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Preferences {
    light: bool,
}
pub struct App {
    dir: PathBuf,
    lang: Lang,
    page: Page,
    form: Form,
    known: Vec<Computer>,
    computer: Option<Computer>,
    discovery: Option<Discovery>,
    bridge: Option<Bridge>,
    displays: Vec<Display>,
    selected: Option<Display>,
    display_errors: std::collections::BTreeMap<u32, String>,
    auto_open: Option<u32>,
    busy: Option<&'static str>,
    error: Option<String>,
    prefs: Preferences,
    stream: Stream,
}
struct Stream {
    fps: u32,
    restart: bool,
    generation: u64,
    texture: Option<TextureHandle>,
    picture: Option<Rect>,
    control: Control,
    controls_height: f32,
    capture: Capture,
    diagnostics: bool,
    stats: Stats,
    frames: u32,
    since: Instant,
    actual_fps: f64,
    decode_ms: f64,
    upload_ms: f64,
}
impl Default for Stream {
    fn default() -> Self {
        Self {
            fps: 30,
            restart: false,
            generation: 0,
            texture: None,
            picture: None,
            control: Default::default(),
            controls_height: 41.,
            capture: Default::default(),
            diagnostics: false,
            stats: Default::default(),
            frames: 0,
            since: Instant::now(),
            actual_fps: 0.,
            decode_ms: 0.,
            upload_ms: 0.,
        }
    }
}
impl App {
    pub fn new(o: Options, ctx: &Context) -> Self {
        let prefs: Preferences = std::fs::read(o.dir.join("appearance.json"))
            .ok()
            .and_then(|v| serde_json::from_slice(&v).ok())
            .unwrap_or_default();
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert(
            "hangul".into(),
            egui::FontData::from_static(include_bytes!("../assets/korean.otf")).into(),
        );
        for family in fonts.families.values_mut() {
            family.push("hangul".into())
        }
        ctx.set_fonts(fonts);
        theme(ctx, prefs.light);
        let mut a = Self {
            dir: o.dir,
            lang: o.lang,
            page: Page::Home,
            form: Default::default(),
            known: vec![],
            computer: None,
            discovery: None,
            bridge: None,
            displays: vec![],
            selected: None,
            display_errors: Default::default(),
            auto_open: o.open,
            busy: None,
            error: None,
            prefs,
            stream: Default::default(),
        };
        match engine_bridge::saved(&a.dir) {
            Ok((known, last)) => {
                a.known = known;
                if let Some(c) = last {
                    if !a.known.contains(&c) {
                        a.known.push(c.clone())
                    }
                    if a.auto_open.is_some() {
                        a.connect(c, ctx)
                    }
                } else if a.auto_open.take().is_some() {
                    a.error = Some(
                        a.lang
                            .text("먼저 컴퓨터를 추가해 주세요.", "Add a computer first.")
                            .into(),
                    )
                }
            }
            Err(e) => a.error = Some(e),
        }
        a
    }
    fn send(&mut self, action: Action) {
        if let Some(e) = self.bridge.as_ref().and_then(|b| b.send(action).err()) {
            self.error = Some(e);
            self.busy = None
        }
    }
    fn attach(&mut self, c: Computer, ctx: &Context) -> bool {
        self.error = None;
        self.bridge = None;
        self.selected = None;
        self.displays.clear();
        self.display_errors.clear();
        match Bridge::new(&self.dir, &c, ctx) {
            Ok(b) => {
                self.bridge = Some(b);
                self.computer = Some(c);
                true
            }
            Err(e) => {
                self.error = Some(e);
                false
            }
        }
    }
    fn connect(&mut self, c: Computer, ctx: &Context) {
        if self.attach(c, ctx) {
            self.catalog()
        }
    }
    fn catalog(&mut self) {
        self.page = Page::Displays;
        self.discovery = None;
        self.busy = Some(self.lang.text("화면을 찾는 중…", "Finding displays…"));
        self.error = None;
        self.send(Action::Connect)
    }
    fn open(&mut self, d: Display) {
        self.error = None;
        self.busy = Some(self.lang.text("화면 여는 중…", "Opening display…"));
        self.display_errors.remove(&d.index);
        self.selected = Some(d.clone());
        self.send(Action::Open(d, self.stream.fps))
    }
    fn add(&mut self, ctx: &Context) {
        self.page = Page::Add;
        self.form = Form {
            port: "7777".into(),
            ..Form::default()
        };
        self.bridge = None;
        self.busy = None;
        self.error = None;
        match Discovery::start(ctx) {
            Ok(d) => self.discovery = Some(d),
            Err(e) => {
                self.error = Some(format!(
                    "{}: {e}",
                    self.lang.text(
                        "주변 검색 실패 · 주소로 연결하세요",
                        "Discovery unavailable · Connect by address"
                    )
                ))
            }
        }
    }
    fn home(&mut self) {
        self.bridge = None;
        self.discovery = None;
        self.busy = None;
        self.error = None;
        self.selected = None;
        self.auto_open = None;
        self.page = Page::Home;
    }
    fn notices(&mut self, ctx: &Context) {
        while let Some(n) = self.bridge.as_ref().and_then(|b| b.notices.try_recv().ok()) {
            match n {
                Notice::Pending => self.busy = Some(self.lang.wait()),
                Notice::Rejected => {
                    self.error=Some(self.lang.text("컴퓨터에서 연결 요청을 거절했습니다. 새 연결 링크로 다시 시도해 주세요.","Request declined. Try again with a new pairing link.").into());
                    self.busy = None
                }
                Notice::Paired(host, port) => {
                    if let Some(c) = &mut self.computer {
                        if c.host != host {
                            c.name = host.clone();
                            c.host = host
                        }
                        c.port = port;
                        self.known.retain(|k| k.host != c.host || k.port != c.port);
                        self.known.insert(0, c.clone());
                    }
                    self.form = Default::default();
                    self.catalog()
                }
                Notice::Catalog(ds) => {
                    self.displays = ds;
                    self.busy = None;
                    if let Some(i) = self.auto_open.take() {
                        if let Some(d) = self.displays.iter().find(|d| d.index == i) {
                            self.open(d.clone())
                        } else {
                            self.error = Some(format!(
                                "{}: {i}",
                                self.lang.text("열 수 없는 화면", "Display unavailable")
                            ))
                        }
                    }
                }
                Notice::Started(generation) => {
                    self.busy = None;
                    self.page = Page::Stream;
                    self.stream = Stream {
                        generation,
                        fps: self.stream.fps,
                        diagnostics: self.stream.diagnostics,
                        ..Default::default()
                    }
                }
                Notice::Stats(stats) => self.stream.stats = stats,
                Notice::Input(on) => {
                    if on {
                        self.stream.control = Control::On;
                    } else if matches!(self.stream.control, Control::On) {
                        self.release();
                        self.stream.control = Control::Off;
                    }
                }
                Notice::Failure(e) => {
                    self.busy = None;
                    let reason = self.problem(e);
                    if self.page == Page::Stream
                        && matches!(self.stream.control, Control::Pending(_))
                    {
                        self.stream.control = Control::Failed(reason);
                    } else if self.page == Page::Displays {
                        let failed = self
                            .auto_open
                            .take()
                            .or(self.selected.as_ref().map(|d| d.index));
                        if let Some(i) =
                            failed.filter(|i| self.displays.iter().any(|d| d.index == *i))
                        {
                            self.display_errors.insert(i, reason);
                        } else {
                            self.error = Some(reason);
                        }
                    } else {
                        self.error = Some(reason);
                    }
                }
                Notice::Ended(reason) => {
                    self.page = Page::Displays;
                    self.busy = None;
                    self.stream.picture = None;
                    self.stream.texture = None;
                    self.stream.control = Control::Off;
                    self.stream.capture = Default::default();
                    if self.stream.restart && reason == "stopped" {
                        self.stream.restart = false;
                        if let Some(d) = self.selected.clone() {
                            self.open(d)
                        }
                    } else {
                        let previous = self.error.take().filter(|_| reason == "stopped");
                        let reason = previous.unwrap_or_else(|| self.problem(reason));
                        if let Some(d) = &self.selected {
                            self.display_errors.insert(d.index, reason);
                        } else {
                            self.error = Some(reason);
                        }
                        self.stream.restart = false
                    }
                }
            }
        }
        if self.page != Page::Stream {
            return;
        }
        if let Some(frame) = self
            .bridge
            .as_ref()
            .and_then(Bridge::picture)
            .filter(|f| self.stream.generation == f.generation)
        {
            let now = Instant::now();
            match &mut self.stream.texture {
                Some(t) => t.set(frame.image, TextureOptions::LINEAR),
                None => {
                    self.stream.texture = Some(ctx.load_texture(
                        "leftcar-picture",
                        frame.image,
                        TextureOptions::LINEAR,
                    ))
                }
            };
            self.stream.upload_ms = now.elapsed().as_secs_f64() * 1000.;
            self.stream.decode_ms = frame.decode_ms;
            self.stream.frames += 1;
            self.send(Action::Presented)
        }
        let elapsed = self.stream.since.elapsed().as_secs_f64();
        if elapsed >= 1. {
            self.stream.actual_fps = f64::from(self.stream.frames) / elapsed;
            self.stream.frames = 0;
            self.stream.since = Instant::now()
        }
    }
    fn problem(&self, reason: String) -> String {
        self.lang.problem(
            reason,
            self.bridge.as_ref().and_then(|b| b.decoder_name) == Some("OpenH264"),
        )
    }
    fn release(&mut self) {
        let bridge = self.bridge.as_ref();
        self.stream.capture.release(&mut |e| {
            if let Some(b) = bridge {
                let _ = b.send(Action::Input(e));
            }
        })
    }
}
fn theme(ctx: &Context, light: bool) {
    let mut visuals = if light {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    if !light {
        visuals.panel_fill = Color32::from_rgb(24, 27, 32);
        visuals.widgets.inactive.bg_fill = Color32::from_rgb(46, 51, 59);
        visuals.widgets.inactive.weak_bg_fill = visuals.widgets.inactive.bg_fill;
        visuals.override_text_color = Some(Color32::from_rgb(228, 232, 237));
    }
    ctx.set_visuals(visuals);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(10., 10.);
        s.spacing.button_padding = egui::vec2(12., 7.);
        s.spacing.interact_size.y = 33.;
        s.text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(16.));
        s.text_styles
            .insert(egui::TextStyle::Button, egui::FontId::proportional(15.));
    });
}
impl eframe::App for App {
    fn raw_input_hook(&mut self, ctx: &Context, raw: &mut egui::RawInput) {
        if self.page != Page::Stream
            || !matches!(self.stream.control, Control::On)
            || (raw.focused && egui::Popup::is_any_open(ctx))
        {
            return;
        }
        if let (Some(r), Some(b)) = (self.stream.picture, &self.bridge) {
            self.stream.capture.route(raw, r, |e| {
                let _ = b.send(Action::Input(e));
            })
        }
    }
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.notices(ctx);
        if self.page == Page::Stream {
            self.stream_page(ctx)
        } else {
            self.library(ctx)
        }
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        if let Some(b) = &mut self.bridge {
            b.close()
        }
    }
}
