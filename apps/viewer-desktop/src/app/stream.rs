use super::{
    control::Control,
    windows::{self, Dock, Layout},
    Closing,
};
use crate::{
    attach::{Scale, View},
    engine_bridge::{Action, Bridge, Computer, Display, Notice, Stats},
    i18n::Lang,
    input::Capture,
    video::PictureArea,
};
use egui::{
    pos2, vec2, Color32, Context, Frame, Rect, RichText, Sense, TextureHandle, TextureOptions, Ui,
    ViewportBuilder, ViewportCommand, ViewportId,
};
use std::{
    path::{Path, PathBuf},
    time::Instant,
};

pub(super) struct StreamWindow {
    pub key: String,
    pub layout: Layout,
    pub builder: ViewportBuilder,
    pub closed: bool,
    computer: Computer,
    display: Display,
    dir: PathBuf,
    bridge: Option<Bridge>,
    closing: Closing,
    error: Option<String>,
    recovery: Option<String>,
    generation: Option<u64>,
    negotiated: Option<(u32, u32, u32, u32)>,
    texture: Option<TextureHandle>,
    picture: Option<PictureArea>,
    control: Control,
    capture: Capture,
    pub scale: Scale,
    diagnostics: bool,
    always_on_top: bool,
    fps: u32,
    stats: Stats,
    unacknowledged: u32,
    frames: u32,
    presented: bool,
    since: Instant,
    actual_fps: f64,
    decode_ms: f64,
    upload_ms: f64,
}
impl StreamWindow {
    pub fn new(
        computer: Computer,
        display: Display,
        dir: &Path,
        layout: Layout,
        view: View,
        ctx: &Context,
    ) -> Self {
        let mut window = Self::disconnected(computer, display, dir, layout, view, ctx);
        window.connect(ctx);
        window
    }
    fn disconnected(
        computer: Computer,
        display: Display,
        dir: &Path,
        layout: Layout,
        view: View,
        ctx: &Context,
    ) -> Self {
        let key = windows::key(&computer, &display);
        Self {
            key,
            layout,
            builder: layout.builder(ctx),
            closed: false,
            computer,
            display,
            dir: dir.into(),
            bridge: None,
            closing: Closing::default(),
            error: None,
            recovery: None,
            generation: None,
            negotiated: None,
            texture: None,
            picture: None,
            control: Control::Off,
            capture: Default::default(),
            scale: view.scale,
            diagnostics: view.diagnostics,
            always_on_top: false,
            fps: 30,
            stats: Default::default(),
            unacknowledged: 0,
            frames: 0,
            presented: false,
            since: Instant::now(),
            actual_fps: 0.,
            decode_ms: 0.,
            upload_ms: 0.,
        }
    }
    pub fn title(&self, l: Lang) -> String {
        format!("{} · {}", self.computer.name, self.display_name(l))
    }
    fn display_name(&self, l: Lang) -> String {
        if self.display.name.is_empty() {
            format!("{} {}", l.text("화면", "Display"), self.display.index + 1)
        } else {
            self.display.name.clone()
        }
    }
    fn connect(&mut self, ctx: &Context) {
        self.retire_bridge();
        self.error = None;
        self.recovery = None;
        self.texture = None;
        self.picture = None;
        self.generation = None;
        self.negotiated = None;
        self.control = Control::Off;
        self.stats = Default::default();
        self.unacknowledged = 0;
        self.since = Instant::now();
        self.frames = 0;
        self.presented = false;
        self.actual_fps = 0.;
        match Bridge::new(
            &self.dir,
            &self.computer,
            ctx,
            ViewportId::from_hash_of(&self.key),
        ) {
            Ok(b) => {
                self.bridge = Some(b);
                self.send(Action::Connect)
            }
            Err(e) => self.error = Some(e),
        }
    }
    fn send(&mut self, a: Action) {
        if let Some(e) = self.bridge.as_ref().and_then(|b| b.send(a).err()) {
            self.error = Some(e);
        }
    }
    fn release(&mut self) {
        let bridge = self.bridge.as_ref();
        self.capture.release(&mut |e| {
            if let Some(b) = bridge {
                let _ = b.send(Action::Input(e));
            }
        });
    }
    fn retire_bridge(&mut self) {
        self.release();
        if let Some(b) = self.bridge.take() {
            self.closing.retire(b);
        }
    }
    pub(super) fn close_into(&mut self, closing: &mut Closing) {
        self.retire_bridge();
        closing.0.append(&mut self.closing.0);
    }
    pub fn input(&mut self, raw: &mut egui::RawInput) {
        if matches!(self.control, Control::On) && self.error.is_none() {
            if let (Some(r), Some(b)) = (self.picture, &self.bridge) {
                self.capture.route(raw, r, |e| {
                    let _ = b.send(Action::Input(e));
                });
            }
        }
    }
    fn input_status(&mut self, enabled: bool) {
        match (&self.control, enabled) {
            (Control::Releasing | Control::ReleaseFailed(_), true) => {}
            (_, true) => self.control = Control::On,
            (Control::On, false) => {
                self.release();
                self.control = Control::Off;
            }
            (Control::Releasing | Control::ReleaseFailed(_), false) => self.control = Control::Off,
            _ => {}
        }
    }
    fn notices(&mut self, ctx: &Context) {
        while let Some(n) = self.bridge.as_ref().and_then(|b| b.notices.try_recv().ok()) {
            match n {
                Notice::Recovery(detail) => self.recovery = detail,
                Notice::Catalog(_) => {
                    self.resume_after_recovery();
                    self.send(Action::Open(self.display.clone(), self.fps));
                }
                Notice::Started {
                    generation,
                    session,
                    width,
                    height,
                    fps,
                } => {
                    self.resume_after_recovery();
                    self.generation = Some(generation);
                    self.negotiated = Some((session, width, height, fps));
                }
                Notice::Reconfigured(session, width, height, fps)
                    if self.negotiated.is_some_and(|n| n.0 == session) =>
                {
                    self.negotiated = Some((session, width, height, fps));
                }
                Notice::Stats(s) => self.stats = s,
                Notice::InputDropped(n) => {
                    self.unacknowledged = self.unacknowledged.saturating_add(n)
                }
                Notice::Input(enabled) => self.input_status(enabled),
                Notice::Failure(e) if matches!(self.control, Control::Releasing) => {
                    self.control = Control::ReleaseFailed(e)
                }
                Notice::Failure(e) if matches!(self.control, Control::Pending(_)) => {
                    self.control = Control::Failed(e)
                }
                Notice::Failure(e) => {
                    self.release();
                    self.error = Some(e);
                }
                Notice::Ended(e) => {
                    self.release();
                    self.generation = None;
                    self.negotiated = None;
                    self.texture = None;
                    self.picture = None;
                    self.control = Control::Off;
                    if self.error.is_none() || e != "stopped" {
                        self.error = Some(e);
                    }
                }
                _ => {}
            }
        }
        if self.error.is_some() {
            return;
        }
        if let Some(frame) = self
            .bridge
            .as_ref()
            .and_then(Bridge::picture)
            .filter(|f| Some(f.generation) == self.generation)
        {
            let start = Instant::now();
            match &mut self.texture {
                Some(t) => t.set(frame.image, TextureOptions::LINEAR),
                None => {
                    self.texture =
                        Some(ctx.load_texture(&self.key, frame.image, TextureOptions::LINEAR))
                }
            };
            self.upload_ms = start.elapsed().as_secs_f64() * 1000.;
            self.decode_ms = frame.decode_ms;
            self.frames += 1;
            self.presented = true;
            self.send(Action::Presented);
        }
        let elapsed = self.since.elapsed().as_secs_f64();
        if elapsed >= 1. {
            self.actual_fps = f64::from(self.frames) / elapsed;
            self.frames = 0;
            self.since = Instant::now();
        }
    }
    fn resume_after_recovery(&mut self) {
        if let Some(e) = self.error.take() {
            self.recovery = Some(e);
        }
    }
    pub fn show(&mut self, ctx: &Context, l: Lang) {
        self.layout.observe(ctx);
        if self.closed || ctx.input(|i| i.viewport().close_requested()) {
            self.closed = true;
            ctx.request_repaint_of(ViewportId::ROOT);
            return;
        }
        self.notices(ctx);
        if ctx.input(|i| {
            i.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::Key {
                        key: egui::Key::F11,
                        pressed: true,
                        repeat: false,
                        ..
                    }
                )
            })
        }) {
            toggle_fullscreen(ctx);
        }
        let top = self.layout.dock == Dock::Top;
        let panel = |id| {
            if top {
                egui::TopBottomPanel::top(id)
            } else {
                egui::TopBottomPanel::bottom(id)
            }
        };
        let collapsed = self.layout.collapsed;
        let id = ctx.viewport_id();
        panel(egui::Id::new((id, "bar")))
            .exact_height(if collapsed { 12. } else { 30. })
            .frame(Frame::NONE.fill(ctx.style().visuals.panel_fill))
            .show(ctx, |ui| {
                if collapsed {
                    if collapsed_handle(ui, self.layout.dock, l, &self.title(l)).clicked() {
                        self.layout.collapsed = false;
                    }
                } else {
                    self.controls(ui, l);
                }
            });
        if !collapsed && self.diagnostics && !self.compact_pending(ctx.content_rect().width()) {
            panel(egui::Id::new((id, "details")))
                .resizable(false)
                .show(ctx, |ui| self.details(ui, l));
        }
        if self.unacknowledged > 0 {
            egui::TopBottomPanel::bottom(egui::Id::new((id, "input-recovery")))
                .resizable(false)
                .show(ctx, |ui| {
                    compact(ui);
                    ui.horizontal_wrapped(|ui| {
                        let n = self.unacknowledged;
                        ui.label(match l {
                            Lang::Ko => format!("입력 {n}건이 전달되지 않았습니다."),
                            Lang::En => format!("Undelivered inputs: {n}"),
                        });
                        if ui.button(l.text("→ 계속", "→ Continue")).clicked() {
                            self.unacknowledged = 0;
                        }
                    });
                });
        }
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(if self.error.is_some() {
                ctx.style().visuals.panel_fill
            } else {
                Color32::BLACK
            }))
            .show(ctx, |ui| {
                if let Some(e) = &self.error {
                    let reason = l.problem(
                        e.clone(),
                        self.bridge.as_ref().is_some_and(|b| {
                            b.decoder_name == Some("OpenH264")
                                || b.decoder_fell_back
                                    .load(std::sync::atomic::Ordering::Relaxed)
                        }),
                    );
                    self.picture = None;
                    ui.vertical_centered(|ui| {
                        ui.add_space((ui.available_height() * 0.32).max(8.));
                        let title = if self.presented {
                            l.text("화면 공유가 종료되었습니다", "Sharing ended")
                        } else {
                            l.text("화면을 열 수 없습니다", "Could not open display")
                        };
                        ui.heading(title);
                        ui.add(egui::Label::new(self.title(l)).wrap());
                        ui.label(reason);
                        if ui.button(l.retry()).clicked() {
                            self.connect(ctx);
                        }
                    });
                } else if self.texture.is_none() {
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            RichText::new(
                                l.text("첫 화면을 기다리는 중…", "Waiting for the first frame…"),
                            )
                            .color(Color32::LIGHT_GRAY),
                        );
                    });
                } else {
                    self.paint(ui, self.scale, l);
                }
            });
    }
    fn compact_pending(&self, width: f32) -> bool {
        width < 680. && self.error.is_none() && matches!(self.control, Control::Pending(_))
    }
    fn control_slot(&mut self, ui: &mut Ui, l: Lang, wide: bool) {
        if self.error.is_some() || self.generation.is_none() {
            return;
        }
        if let Some(action) = self.control.action(l) {
            if ui.button(action).clicked() {
                if matches!(self.control, Control::On | Control::ReleaseFailed(_)) {
                    self.control = Control::Releasing;
                    self.release();
                    self.send(Action::ReleaseControl);
                } else {
                    self.control = match self.bridge.as_ref().map(|b| b.send(Action::Control)) {
                        Some(Ok(())) => Control::requested(Instant::now()),
                        Some(Err(e)) => Control::Failed(e),
                        None => Control::Off,
                    };
                }
            }
        }
        if let Some(status) = self.control.status(l, wide) {
            ui.label(status);
        }
        if let Some(hint) = self.control.hint(l) {
            ui.weak(hint);
        }
        if let Control::Pending(until) = self.control {
            ui.ctx()
                .request_repaint_after(until.saturating_duration_since(Instant::now()));
        }
    }
    fn controls(&mut self, ui: &mut Ui, l: Lang) {
        compact(ui);
        self.control.tick(Instant::now());
        let width = ui.available_width();
        let compact_pending = self.compact_pending(width);
        ui.horizontal_centered(|ui| {
            ui.add_space(4.);
            self.control_slot(ui, l, width >= 680.);
            if !compact_pending {
                scale_control(ui, &mut self.scale, l);
            }
            let dock_label = dock_command(self.layout.dock, l);
            let dock = ui.add(egui::Button::new(dock_label).sense(Sense::click_and_drag()));
            if dock.clicked() {
                self.layout.dock = self.layout.dock.switched();
            }
            if dock.drag_stopped() {
                if let Some(p) = dock.interact_pointer_pos() {
                    self.layout.dock = if p.y < ui.ctx().content_rect().center().y {
                        Dock::Top
                    } else {
                        Dock::Bottom
                    };
                }
            }
            if !compact_pending {
                ui.toggle_value(&mut self.diagnostics, l.text("≡ 진단", "≡ Details"));
            }
            if ui.button(l.text("− 접기", "− Collapse")).clicked() {
                self.layout.collapsed = true;
            }
            identity(ui, &self.computer.name, &self.display_name(l));
        });
    }
    fn details(&mut self, ui: &mut Ui, l: Lang) {
        compact(ui);
        ui.horizontal_wrapped(|ui| {
            if ui
                .checkbox(
                    &mut self.always_on_top,
                    l.text("항상 위에 표시", "Always on top"),
                )
                .changed()
            {
                ui.ctx()
                    .send_viewport_cmd(ViewportCommand::WindowLevel(if self.always_on_top {
                        egui::WindowLevel::AlwaysOnTop
                    } else {
                        egui::WindowLevel::Normal
                    }));
            }
            if ui
                .button(l.text("↗ 전체 화면 (F11)", "↗ Fullscreen (F11)"))
                .clicked()
            {
                toggle_fullscreen(ui.ctx());
            }
            ui.label(l.text("요청 FPS", "Target FPS"));
            for fps in [30, 60] {
                if ui
                    .selectable_label(self.fps == fps, fps.to_string())
                    .clicked()
                    && self.fps != fps
                {
                    self.fps = fps;
                    self.connect(ui.ctx());
                }
            }
            if ui.button(l.text("× 연결 해제", "× Disconnect")).clicked() {
                self.closed = true;
                ui.ctx().request_repaint_of(ViewportId::ROOT);
            }
        });
        ui.horizontal_wrapped(|ui| {
            if let Some((_, width, height, fps)) = self.negotiated {
                ui.label(format!(
                    "{} {width}×{height} @ {fps}fps",
                    l.text("해상도", "Resolution")
                ));
            }
            if let Some(bridge) = self.bridge.as_ref() {
                if let Some(name) = bridge.decoder_name {
                    let label = if bridge
                        .decoder_fell_back
                        .load(std::sync::atomic::Ordering::Relaxed)
                    {
                        format!("{name} → OpenH264")
                    } else {
                        name.to_owned()
                    };
                    ui.label(label);
                }
            }
            ui.label(format!(
                "{} {}",
                l.text("입력 손실", "Input drops"),
                self.stats.input_drops
            ));
            ui.label(format!(
                "{:.1} fps   RTT {} ms   AU {}   {} {}   {} {:.1} ms   {} {:.1} ms",
                self.actual_fps,
                self.stats.rtt.map_or("—".into(), |v| v.to_string()),
                self.stats.aus,
                l.text("누락", "gaps"),
                self.stats.gaps,
                l.text("디코드", "decode"),
                self.decode_ms,
                l.text("업로드", "upload"),
                self.upload_ms
            ));
        });
        if self.always_on_top
            && cfg!(target_os = "linux")
            && ui.input(|i| i.viewport().outer_rect.is_none())
        {
            ui.label(l.text(
                "이 창 관리자는 항상 위에 표시를 지원하지 않을 수 있습니다.",
                "This window manager may not support always on top.",
            ));
        }
        if let Some(e) = &self.recovery {
            ui.label(l.problem(e.clone(), false));
        }
        if let Control::Failed(e) | Control::ReleaseFailed(e) = &self.control {
            ui.label(l.problem(e.clone(), false));
        }
        if matches!(self.control, Control::On) {
            ui.label(if self.capture.keyboard {
                l.text("Esc로 키보드 해제", "Esc releases keyboard")
            } else {
                l.text("화면을 클릭해 키보드 제어", "Click picture for keyboard")
            });
        }
    }
    fn paint(&mut self, ui: &mut Ui, scale: Scale, l: Lang) {
        let Some(t) = self.texture.as_ref() else {
            return;
        };
        let bounds = ui.max_rect();
        let picture = PictureArea::new(bounds, t.size_vec2(), ui.ctx().pixels_per_point(), scale);
        self.picture = Some(picture);
        ui.painter().with_clip_rect(bounds).image(
            t.id(),
            picture.frame,
            Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
            Color32::WHITE,
        );
        let r = ui.interact(picture.visible, ui.id().with("picture"), Sense::click());
        r.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Button,
                true,
                l.text("원격 화면", "Remote display"),
            )
        });
        picture_gesture(&r);
        if matches!(self.control, Control::On) {
            if r.clicked() {
                self.capture.keyboard = true;
            }
            if self.capture.keyboard {
                ui.output_mut(|o| {
                    o.ime = Some(egui::output::IMEOutput {
                        rect: picture.visible,
                        cursor_rect: Rect::from_min_size(picture.visible.center(), vec2(1., 16.)),
                    })
                });
            }
        }
    }
}
fn identity(ui: &mut Ui, computer: &str, display: &str) {
    ui.spacing_mut().item_spacing.x = 3.;
    let color = ui.visuals().weak_text_color();
    let font = egui::FontSelection::Default.resolve(ui.style());
    let measure = |s: &str| {
        ui.painter()
            .layout_no_wrap(s.into(), font.clone(), color)
            .size()
            .x
    };
    let available = (ui.available_width() - measure("·") - 6.).max(0.);
    for (name, width) in identity_parts(computer, display, available, |s| measure(s)) {
        ui.add_sized(
            vec2(width, 22.),
            egui::Label::new(RichText::new(name).color(color))
                .halign(egui::Align::LEFT)
                .truncate(),
        );
    }
}
fn identity_parts<'a>(
    computer: &'a str,
    display: &'a str,
    available: f32,
    measure: impl Fn(&str) -> f32,
) -> Vec<(&'a str, f32)> {
    let dot = measure("·");
    let shortest_useful = measure("…") + 1.;
    let display_width = measure(display).min(available * 0.4);
    let computer_width = measure(computer).min(available - display_width);
    let display_width = measure(display).min(available - computer_width);
    let computer_kept = computer_width > shortest_useful;
    let display_kept = display_width > shortest_useful;
    let mut parts = Vec::with_capacity(3);
    if computer_kept {
        parts.push((computer, computer_width));
    }
    if computer_kept && display_kept {
        parts.push(("·", dot));
    }
    if display_kept {
        parts.push((display, display_width));
    }
    parts
}

