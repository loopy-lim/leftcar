mod control;
mod pages;
mod stream;
mod windows;
use crate::{
    attach::{Snapshot, View},
    cli::Options,
    discovery::Discovery,
    engine_bridge::{self, Action, Bridge, Computer, Display, Notice},
    i18n::Lang,
};
use egui::{Color32, Context, Rect, ViewportCommand, ViewportId};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{mpsc::Receiver, Arc, Mutex},
};
use stream::StreamWindow;

#[derive(PartialEq, Eq, Clone, Copy)]
enum Page {
    Home,
    Add,
    Displays,
}
#[derive(Default)]
struct Form {
    focus_next: Option<&'static str>,
    manual: bool,
    computer_name: String,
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

#[derive(Default)]
struct Closing(Vec<Receiver<()>>);
impl Closing {
    fn retire(&mut self, mut bridge: Bridge) {
        self.start(move || bridge.close());
    }
    fn start(&mut self, close: impl FnOnce() + Send + 'static) {
        self.0
            .retain(|job| matches!(job.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty)));
        let (done, wait) = std::sync::mpsc::channel();
        self.0.push(wait);
        std::thread::spawn(move || {
            close();
            let _ = done.send(());
        });
    }
    fn finish(&mut self, bound: std::time::Duration) {
        let until = std::time::Instant::now() + bound;
        for job in self.0.drain(..) {
            let _ = job.recv_timeout(until.saturating_duration_since(std::time::Instant::now()));
        }
    }
}

struct Message {
    ko: String,
    en: String,
}
impl Message {
    fn new(f: impl Fn(Lang) -> String) -> Self {
        Self {
            ko: f(Lang::Ko),
            en: f(Lang::En),
        }
    }
    fn text(&self, l: Lang) -> &str {
        if l == Lang::Ko {
            &self.ko
        } else {
            &self.en
        }
    }
}
impl From<String> for Message {
    fn from(s: String) -> Self {
        Self {
            ko: s.clone(),
            en: s,
        }
    }
}

