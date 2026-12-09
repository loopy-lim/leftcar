use super::{
    layout::Dock,
    msg,
    stream::Stream,
    video::{Rect, Video},
};
use gtk::{
    gdk::{self, EventMask, ScrollDirection},
    glib::{self, Propagation},
    prelude::*,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    sync::{mpsc, Arc},
    time::{Duration, Instant},
};
use tauri::WebviewWindow;
use viewer_desktop::InputEvent;

struct Split {
    root: gtk::Box,
    web: webkit2gtk::WebView,
    bar: gtk::ScrolledWindow,
    hit: gtk::EventBox,
    area: gtk::GLArea,
    stream: Arc<Stream>,
    visible: Cell<bool>,
}
impl Split {
    fn layout(&self) {
        let l = *self.stream.layout.lock().unwrap();
        let visible = self.visible.get();
        self.web.set_vexpand(!visible);
        self.web
            .set_height_request(if visible { l.height } else { -1 });
        self.bar.set_vexpand(!visible);
        self.bar
            .set_height_request(if visible { l.height } else { -1 });
        self.root
            .set_child_packing(&self.bar, !visible, true, 0, gtk::PackType::Start);
        self.root
            .reorder_child(&self.bar, if l.dock == Dock::Top { 0 } else { 1 });
        self.hit.set_visible(visible);

        if visible {
            self.area.queue_render();
        }
    }
}
thread_local! {static SPLITS:RefCell<HashMap<String,Split>>=RefCell::new(HashMap::new());}
pub fn visible(label: String, on: bool) {
    glib::idle_add_once(move || {
        SPLITS.with_borrow(|all| {
            if let Some(split) = all.get(&label) {
                split.visible.set(on);
                split.layout();
            }
        })
    });
}
pub fn redraw(label: String) {
    glib::idle_add_once(move || {
        SPLITS.with_borrow(|all| {
            if let Some(s) = all.get(&label) {
                s.area.queue_render();
            }
        })
    });
}
pub fn update(window: &WebviewWindow, visible: Option<bool>) -> Result<(), String> {
    let label = window.label().to_string();
    window
        .run_on_main_thread(move || {
            SPLITS.with_borrow(|all| {
                if let Some(split) = all.get(&label) {
                    if let Some(v) = visible {
                        split.visible.set(v);
                    }
                    split.layout();
                }
            })
        })
        .map_err(msg)
}
pub fn remove(label: &str) {
    SPLITS.with_borrow_mut(|m| {
        if let Some(split) = m.remove(label) {
            split.root.remove(&split.hit);
            split.web.set_vexpand(true);
            split.web.set_height_request(-1);
            split.bar.set_height_request(-1);
            split.bar.set_vexpand(true);
            split
                .root
                .set_child_packing(&split.bar, true, true, 0, gtk::PackType::Start);
        }
    });
}
pub fn install(window: &WebviewWindow, s: Arc<Stream>) -> Result<(), String> {
    let (tx, rx) = mpsc::sync_channel(1);
    window
        .with_webview(move |w| {
            let result = attach(w.inner(), s);
            let _ = tx.send(result);
        })
        .map_err(msg)?;
    rx.recv_timeout(Duration::from_secs(10)).map_err(msg)?
}
fn attach(web: webkit2gtk::WebView, s: Arc<Stream>) -> Result<(), String> {
    let root = web
        .parent()
        .and_then(|w| w.downcast::<gtk::Box>().ok())
        .ok_or("unexpected WebKit parent")?;
    let window = root
        .toplevel()
        .and_then(|w| w.downcast::<gtk::ApplicationWindow>().ok())
        .ok_or("missing GTK viewer window")?;
    if root.children().len() != 1 {
        return Err("unexpected WebKit siblings".into());
    }
    let area = gtk::GLArea::new();
    area.set_required_version(3, 2);
    area.set_auto_render(false);
    area.set_hexpand(true);
    area.set_vexpand(true);
    let hit = gtk::EventBox::new();
    hit.set_hexpand(true);
    hit.set_vexpand(true);
    hit.set_above_child(true);
    hit.add(&area);
    hit.add_events(
        EventMask::POINTER_MOTION_MASK
            | EventMask::BUTTON_PRESS_MASK
            | EventMask::BUTTON_RELEASE_MASK
            | EventMask::SCROLL_MASK
            | EventMask::SMOOTH_SCROLL_MASK,
    );
    let rect = Rc::new(Cell::new(Rect::default()));
    let video: Rc<RefCell<Option<Video>>> = Rc::default();
    let renderer = video.clone();
    let paint = s.clone();
    let picture = rect.clone();
    area.connect_render(move |a, ctx| {
        let draw = || -> Result<(), String> {
            let mut v = renderer.borrow_mut();
            if v.is_none() {
                *v = Some(Video::new(ctx.uses_es())?);
            }
            let frame = paint.frame.lock().unwrap().take();
            let started = Instant::now();
            let viewport = [
                a.allocated_width() * a.scale_factor(),
                a.allocated_height() * a.scale_factor(),
            ];
            let r = v.as_mut().unwrap().draw(
                viewport,
                frame.as_ref(),
                paint.layout.lock().unwrap().scale_mode,
            )?;
            picture.set(r);
            if frame.is_some() {
                paint.painted(started.elapsed());
            }
            Ok(())
        };
        if let Err(e) = draw() {
            paint.failure(e);
        }
        Propagation::Stop
    });
    area.connect_unrealize(move |a| {
        a.make_current();
        if let Some(v) = video.borrow_mut().take() {
            if a.error().is_none() {
                v.delete();
            }
        }
    });
    let check = s.clone();
    area.connect_realize(move |a| {
        a.make_current();
        if let Some(error) = a.error() {
            check.failure(error.to_string());
        }
    });
    let stream = s.clone();
    area.connect_resize(move |a, w, h| {
        if w >= 16 && h >= 16 {
            let hz = a
                .window()
                .and_then(|w| a.display().monitor_at_window(&w))
                .map(|m| ((m.refresh_rate() + 500) / 1000).max(0) as u32)
                .unwrap_or(0);
            stream.allocated([w as u32, h as u32], hz);
            a.queue_render();
        }
    });
    let point = move |w: &gtk::EventBox, (x, y): (f64, f64)| {
        let dpi = w.scale_factor() as f64;
        rect.get().normalize(x * dpi, y * dpi)
    };
    let coords = point.clone();
    let stream = s.clone();
    hit.connect_motion_notify_event(move |w, e| {
        stream.pointer(coords(w, e.position()), None);
        Propagation::Stop
    });
    let button = move |n| match n {
        1 => Some(1),
        2 => Some(4),
        3 => Some(2),
        8 => Some(8),
        9 => Some(16),
        _ => None,
    };
    let coords = point.clone();
    let stream = s.clone();
    let focus = web.clone();
    hit.connect_button_press_event(move |w, e| {
        focus.grab_focus();
        if e.event_type() == gdk::EventType::ButtonPress {
            if let Some(b) = button(e.button()) {
                stream.pointer(coords(w, e.position()), Some((b, true)));
            }
        }
        Propagation::Stop
    });
    let coords = point.clone();
    let stream = s.clone();
    hit.connect_button_release_event(move |w, e| {
        if let Some(b) = button(e.button()) {
            stream.pointer(coords(w, e.position()), Some((b, false)));
        }
        Propagation::Stop
    });
    let stream = s.clone();
    hit.connect_scroll_event(move |w, e| {
        if point(w, e.position()).is_some_and(|(_, _, hit)| hit) {
            let (dx, dy) = match e.direction() {
                ScrollDirection::Up => (0., -1.),
                ScrollDirection::Down => (0., 1.),
                ScrollDirection::Right => (1., 0.),
                ScrollDirection::Left => (-1., 0.),
                ScrollDirection::Smooth => e.delta(),
                _ => (0., 0.),
            };
            let _ = stream.input(InputEvent::Scroll {
                h: (-dx * 1000.).round() as i32,
                v: (-dy * 1000.).round() as i32,
            });
        }
        Propagation::Stop
    });
    let pending = Rc::new(Cell::new(None::<glib::SourceId>));
    let stream = s.clone();
    window.connect_configure_event(move |w, _| {
        if let Some(id) = pending.take() {
            id.remove();
        }
        let stream = stream.clone();
        let weak = w.downgrade();
        let holder = pending.clone();
        pending.set(Some(glib::timeout_add_local_once(
            Duration::from_millis(250),
            move || {
                holder.take();
                let Some(w) = weak.upgrade() else { return };
                if w.window().is_none_or(|v| {
                    v.state()
                        .intersects(gdk::WindowState::ICONIFIED | gdk::WindowState::FULLSCREEN)
                }) {
                    return;
                }
                let (width, height) = w.size();
                let pos = (!w.display().type_().name().contains("Wayland")).then(|| {
                    let (x, y) = w.position();
                    [x as f64, y as f64]
                });
                if width > 0 && height > 0 {
                    if let Err(e) = stream.edit_layout(|l| {
                        l.size = Some([width as f64, height as f64]);
                        l.position = pos;
                    }) {
                        eprintln!("viewer geometry: {e}");
                    }
                }
            },
        )));
        false
    });
    root.remove(&web);
    root.set_orientation(gtk::Orientation::Vertical);
    root.pack_start(&hit, true, true, 0);
    // WebKit retains its previous full-window natural height; a non-propagating bar keeps that height out of GtkBox allocation.
    let bar = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
    bar.set_policy(gtk::PolicyType::External, gtk::PolicyType::External);
    bar.set_propagate_natural_height(false);
    bar.add(&web);
    root.pack_start(&bar, false, true, 0);
    root.show_all();
    let label = s.label.clone();
    let split = Split {
        root,
        web,
        bar,
        hit,
        area,
        stream: s,
        visible: Cell::new(false),
    };
    split.layout();
    split.web.grab_focus();
    SPLITS.with_borrow_mut(|all| all.insert(label, split));
    Ok(())
}
