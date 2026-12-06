use super::*;
use egui::{pos2, vec2, Align, Button, Layout, RichText, TextEdit, Ui};
const ACCENT: Color32 = Color32::from_rgb(150, 216, 255);
fn primary(ui: &mut Ui, label: &str) -> egui::Response {
    ui.add(
        Button::new(
            RichText::new(label)
                .color(Color32::from_rgb(12, 35, 51))
                .strong(),
        )
        .fill(ACCENT)
        .min_size(vec2(108., 38.)),
    )
}
fn title(ui: &mut Ui, t: &str) {
    ui.label(RichText::new(t).size(29.).strong());
}
fn muted(ui: &mut Ui, t: impl Into<String>) {
    ui.label(RichText::new(t).color(ui.visuals().weak_text_color()));
}
fn monitor(ui: &mut Ui, size: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(size, size), egui::Sense::hover());
    let p = ui.painter();
    let s = egui::Stroke::new(
        if size > 30. { 2.5_f32 } else { 1.6_f32 },
        if ui.visuals().dark_mode {
            ACCENT
        } else {
            Color32::from_rgb(21, 87, 132)
        },
    );
    let point = |x, y| pos2(r.min.x + size * x, r.min.y + size * y);
    p.rect_stroke(
        Rect::from_min_max(point(0.05, 0.14), point(0.95, 0.76)),
        3.,
        s,
        egui::StrokeKind::Inside,
    );
    p.line_segment([point(0.50, 0.76), point(0.50, 0.90)], s);
    p.line_segment([point(0.30, 0.90), point(0.70, 0.90)], s);
}
fn row(ui: &mut Ui, name: &str, detail: &str, stacked: bool, action: &str) -> bool {
    let mut click = false;
    ui.horizontal(|ui| {
        monitor(ui, 24.);
        if stacked {
            ui.vertical(|ui| {
                ui.label(RichText::new(name).strong());
                muted(ui, detail)
            });
        } else {
            ui.label(RichText::new(name).strong());
            muted(ui, detail);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            click = ui.button(action).clicked()
        });
    });
    ui.separator();
    click
}
impl App {
    pub(super) fn library(&mut self, ctx: &Context) {
        let l = self.lang;
        egui::TopBottomPanel::top("masthead")
            .exact_height(49.)
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.add_space(14.);
                    monitor(ui, 21.);
                    ui.label(RichText::new("Leftcar").size(19.).strong());
                    muted(ui, l.text("뷰어", "Viewer"));
                    if self.page != Page::Home || !self.known.is_empty() {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_space(14.);
                            if ui
                                .checkbox(&mut self.prefs.light, l.text("밝은 테마", "Light theme"))
                                .changed()
                            {
                                theme(ctx, self.prefs.light);
                                if let Err(e) = std::fs::write(
                                    self.dir.join("appearance.json"),
                                    serde_json::to_vec(&self.prefs).unwrap(),
                                ) {
                                    self.error = Some(e.to_string().into())
                                }
                            }
                        });
                    }
                });
            });
        egui::CentralPanel::default().show(ctx, |ui| {
            let available = ui.available_width();
            let first = self.page == Page::Home && self.known.is_empty();
            let top = if first {
                (ui.available_height() * 0.29).clamp(50., 230.)
            } else {
                24.
            };
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(top);
                        ui.allocate_ui_with_layout(
                            vec2(
                                (available - 48.).clamp(1., if first { 480. } else { 870. }),
                                0.,
                            ),
                            Layout::top_down(Align::Min),
                            |ui| {
                                if self.page != Page::Home
                                    && ui.button(l.text("←  내 컴퓨터", "←  Computers")).clicked()
                                {
                                    self.home();
                                    return;
                                }
                                match self.page {
                                    Page::Home => self.home_page(ui),
                                    Page::Add => self.add_page(ui),
                                    Page::Displays => self.display_page(ui),
                                }
                            },
                        );
                    });
                });
        });
    }
    fn home_page(&mut self, ui: &mut Ui) {
        let l = self.lang;
        if self.known.is_empty() {
            monitor(ui, 46.);
            ui.add_space(1.);
            title(
                ui,
                l.text("첫 컴퓨터 연결하기", "Connect your first computer"),
            );
            muted(
                ui,
                l.text(
                    "컴퓨터에서 Leftcar를 열고 ‘연결 코드 만들기’를 누르세요.",
                    "On your computer, open Leftcar and create a pairing code.",
                ),
            );
            ui.add_space(6.);
            if primary(ui, l.add()).clicked() {
                self.add(ui.ctx())
            }
        } else {
            title(ui, l.computers());
            ui.separator();
            for c in self.known.clone() {
                let detail = if c.name == c.host {
                    format!("{} {}", l.text("포트", "Port"), c.port)
                } else {
                    c.target()
                };
                if row(
                    ui,
                    &c.name,
                    &detail,
                    ui.available_width() < 670.,
                    l.connect(),
                ) {
                    self.connect(c, ui.ctx());
                    return;
                }
            }
            if ui.button(l.add()).clicked() {
                self.add(ui.ctx())
            }
        }
        if let Some(e) = &self.error {
            ui.label(e.text(l));
        }
    }
    fn add_page(&mut self, ui: &mut Ui) {
        let l = self.lang;
        if let Some(id) = self.form.focus_next.take() {
            ui.memory_mut(|m| m.request_focus(id.into()));
        }
        title(ui, l.text("컴퓨터 추가", "Add computer"));
        let pending = self.busy.is_some();
        ui.add_enabled_ui(!pending, |ui| {
            ui.label(RichText::new(l.text("주변 컴퓨터", "Nearby computers")).strong());
            ui.separator();
            let hosts = self
                .discovery
                .as_ref()
                .map(Discovery::list)
                .unwrap_or_default();
            if hosts.is_empty() {
                muted(
                    ui,
                    l.text(
                        "같은 네트워크에서 컴퓨터를 찾는 중…",
                        "Looking for computers on this network…",
                    ),
                )
            }
            for c in hosts {
                if row(
                    ui,
                    &c.name,
                    &c.target(),
                    ui.available_width() < 670.,
                    l.connect(),
                ) {
                    self.form.manual = false;
                    self.form.link_mode = false;
                    self.form.chosen = Some(c);
                    self.form.code.clear();
                    self.error = None;
                    self.form.focus_next = Some("pair-code");
                    ui.ctx().request_repaint();
                }
            }
            if ui
                .button(l.text("→  주소로 연결", "→  Connect by address"))
                .clicked()
            {
                self.form.manual = true;
                self.form.link_mode = false;
                self.form.chosen = None;
                self.error = None;
                self.form.focus_next = Some("manual-host");
                ui.ctx().request_repaint();
            }
            if self.form.manual || self.form.chosen.is_some() {
                ui.separator();
                if self.form.link_mode {
                    if let Some(qr) =
                        viewer_app_core::pairing::parse_qr_payload(self.form.link.trim())
                    {
                        muted(
                            ui,
                            format!(
                                "{}: {}:{}",
                                l.text("연결할 컴퓨터", "Computer to connect"),
                                qr.host,
                                qr.port
                            ),
                        );
                    }
                } else if self.form.manual {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            let lbl = ui.label(l.text("컴퓨터 주소", "Computer address")).id;
                            ui.add(
                                TextEdit::singleline(&mut self.form.host)
                                    .id("manual-host".into())
                                    .hint_text("192.168.1.10")
                                    .desired_width(235.),
                            )
                            .labelled_by(lbl);
                        });
                        ui.vertical(|ui| {
                            let lbl = ui.label(l.text("포트", "Port")).id;
                            ui.add(
                                TextEdit::singleline(&mut self.form.port)
                                    .desired_width(80.)
                                    .char_limit(5),
                            )
                            .labelled_by(lbl);
                        });
                    });
                } else if let Some(c) = &self.form.chosen {
                    ui.label(RichText::new(&c.name).strong());
                }
                if self.form.manual {
                    let lbl = ui.label(l.text("컴퓨터 이름 (선택)", "Computer name (optional)"));
                    ui.text_edit_singleline(&mut self.form.computer_name)
                        .labelled_by(lbl.id);
                }
                let label = if self.form.link_mode {
                    l.text(
                        "컴퓨터에서 복사한 연결 링크",
                        "Pairing link from the computer",
                    )
                } else {
                    l.text(
                        "컴퓨터 화면의 6자리 연결 코드",
                        "6-digit code on the computer",
                    )
                };
                let lbl = ui.label(label).id;
                let mut enter = false;
                ui.horizontal(|ui| {
                    let edit = if self.form.link_mode {
                        TextEdit::singleline(&mut self.form.link)
                            .desired_width(250.)
                            .password(true)
                    } else {
                        TextEdit::singleline(&mut self.form.code)
                            .char_limit(6)
                            .desired_width(115.)
                            .font(egui::TextStyle::Monospace)
                            .hint_text("000000")
                    };
                    let r = ui.add(edit.id("pair-code".into())).labelled_by(lbl);
                    enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if primary(
                        ui,
                        if self.error.is_some() {
                            l.retry()
                        } else {
                            l.connect()
                        },
                    )
                    .clicked()
                    {
                        enter = true
                    }
                });
                if enter {
                    self.pair(ui.ctx());
                }
                if let Some(reason) = &self.error {
                    ui.label(reason.text(l));
                }
                if ui
                    .selectable_label(
                        self.form.link_mode,
                        if self.form.link_mode {
                            l.text("←  연결 코드 입력", "←  Enter code")
                        } else {
                            l.text("↗  연결 링크 사용", "↗  Use pairing link")
                        },
                    )
                    .clicked()
                {
                    self.form.link_mode = !self.form.link_mode;
                    self.form.focus_next = Some("pair-code");
                    ui.ctx().request_repaint();
                    self.error = None;
                }
            }
        });
        if let Some(status) = &self.busy {
            ui.label(status.text(l));
            if ui.button(l.text("×  취소", "×  Cancel")).clicked() {
                self.bridge = None;
                self.busy = None
            }
        }
        if !self.form.manual && self.form.chosen.is_none() {
            if let Some(e) = &self.error {
                ui.label(e.text(l));
            }
        }
    }
    fn pair(&mut self, ctx: &Context) {
        let action = if self.form.link_mode && !self.form.link.trim().is_empty() {
            Action::PairLink(self.form.link.trim().into())
        } else if !self.form.link_mode && crate::cli::code_ok(&self.form.code) {
            Action::Pair(self.form.code.clone())
        } else {
            self.error = Some(Message::new(|l| {
                l.text(
                    "연결 링크 또는 6자리 연결 코드를 확인해 주세요.",
                    "Check the pairing link or six-digit code.",
                )
                .into()
            }));
            return;
        };
        let mut c = if self.form.link_mode {
            let Some(qr) = viewer_app_core::pairing::parse_qr_payload(self.form.link.trim()) else {
                self.error = Some(self.problem("invalid pairing QR payload".into()));
                return;
            };
            self.form
                .chosen
                .clone()
                .filter(|c| c.host == qr.host && c.port == qr.port)
                .unwrap_or_else(|| Computer {
                    name: qr.host.clone(),
                    host: qr.host,
                    port: qr.port,
                })
        } else if let Some(c) = self.form.chosen.clone() {
            c
        } else {
            let host = self.form.host.trim();
            let port = crate::cli::port(&self.form.port);
            if host.is_empty() || port.is_err() {
                self.error = Some(Message::new(|l| {
                    l.text(
                        "주소와 포트를 확인해 주세요.",
                        "Check the address and port.",
                    )
                    .into()
                }));
                return;
            }
            Computer {
                name: host.into(),
                host: host.into(),
                port: port.unwrap(),
            }
        };
        if self.form.manual && !self.form.computer_name.trim().is_empty() {
            c.name = self.form.computer_name.trim().to_owned();
        } else if c.name == c.host {
            let nearby = self
                .discovery
                .as_ref()
                .map(Discovery::list)
                .unwrap_or_default();
            if let Some(known) = self
                .known
                .iter()
                .chain(&nearby)
                .find(|k| k.host == c.host && k.port == c.port && k.name != k.host)
            {
                c.name.clone_from(&known.name);
            }
        }
        if self.attach(c, ctx) {
            self.busy = Some(Message::new(|l| l.text("연결 중…", "Connecting…").into()));
            self.send(action)
        }
    }
    fn display_page(&mut self, ui: &mut Ui) {
        let l = self.lang;
        if let Some(c) = &self.computer {
            muted(ui, &c.name)
        }
        title(ui, l.text("열어 볼 화면 선택", "Choose a display"));
        ui.separator();
        let narrow = ui.ctx().content_rect().width() < 720.;
        ui.add_enabled_ui(self.busy.is_none(), |ui| {
            if !self.displays.is_empty()
                && ui.button(l.text("↗  모두 열기", "↗  Open all")).clicked()
            {
                for d in self.displays.clone() {
                    self.open(d, ui.ctx());
                }
            }
            for d in self.displays.clone() {
                let label = if d.name.is_empty() {
                    format!("{} {}", l.text("화면", "Display"), d.index + 1)
                } else {
                    d.name.clone()
                };
                if row(
                    ui,
                    &label,
                    &format!("{} × {}", d.width, d.height),
                    narrow,
                    l.text("↗  열기", "↗  Open"),
                ) {
                    self.open(d, ui.ctx());
                    break;
                }
            }
        });
        if let Some(r) = &self.recovery {
            ui.collapsing(
                l.text("세션 복구 정보", "Session recovery details"),
                |ui| {
                    ui.label(r.text(l));
                },
            );
        }
        if let Some(b) = &self.busy {
            ui.label(b.text(l));
        } else if self.error.is_some() || self.displays.is_empty() {
            ui.label(self.error.as_ref().map(|e| e.text(l)).unwrap_or(l.text(
                "공유된 화면이 없습니다. 컴퓨터에서 화면 공유를 허용하세요.",
                "No displays shared. Allow display access on the computer.",
            )));
            if ui.button(l.retry()).clicked() {
                self.catalog()
            }
        }
    }
}
