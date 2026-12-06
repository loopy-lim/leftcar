use crate::engine_bridge::{Computer, Display};
use egui::{vec2, Context, Pos2, Rect, Vec2, ViewportBuilder};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

pub fn key(c: &Computer, d: &Display) -> String {
    serde_json::to_string(&(
        &c.host,
        c.port,
        d.source_id.as_deref(),
        d.source_id.is_none().then_some(d.index),
    ))
    .unwrap()
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Dock {
    Top,
    #[default]
    Bottom,
}

impl Dock {
    pub fn switched(self) -> Self {
        match self {
            Self::Top => Self::Bottom,
            Self::Bottom => Self::Top,
        }
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    pub position: Option<[f32; 2]>,
    pub size: Option<[f32; 2]>,
    pub dock: Dock,
    pub collapsed: bool,
}

const MIN: Vec2 = vec2(480., 320.);
impl Layout {
    fn restore_size(self, monitor: Option<Vec2>) -> Vec2 {
        let default = vec2(960., 540.);
        let size = self
            .size
            .map(Vec2::from)
            .filter(|s| s.is_finite() && s.x > 0. && s.y > 0.)
            .unwrap_or_else(|| monitor.map_or(default, |m| default.min((m * 0.6).floor())));
        monitor.map_or(size, |m| size.min(m)).max(MIN)
    }
    pub fn builder(self, ctx: &Context) -> ViewportBuilder {
        let (size, position) = ctx.input(|i| {
            let current = i.viewport();
            let position = self.position.map(Pos2::from).filter(|p| p.is_finite());
            if let (Some(pos), Some(_)) = (position, current.outer_rect) {
                for v in i
                    .raw
                    .viewports
                    .values()
                    .filter(|v| v.fullscreen == Some(true))
                {
                    if let Some(bounds) = v.outer_rect.filter(|r| Some(r.size()) == v.monitor_size)
                    {
                        let size = self.restore_size(Some(bounds.size()));
                        if bounds
                            .intersect(Rect::from_min_size(pos, size))
                            .is_positive()
                        {
                            let max = (bounds.max - size).max(bounds.min);
                            return (size, Some(pos.clamp(bounds.min, max)));
                        }
                    }
                }
            }
            (self.restore_size(current.monitor_size), None)
        });
        let builder = ViewportBuilder::default()
            .with_app_id("leftcar-viewer-stream")
            .with_inner_size(size)
            .with_min_inner_size(MIN)
            .with_resizable(true)
            .with_fullscreen(false)
            .with_maximized(false);
        if let Some(position) = position {
            builder.with_position(position)
        } else {
            builder
        }
    }
    pub fn observe(&mut self, ctx: &Context) {
        ctx.input(|i| {
            let v = i.viewport();
            if v.fullscreen == Some(true) || v.minimized == Some(true) {
                return;
            }
            let size = i.viewport_rect().size();
            if size.is_finite() && size.x > 0. && size.y > 0. {
                self.size = Some(size.into());
                self.position = v.outer_rect.map(|r| r.min.into());
            }
        });
    }
}

pub struct Store {
    path: PathBuf,
    records: BTreeMap<String, Layout>,
}
impl Store {
    pub fn load(dir: &Path) -> Self {
        let path = dir.join("windows.json");
        let records = fs::read(&path)
            .ok()
            .and_then(|s| serde_json::from_slice(&s).ok())
            .unwrap_or_default();
        Self { path, records }
    }
    pub fn get(&self, key: &str) -> Layout {
        self.records.get(key).copied().unwrap_or_default()
    }
    pub fn save(&mut self, key: &str, layout: Layout) -> io::Result<()> {
        if self.records.get(key) == Some(&layout) {
            return Ok(());
        }
        let mut records = self.records.clone();
        records.insert(key.to_owned(), layout);
        let temp = self
            .path
            .with_extension(format!("{}.tmp", std::process::id()));
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let f = opts.open(&temp)?;
        if let Err(e) = serde_json::to_writer(f, &records)
            .map_err(io::Error::from)
            .and_then(|_| fs::rename(&temp, &self.path))
        {
            let _ = fs::remove_file(temp);
            return Err(e);
        }
        self.records = records;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;
    #[test]
    fn compact_default_and_saved_sizes_respect_monitor_and_minimum() {
        let mut layout = Layout::default();
        let monitor = Some(vec2(1500., 900.));
        assert_eq!(layout.restore_size(monitor), vec2(900., 540.));
        layout.size = Some([100., 200.]);
        assert_eq!(layout.restore_size(monitor), MIN);
        layout.size = Some([3000., 600.]);
        assert_eq!(layout.restore_size(monitor), vec2(1500., 600.));
        assert_eq!(layout.restore_size(None), vec2(3000., 600.));
    }
    #[test]
    fn builder_restores_size_but_positions_only_with_real_monitor_bounds() {
        let monitor = Rect::from_min_size(pos2(-1920., 0.), vec2(1920., 1080.));
        let layout = Layout {
            position: Some([-1800., 50.]),
            size: Some([640., 480.]),
            ..Default::default()
        };
        for (fullscreen, outer, size, expected) in [
            (false, None, Some(monitor.size()), None),
            (false, Some(monitor), Some(monitor.size()), None),
            (true, Some(monitor), None, None),
            (
                true,
                Some(monitor),
                Some(monitor.size()),
                Some(pos2(-1800., 50.)),
            ),
        ] {
            let mut raw = egui::RawInput::default();
            let v = raw.viewports.get_mut(&egui::ViewportId::ROOT).unwrap();
            v.monitor_size = size;
            v.outer_rect = outer;
            v.fullscreen = Some(fullscreen);
            let _ = Context::default().run(raw, |ctx| {
                let b = layout.builder(ctx);
                assert_eq!(b.inner_size, Some(vec2(640., 480.)));
                assert_eq!(b.position, expected);
            });
        }
    }
    #[test]
    fn wayland_tiled_size_is_saved_without_inventing_a_position() {
        let ctx = Context::default();
        let mut raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, MIN)),
            ..Default::default()
        };
        raw.viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .maximized = Some(true);
        let mut layout = Layout::default();
        let _ = ctx.run(raw.clone(), |ctx| layout.observe(ctx));
        assert_eq!(layout.size, Some([480., 320.]));
        assert_eq!(layout.position, None);
        raw.viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .fullscreen = Some(true);
        raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(1920., 1080.)));
        let _ = ctx.run(raw, |ctx| layout.observe(ctx));
        assert_eq!(layout.size, Some([480., 320.]));
    }
    #[test]
    fn bar_dock_and_collapse_survive_reopen() {
        let dir = std::env::temp_dir().join(format!("leftcar-window-store-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("windows.json"), b"bad").unwrap();
        let mut store = Store::load(&dir);
        let mut layout = store.get("window");
        layout.dock = layout.dock.switched();
        layout.collapsed = true;
        store.save("window", layout).unwrap();
        assert_eq!(Store::load(&dir).get("window"), layout);
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            assert_eq!(
                fs::metadata(dir.join("windows.json")).unwrap().mode() & 0o777,
                0o600
            );
        }
        layout.dock = layout.dock.switched();
        layout.collapsed = false;
        assert_eq!(layout, Layout::default());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn source_keys_do_not_depend_on_label_or_catalog_order() {
        let mut c = Computer {
            host: "host".into(),
            name: "Desk".into(),
            port: 1,
        };
        let mut d = Display {
            source_id: Some("panel".into()),
            index: 0,
            name: String::new(),
            width: 1,
            height: 1,
        };
        let first = key(&c, &d);
        d.index = 2;
        c.name = "Renamed".into();
        assert_eq!(key(&c, &d), first);
        d.source_id = None;
        assert_ne!(key(&c, &d), first);
        let second = key(&c, &d);
        c.port = 2;
        assert_ne!(key(&c, &d), second);
    }
}
