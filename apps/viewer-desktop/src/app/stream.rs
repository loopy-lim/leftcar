use super::*;
use crate::video::fit;
use egui::{pos2, vec2, RichText, Ui};
impl App {
    pub(super) fn stream_page(&mut self, ctx: &Context) {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(Color32::BLACK))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 0.;
                let size = vec2(
                    ui.available_width(),
                    (ui.available_height() - self.stream.controls_height).max(0.),
                );
                let (picture, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                self.picture(ui, picture);
                let bar = egui::Frame::side_top_panel(ui.style())
                    .inner_margin(egui::Margin::symmetric(8, 4))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 6.;
                        ui.set_min_width(ui.available_width());
                        self.controls(ui);
                    });
                let height = bar.response.rect.height();
                if (height - self.stream.controls_height).abs() > 0.5 {
                    self.stream.controls_height = height;
                    ctx.request_discard("resize controls");
                }
            });
    }
    fn controls(&mut self, ui: &mut Ui) {
        let l = self.lang;
        let compact = ui.available_width() < 880.;
        let host = self.computer.as_ref().map_or("", |c| c.name.as_str());
        let display = self.selected.as_ref().map_or("", |d| d.name.as_str());
        let target = format!("{host}  ·  {display}");
        let label = if compact { display } else { target.as_str() }.to_owned();
        let keyboard_hint = if self.stream.capture.keyboard {
            l.text("Esc로 키보드 해제", "Esc releases keyboard")
        } else {
            l.text("화면을 클릭해 키보드 제어", "Click picture for keyboard")
        };
        self.stream.control.tick(Instant::now());
        ui.horizontal_wrapped(|ui| {
            if compact {
                ui.spacing_mut().item_spacing.x = 6.;
                ui.spacing_mut().button_padding.x = 8.;
            }
            let width = if compact { 92. } else { 240. };
            ui.add_sized(
                [width, 24.],
                egui::Label::new(RichText::new(label).strong()).truncate(),
            );
            ui.separator();
            ui.label(RichText::new(self.stream.control.label(l)).strong());
            if let Control::Pending(until) = self.stream.control {
                ui.label(l.text("컴퓨터에서 승인해 주세요", "Approve on the computer"));
                ui.ctx()
                    .request_repaint_after(until.saturating_duration_since(Instant::now()));
            } else if matches!(self.stream.control, Control::On) && !compact {
                ui.weak(keyboard_hint);
            }
            if let Some(action) = self.stream.control.action(l) {
                if ui.button(action).clicked() {
                    self.stream.control =
                        match self.bridge.as_ref().map(|b| b.send(Action::Control)) {
                            Some(Ok(())) => Control::requested(Instant::now()),
                            Some(Err(e)) => Control::Failed(e),
                            None => Control::Failed(
                                l.text("컴퓨터 연결이 끊겼습니다.", "Computer disconnected.")
                                    .into(),
                            ),
                        };
                }
            }
            ui.toggle_value(
                &mut self.stream.diagnostics,
                l.text("≡  진단", "≡  Diagnostics"),
            );
            if ui.button(l.text("×  연결 해제", "×  Disconnect")).clicked() {
                self.release();
                self.home();
            }
        });
        if self.stream.diagnostics {
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                if compact {
                    ui.label(target);
                }
                if let Some(name) = self.bridge.as_ref().and_then(|b| b.decoder_name) {
                    ui.label(format!("{}: {name}", l.text("디코더", "Decoder")));
                }
                let prev = self.stream.fps;
                egui::ComboBox::from_label(l.text("요청 FPS", "Target FPS"))
                    .selected_text(format!("{prev} fps"))
                    .width(74.)
                    .show_ui(ui, |ui| {
                        for fps in [30, 60] {
                            ui.selectable_value(&mut self.stream.fps, fps, format!("{fps} fps"));
                        }
                    });
                if prev != self.stream.fps && !self.stream.restart {
                    self.stream.restart = true;
                    self.release();
                    self.send(Action::Stop);
                }
            });
            let s = &self.stream;
            ui.monospace(format!(
                "{:.1} fps    RTT {} ms    AU {}    {} {}    {} {:.1} ms    {} {:.1} ms",
                s.actual_fps,
                s.stats.rtt.map_or("—".into(), |n| n.to_string()),
                s.stats.aus,
                l.text("누락", "gaps"),
                s.stats.gaps,
                l.text("디코드", "decode"),
                s.decode_ms,
                l.text("업로드", "upload"),
                s.upload_ms
            ));
            if compact && matches!(self.stream.control, Control::On) {
                ui.weak(keyboard_hint);
            }
        }
        if let Some(e) = &self.error {
            ui.label(e);
        } else if self.stream.texture.is_none() {
            ui.weak(l.text("첫 화면을 기다리는 중…", "Waiting for the first frame…"));
        }
    }
    fn picture(&mut self, ui: &mut Ui, bounds: Rect) {
        let Some(t) = &self.stream.texture else {
            return;
        };
        let r = fit(bounds, t.size_vec2());
        self.stream.picture = Some(r);
        ui.painter().image(
            t.id(),
            r,
            Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
            Color32::WHITE,
        );
        if matches!(self.stream.control, Control::On) {
            let response = ui.interact(r, "remote-picture".into(), egui::Sense::click());
            response.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::WidgetType::Button,
                    true,
                    self.lang.text("화면 제어", "Control display"),
                )
            });
            if response.has_focus() {
                ui.painter().rect_stroke(
                    r,
                    0.,
                    ui.visuals().selection.stroke,
                    egui::StrokeKind::Inside,
                );
            }
            if response.clicked() {
                self.stream.capture.keyboard = true;
            }
            if self.stream.capture.keyboard {
                ui.output_mut(|o| {
                    o.ime = Some(egui::output::IMEOutput {
                        rect: r,
                        cursor_rect: Rect::from_min_size(r.center(), vec2(1., 16.)),
                    })
                });
            }
        }
    }
}