pub struct App {
    dir: PathBuf,
    lang: Lang,
    view: View,
    settings: Option<Receiver<Snapshot>>,
    page: Page,
    form: Form,
    known: Vec<Computer>,
    computer: Option<Computer>,
    discovery: Option<Discovery>,
    bridge: Option<Bridge>,
    displays: Vec<Display>,
    auto_open: Option<u32>,
    busy: Option<Message>,
    error: Option<Message>,
    recovery: Option<Message>,
    prefs: Preferences,
    windows: HashMap<ViewportId, Arc<Mutex<StreamWindow>>>,
    store: windows::Store,
    closing: Closing,
}
impl App {
    pub fn new(o: Options, ctx: &Context, settings: Option<Receiver<Snapshot>>) -> Self {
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
            store: windows::Store::load(&o.dir),
            closing: Closing::default(),
            windows: HashMap::new(),
            dir: o.dir,
            lang: o.lang,
            view: View::default(),
            settings,
            page: Page::Home,
            form: Default::default(),
            known: vec![],
            computer: None,
            discovery: None,
            bridge: None,
            displays: vec![],
            auto_open: o.open,
            busy: None,
            error: None,
            recovery: None,
            prefs,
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
                    a.error = Some(Message::new(|l| {
                        l.text("먼저 컴퓨터를 추가해 주세요.", "Add a computer first.")
                            .into()
                    }));
                }
            }
            Err(e) => a.error = Some(e.into()),
        }
        a
    }
    fn send(&mut self, action: Action) {
        if let Some(e) = self.bridge.as_ref().and_then(|b| b.send(action).err()) {
            self.error = Some(e.into());
            self.busy = None
        }
    }
    fn attach(&mut self, c: Computer, ctx: &Context) -> bool {
        self.error = None;
        self.recovery = None;
        self.bridge = None;
        self.displays.clear();
        match Bridge::new(&self.dir, &c, ctx, ViewportId::ROOT) {
            Ok(b) => {
                self.bridge = Some(b);
                self.computer = Some(c);
                true
            }
            Err(e) => {
                self.error = Some(e.into());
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
        self.busy = Some(Message::new(|l| {
            l.text("화면을 찾는 중…", "Finding displays…").into()
        }));
        self.error = None;
        self.send(Action::Connect)
    }
    fn open(&mut self, d: Display, ctx: &Context) {
        let Some(c) = self.computer.clone() else {
            return;
        };
        let key = windows::key(&c, &d);
        let id = ViewportId::from_hash_of(&key);
        if self.windows.contains_key(&id) {
            ctx.send_viewport_cmd_to(id, ViewportCommand::Focus);
            return;
        }
        let layout = self.store.get(&key);
        let window = StreamWindow::new(c, d, &self.dir, layout, self.view, ctx);
        self.windows.insert(id, Arc::new(Mutex::new(window)));
    }
    fn add(&mut self, ctx: &Context) {
        self.page = Page::Add;
        self.form = Form {
            port: "7777".into(),
            ..Default::default()
        };
        self.bridge = None;
        self.busy = None;
        self.error = None;
        match Discovery::start(ctx) {
            Ok(d) => self.discovery = Some(d),
            Err(e) => {
                self.error = Some(Message::new(|l| {
                    format!(
                        "{}: {e}",
                        l.text(
                            "주변 검색 실패 · 주소로 연결하세요",
                            "Discovery unavailable · Connect by address"
                        )
                    )
                }))
            }
        }
    }
    fn home(&mut self) {
        self.bridge = None;
        self.discovery = None;
        self.busy = None;
        self.error = None;
        self.auto_open = None;
        self.page = Page::Home;
    }
    fn notices(&mut self, ctx: &Context) {
        while let Some(n) = self.bridge.as_ref().and_then(|b| b.notices.try_recv().ok()) {
            match n {
                Notice::Pending => self.busy = Some(Message::new(|l| l.wait().into())),
                Notice::Rejected => {
                    self.error = Some(Message::new(|l| {
                        l.text("컴퓨터에서 연결 요청을 거절했습니다. 새 연결 링크로 다시 시도해 주세요.","Request declined. Try again with a new pairing link.").into()
                    }));
                    self.busy = None
                }
                Notice::Paired(host, port) => {
                    if let Some(c) = &mut self.computer {
                        if c.name == c.host {
                            c.name = host.clone();
                        }
                        c.host = host;
                        c.port = port;
                        if let Err(e) = c.remember_name(&self.dir) {
                            self.error = Some(e.into());
                            self.busy = None;
                            continue;
                        }
                        self.known.retain(|k| k.host != c.host || k.port != c.port);
                        self.known.insert(0, c.clone());
                    }
                    self.form = Default::default();
                    self.catalog()
                }
                Notice::Recovery(detail) => self.recovery = detail.map(Into::into),
                Notice::Catalog(ds) => {
                    if let Some(e) = self.error.take() {
                        self.recovery = Some(e);
                    }
                    self.displays = ds;
                    self.busy = None;
                    if let Some(i) = self.auto_open.take() {
                        if let Some(d) = self.displays.iter().find(|d| d.index == i) {
                            self.open(d.clone(), ctx)
                        } else {
                            self.error = Some(Message::new(|l| {
                                format!("{}: {i}", l.text("열 수 없는 화면", "Display unavailable"))
                            }))
                        }
                    }
                }
                Notice::Failure(e) | Notice::Ended(e) => {
                    self.busy = None;
                    self.error = Some(self.problem(e));
                }
                _ => {}
            }
        }
    }
    fn problem(&self, reason: String) -> Message {
        Message::new(|l| l.problem(reason.clone(), false))
    }
    fn update_settings(&mut self, ctx: &Context) {
        while let Some(s) = self.settings.as_ref().and_then(|rx| rx.try_recv().ok()) {
            let language_changed = self.lang != s.lang;
            let scale_changed = self.view.scale != s.view.scale;
            self.lang = s.lang;
            self.view = s.view;
            if language_changed {
                ctx.send_viewport_cmd(ViewportCommand::Title(
                    s.lang
                        .text("Leftcar · 화면 보기", "Leftcar · View screens")
                        .into(),
                ));
            }
            for (id, window) in &self.windows {
                if scale_changed {
                    window.lock().unwrap().scale = s.view.scale;
                }
                ctx.request_repaint_of(*id);
            }
        }
    }
    fn viewports(&mut self, ctx: &Context) {
        self.windows.retain(|id, win| {
            let mut window = win.lock().unwrap();
            if window.closed {
                if let Err(e) = self.store.save(&window.key, window.layout) {
                    self.error = Some(e.to_string().into());
                }
                window.close_into(&mut self.closing);
                return false;
            }
            let builder = window.builder.clone().with_title(window.title(self.lang));
            drop(window);
            let lang = self.lang;
            let win = Arc::clone(win);
            ctx.show_viewport_deferred(*id, builder, move |ctx, _| {
                win.lock().unwrap().show(ctx, lang);
            });
            true
        });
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
    fn raw_input_hook(&mut self, _: &Context, raw: &mut egui::RawInput) {
        if let Some(win) = self.windows.get(&raw.viewport_id) {
            win.lock().unwrap().input(raw);
        }
    }
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.update_settings(ctx);
        self.notices(ctx);
        self.library(ctx);
        self.viewports(ctx);
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        for win in self.windows.values() {
            let mut win = win.lock().unwrap();
            if let Err(e) = self.store.save(&win.key, win.layout) {
                eprintln!("windows.json: {e}");
            }
            win.close_into(&mut self.closing);
        }
        if let Some(b) = self.bridge.take() {
            self.closing.retire(b);
        }
        self.closing.finish(std::time::Duration::from_secs(3));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc, time::Duration};

    #[test]
    fn language_snapshot_preserves_window_scale_until_host_scale_changes() {
        use crate::attach::Scale;
        let ctx = Context::default();
        let dir = std::env::temp_dir().join(format!("leftcar-scale-ui-{}", std::process::id()));
        let (tx, rx) = mpsc::channel();
        let options = Options {
            dir: dir.clone(),
            lang: Lang::Ko,
            open: None,
            size: [640., 480.],
            pair: None,
        };
        let mut app = App::new(options, &ctx, Some(rx));
        let window = Arc::new(Mutex::new(stream::tests::stream(&ctx)));
        app.windows
            .insert(ViewportId::from_hash_of("one"), window.clone());
        assert_eq!(app.view.scale, Scale::Fit);
        window.lock().unwrap().scale = Scale::Native;
        let snapshot = |scale| {
            serde_json::from_value(serde_json::json!({
                "v": 1, "lang": "en", "view": { "diagnostics": false, "scale": scale }
            }))
            .unwrap()
        };
        tx.send(snapshot("fit")).unwrap();
        app.update_settings(&ctx);
        assert_eq!(window.lock().unwrap().scale, Scale::Native);
        window.lock().unwrap().scale = Scale::Fit;
        tx.send(snapshot("native")).unwrap();
        app.update_settings(&ctx);
        assert_eq!(window.lock().unwrap().scale, Scale::Native);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn stuck_worker_does_not_hold_sibling_ui_or_exit() {
        let (release, stuck) = mpsc::channel::<()>();
        let (ui, returned) = mpsc::channel();
        let t = std::thread::spawn(move || {
            let mut jobs = Closing::default();
            jobs.start(move || {
                let _ = stuck.recv();
            });
            ui.send(()).unwrap();
            jobs.finish(Duration::from_millis(20));
            ui.send(()).unwrap();
        });
        returned
            .recv_timeout(Duration::from_millis(200))
            .expect("UI close blocked");
        returned
            .recv_timeout(Duration::from_millis(200))
            .expect("exit blocked");
        drop(release);
        t.join().unwrap();
    }
}