fn dock_command(dock: Dock, l: Lang) -> &'static str {
    match dock {
        Dock::Top => l.text("↓ 바를 아래로", "↓ Dock bar bottom"),
        Dock::Bottom => l.text("↑ 바를 위로", "↑ Dock bar top"),
    }
}
fn handle_label(dock: Dock, l: Lang) -> (&'static str, &'static str) {
    (
        if dock == Dock::Top { "⌄" } else { "⌃" },
        l.text("도구 열기", "Open controls"),
    )
}
fn collapsed_handle(ui: &mut Ui, dock: Dock, l: Lang, title: &str) -> egui::Response {
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 12.), Sense::click());
    let (indicator, verb) = handle_label(dock, l);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("{title} · {verb}"))
    });
    let visuals = ui.style().interact(&response);
    let paint = ui.painter_at(r);
    paint.rect_filled(r, 0., visuals.weak_bg_fill);
    let font = egui::FontId::proportional(10.);
    let color = visuals.text_color();
    let action = paint.text(
        r.right_center() - vec2(5., 0.),
        egui::Align2::RIGHT_CENTER,
        verb,
        font.clone(),
        color,
    );
    let mid = action.left_center() - vec2(7., 0.);
    let dy = if indicator == "⌃" { -2. } else { 2. };
    paint.add(egui::Shape::line(
        vec![
            mid + vec2(-3., -dy),
            mid + vec2(0., dy),
            mid + vec2(3., -dy),
        ],
        egui::Stroke::new(1.4_f32, color),
    ));
    let mut job = egui::text::LayoutJob::simple_singleline(title.into(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width((mid.x - r.left() - 14.).max(0.));
    let name = paint.layout_job(job);
    paint.galley(r.left_center() + vec2(5., -name.size().y / 2.), name, color);
    if response.has_focus() {
        paint.rect_stroke(
            r,
            0.,
            ui.visuals().selection.stroke,
            egui::StrokeKind::Inside,
        );
    }
    response
}
fn scale_control(ui: &mut Ui, scale: &mut Scale, l: Lang) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.;
        for (value, label) in [(Scale::Fit, l.text("맞춤", "Fit")), (Scale::Native, "1:1")] {
            if ui
                .add(egui::Button::new(label).selected(*scale == value))
                .clicked()
            {
                *scale = value;
            }
        }
    });
}
fn compact(ui: &mut Ui) {
    let style = ui.style_mut();
    style.spacing.item_spacing = vec2(5., 2.);
    style.spacing.button_padding = vec2(5., 2.);
    style.spacing.interact_size = vec2(18., 22.);
    style.override_font_id = Some(egui::FontId::proportional(12.));
}
fn picture_gesture(r: &egui::Response) {
    if r.double_clicked() {
        toggle_fullscreen(&r.ctx);
    }
}
fn toggle_fullscreen(ctx: &Context) {
    let on = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
    ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!on));
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use egui::{Event, PointerButton, RawInput};

    pub(in crate::app) fn stream(ctx: &Context) -> StreamWindow {
        let mut window = StreamWindow::disconnected(
            Computer {
                host: "localhost".into(),
                port: 1,
                name: "Studio editing workstation".into(),
            },
            Display {
                source_id: None,
                index: 0,
                name: "Projector in auditorium".into(),
                width: 1920,
                height: 1080,
            },
            Path::new("."),
            Layout::default(),
            View::default(),
            ctx,
        );
        window.generation = Some(1);
        window
    }
    fn labels(ctx: &Context, stream: &mut StreamWindow, l: Lang) -> Vec<String> {
        ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(480., 320.))),
                ..Default::default()
            },
            |ctx| stream.show(ctx, l),
        )
        .shapes
        .into_iter()
        .filter_map(|s| match s.shape {
            egui::Shape::Text(t) if !t.galley.elided => Some(t.galley.job.text.clone()),
            _ => None,
        })
        .collect()
    }
    #[test]
    fn turn_off_replaces_request_until_host_confirms_release() {
        for l in [Lang::Ko, Lang::En] {
            let ctx = Context::default();
            let mut stream = stream(&ctx);
            stream.input_status(true);
            let on = labels(&ctx, &mut stream, l);
            let request = l.text("→  제어 요청", "→  Request control").to_owned();
            assert!(on.contains(&l.text("■  제어 끄기", "■  Turn off control").to_owned()));
            assert!(!on.contains(&request));
            stream.control = Control::Releasing;
            stream.input_status(true);
            assert!(matches!(stream.control, Control::Releasing));
            assert!(!labels(&ctx, &mut stream, l).contains(&request));
            stream.input_status(false);
            assert!(labels(&ctx, &mut stream, l).contains(&request));
        }
    }
    #[test]
    fn pre_catalog_failure_moves_to_diagnostics_when_stream_proceeds() {
        let ctx = Context::default();
        let mut stream = stream(&ctx);
        let dir = std::env::temp_dir().join(format!("leftcar-recovery-ui-{}", std::process::id()));
        let (bridge, notices, _done) = Bridge::test_worker(&dir);
        stream.bridge = Some(bridge);
        stream.generation = None;
        notices
            .send(Notice::Failure("old session cleanup".into()))
            .unwrap();
        notices.send(Notice::Catalog(vec![])).unwrap();
        notices
            .send(Notice::Started {
                generation: 1,
                session: 42,
                width: 1280,
                height: 720,
                fps: 30,
            })
            .unwrap();
        let healthy = labels(&ctx, &mut stream, Lang::En);
        assert!(!healthy.iter().any(|s| s == "Could not open display"));
        assert!(!healthy.iter().any(|s| s == "old session cleanup"));
        stream.diagnostics = true;
        labels(&ctx, &mut stream, Lang::En);
        let diagnostics = labels(&ctx, &mut stream, Lang::En);
        assert!(diagnostics.contains(&"old session cleanup".into()));
        assert!(diagnostics.contains(&"Resolution 1280×720 @ 30fps".into()));
        notices
            .send(Notice::Reconfigured(42, 1920, 1080, 60))
            .unwrap();
        assert!(
            labels(&ctx, &mut stream, Lang::En).contains(&"Resolution 1920×1080 @ 60fps".into())
        );
        notices
            .send(Notice::Recovery(Some("still pending".into())))
            .unwrap();
        assert!(labels(&ctx, &mut stream, Lang::En).contains(&"still pending".into()));
        notices.send(Notice::Recovery(None)).unwrap();
        assert!(!labels(&ctx, &mut stream, Lang::En).contains(&"still pending".into()));
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn identity_hides_a_part_that_cannot_show_more_than_an_ellipsis() {
        let measure = |s: &str| s.chars().count() as f32 * 8.;
        let wide = identity_parts("Studio", "HDMI-A-3", 200., measure);
        assert_eq!(wide, [("Studio", 48.), ("·", 8.), ("HDMI-A-3", 64.)]);
        let narrow = identity_parts("Studio editing workstation", "HDMI-A-3", 40., measure);
        assert_eq!(
            narrow,
            [
                ("Studio editing workstation", 24.),
                ("·", 8.),
                ("HDMI-A-3", 16.)
            ]
        );
        let display_starved =
            identity_parts("Studio editing workstation", "HDMI-A-3", 20., measure);
        assert_eq!(display_starved, [("Studio editing workstation", 12.)]);
        assert!(identity_parts("Studio", "HDMI-A-3", 4., measure).is_empty());
    }

    #[test]
    fn ended_after_a_frame_is_not_reported_as_a_failed_open() {
        let ctx = Context::default();
        let mut stream = stream(&ctx);
        stream.error = Some("the computer stopped sharing".into());
        let before = labels(&ctx, &mut stream, Lang::En);
        assert!(before.contains(&"Could not open display".into()));
        stream.presented = true;
        let after = labels(&ctx, &mut stream, Lang::En);
        assert!(after.contains(&"Sharing ended".into()));
        assert!(!after.contains(&"Could not open display".into()));
        let korean = labels(&ctx, &mut stream, Lang::Ko);
        assert!(korean.contains(&"화면 공유가 종료되었습니다".into()));
    }

    #[test]
    fn retry_and_fps_reconnect_do_not_wait_for_a_stuck_worker() {
        let (ui, returned) = std::sync::mpsc::channel();
        let dir = std::env::temp_dir().join(format!("leftcar-retry-ui-{}", std::process::id()));
        let (bridge, _notices, done) = Bridge::test_worker(&dir);
        let t = std::thread::spawn(move || {
            let ctx = Context::default();
            let mut stream = stream(&ctx);
            stream.dir = dir.clone();
            stream.bridge = Some(bridge);
            stream.connect(&ctx);
            ui.send(()).unwrap();
            std::fs::remove_dir_all(dir).unwrap();
        });
        let result = returned.recv_timeout(std::time::Duration::from_millis(500));
        drop(done);
        t.join().unwrap();
        result.expect("retry blocked on the previous worker");
    }
    #[test]
    fn narrow_pending_keeps_hint_instead_of_resend_and_details() {
        let ctx = Context::default();
        let mut stream = stream(&ctx);
        stream.control = Control::requested(Instant::now());
        let pending = labels(&ctx, &mut stream, Lang::En);
        for text in ["Awaiting control approval", "Approve it on the computer"] {
            assert!(pending.iter().any(|s| s == text));
        }
        assert!(!pending
            .iter()
            .any(|s| s.contains("Request") || s.contains("Details")));
    }
    #[test]
    fn ended_window_has_full_recovery_identity_and_no_control_request() {
        let ctx = Context::default();
        let mut stream = stream(&ctx);
        stream.error = Some("HostStopped".into());
        stream.generation = None;
        let ended = labels(&ctx, &mut stream, Lang::En);
        assert!(ended.contains(&"Studio editing workstation · Projector in auditorium".into()));
        assert!(!ended.iter().any(|s| s.contains("Request control")));
    }
    #[test]
    fn dock_labels_and_collapsed_handle_keep_a_single_elided_name() {
        assert_eq!(dock_command(Dock::Bottom, Lang::Ko), "↑ 바를 위로");
        assert_eq!(dock_command(Dock::Top, Lang::Ko), "↓ 바를 아래로");
        assert_eq!(dock_command(Dock::Bottom, Lang::En), "↑ Dock bar top");
        assert_eq!(dock_command(Dock::Top, Lang::En), "↓ Dock bar bottom");
        for (dock, mark) in [(Dock::Bottom, "⌃"), (Dock::Top, "⌄")] {
            assert_eq!(handle_label(dock, Lang::Ko), (mark, "도구 열기"));
            assert_eq!(handle_label(dock, Lang::En), (mark, "Open controls"));
        }
        let ctx = Context::default();
        let name = "Computer in the studio · Projector".repeat(5);
        let out = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(200., 100.))),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.set_width(190.);
                    let response = collapsed_handle(ui, Dock::Bottom, Lang::En, &name);
                    assert_eq!(response.rect.height(), 12.);
                    assert!(response.sense.is_focusable());
                });
            },
        );
        assert!(out.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Text(t) if t.galley.job.text == name && t.galley.elided && t.galley.rows.len() == 1)));
    }
    #[test]
    fn narrow_identity_elides_computer_without_losing_display() {
        let ctx = Context::default();
        let computer = "Studio workstation with a long name";
        let display = "HDMI-A-3";
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(194., 70.))),
            ..Default::default()
        };
        let out = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                compact(ui);
                ui.horizontal(|ui| identity(ui, computer, display));
            });
        });
        for (label, elided) in [(computer, true), (display, false)] {
            assert!(out.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Text(t) if t.galley.job.text == label && t.galley.elided == elided)));
        }
    }
    #[test]
    fn scale_control_reflects_protocol_mode_then_selects_fit() {
        let ctx = Context::default();
        let mut scale = Scale::Native;
        let mut fit = egui::Pos2::ZERO;
        for pressed in [None, Some(true), Some(false)] {
            let mut raw = RawInput::default();
            if let Some(pressed) = pressed {
                raw.events = vec![
                    Event::PointerMoved(fit),
                    Event::PointerButton {
                        pos: fit,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ];
            }
            let out = ctx.run(raw, |ctx| {
                egui::CentralPanel::default()
                    .show(ctx, |ui| scale_control(ui, &mut scale, Lang::En));
            });
            if pressed.is_none() {
                fit = out
                    .shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::Shape::Text(t) if t.galley.job.text == "Fit" => {
                            Some(t.pos + t.galley.size() * 0.5)
                        }
                        _ => None,
                    })
                    .unwrap();
                assert_eq!(scale, Scale::Native);
            }
        }
        assert_eq!(scale, Scale::Fit);
    }
    #[test]
    fn only_view_only_picture_double_clicks_toggle_fullscreen() {
        for controlling in [false, true] {
            let ctx = Context::default();
            let mut capture = Capture::default();
            let mut remote = 0;
            let mut toggles = 0;
            let rect = Rect::from_min_max(pos2(0., 0.), pos2(480., 320.));
            for (i, pressed) in [None, Some(true), Some(false), Some(true), Some(false)]
                .into_iter()
                .enumerate()
            {
                let pos = rect.center();
                let mut raw = RawInput {
                    screen_rect: Some(rect),
                    time: Some(i as f64 * 0.04),
                    events: vec![Event::PointerMoved(pos)],
                    ..Default::default()
                };
                if let Some(pressed) = pressed {
                    raw.events.push(Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    });
                }
                if controlling {
                    capture.route(&mut raw, rect, |e| {
                        remote += usize::from(matches!(
                            e,
                            crate::engine_bridge::InputEvent::PointerButton { .. }
                        ))
                    });
                }
                let out = ctx.run(raw, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        picture_gesture(&ui.interact(
                            rect,
                            ui.id().with("picture"),
                            Sense::click(),
                        ));
                    });
                });
                toggles += out.viewport_output[&ViewportId::ROOT]
                    .commands
                    .iter()
                    .filter(|cmd| matches!(cmd, ViewportCommand::Fullscreen(true)))
                    .count();
            }
            assert_eq!(remote, if controlling { 4 } else { 0 });
            assert_eq!(toggles, usize::from(!controlling));
        }
    }
}
