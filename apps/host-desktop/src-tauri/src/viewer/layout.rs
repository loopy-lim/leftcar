use super::{msg, Computer, Display};
use crate::settings::ViewScale;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::Path, sync::Mutex};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Dock {
    Top,
    #[default]
    Bottom,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Layout {
    pub size: Option<[f64; 2]>,
    pub position: Option<[f64; 2]>,
    pub dock: Dock,
    pub height: i32,
    pub max_fps: u32,
    pub scale_mode: ViewScale,
    #[serde(default)]
    pub scale_override: bool,
    #[serde(default)]
    pub diagnostics_override: Option<bool>,
    #[serde(default)]
    pub collapsed: bool,
    #[serde(default)]
    pub diagnostics: bool,
}
impl Layout {
    pub fn new(fps: u32, scale: ViewScale, diagnostics: bool) -> Self {
        Self {
            size: None,
            position: None,
            dock: Dock::Bottom,
            height: if diagnostics { 150 } else { 30 },
            max_fps: fps.clamp(1, 90),
            scale_mode: scale,
            scale_override: false,
            diagnostics_override: None,
            diagnostics,
            collapsed: false,
        }
    }
    pub fn defaults(&mut self, scale: ViewScale, diagnostics: bool) {
        if !self.scale_override {
            self.scale_mode = scale;
        }
        let next = self.diagnostics_override.unwrap_or(diagnostics);
        if next == self.diagnostics {
            return;
        }
        self.diagnostics = next;
        if self.collapsed {
            self.height = 12;
        } else if self.diagnostics {
            self.height = self.height.max(96);
        } else {
            self.height = 30;
        }
    }
    pub fn key(computer: &Computer, display: &Display) -> String {
        serde_json::to_string(&(
            &computer.host,
            computer.port,
            &display.source_id,
            display.source_id.is_none().then_some(display.index),
        ))
        .unwrap()
    }
    pub fn geometry(
        self,
        monitors: &[Bounds],
        current: Option<Bounds>,
    ) -> ([f64; 2], Option<[f64; 2]>) {
        let size = |m: Option<Bounds>| {
            let mut s = self
                .size
                .filter(|s| s.iter().all(|n| n.is_finite() && *n > 0.))
                .unwrap_or_else(|| {
                    m.map_or([960., 540.], |m| {
                        [(m.w * 0.6).floor().min(960.), (m.h * 0.6).floor().min(540.)]
                    })
                });
            if let Some(m) = m {
                s = [s[0].min(m.w), s[1].min(m.h)];
            }
            [s[0].max(480.), s[1].max(320.)]
        };
        if let Some([x, y]) = self.position.filter(|p| p.iter().all(|n| n.is_finite())) {
            for &m in monitors {
                let [w, h] = size(Some(m));
                if x + w > m.x && y + h > m.y && x < m.x + m.w && y < m.y + m.h {
                    return (
                        [w, h],
                        Some([
                            x.clamp(m.x, (m.x + m.w - w).max(m.x)),
                            y.clamp(m.y, (m.y + m.h - h).max(m.y)),
                        ]),
                    );
                }
            }
        }
        (size(current), None)
    }
}
#[derive(Clone, Copy)]
pub struct Bounds {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}
impl From<tauri::Monitor> for Bounds {
    fn from(m: tauri::Monitor) -> Self {
        let s = m.size().to_logical::<f64>(m.scale_factor());
        let p = m.position().to_logical::<f64>(m.scale_factor());
        Self {
            x: p.x,
            y: p.y,
            w: s.width,
            h: s.height,
        }
    }
}

static WINDOW_STORE: Mutex<()> = Mutex::new(());
#[derive(PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub(super) enum StoredLayout {
    Current(Layout),
    Legacy(LegacyLayout),
}
#[derive(PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LegacyLayout {
    position: Option<[f64; 2]>,
    size: Option<[f64; 2]>,
    dock: Dock,
    collapsed: bool,
}
impl StoredLayout {
    fn restore(self, default: Layout) -> Layout {
        match self {
            Self::Current(layout) => layout,
            Self::Legacy(l) => Layout {
                size: l.size,
                position: l.position,
                dock: l.dock,
                collapsed: l.collapsed,
                height: if l.collapsed { 12 } else { default.height },
                ..default
            },
        }
    }
}
type Records = BTreeMap<String, StoredLayout>;
fn records(path: &Path) -> Result<Records, String> {
    match fs::File::open(path) {
        Ok(f) => match serde_json::from_reader::<_, BTreeMap<String, serde_json::Value>>(f) {
            Ok(map) => Ok(map
                .into_iter()
                .filter_map(|(key, value)| Some((key, serde_json::from_value(value).ok()?)))
                .collect()),
            Err(e) if e.is_io() => Err(msg(e)),
            Err(_) => Ok(Records::new()),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Records::new()),
        Err(e) => Err(msg(e)),
    }
}
pub fn load(dir: &Path, key: &str, default: Layout) -> Result<Layout, String> {
    let mut layout = records(&dir.join("windows.json"))?
        .remove(key)
        .map_or(default, |l| l.restore(default));
    layout.defaults(default.scale_mode, default.diagnostics);
    Ok(layout)
}
pub fn save(dir: &Path, key: &str, layout: Layout) -> Result<(), String> {
    let _lock = WINDOW_STORE.lock().unwrap();
    let path = dir.join("windows.json");
    let mut data = records(&path)?;
    let layout = StoredLayout::Current(layout);
    if data.get(key) == Some(&layout) {
        return Ok(());
    }
    data.insert(key.to_owned(), layout);
    let tmp = dir.join(format!(".windows-{}", uuid::Uuid::new_v4()));
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let file = opts.open(&tmp).map_err(msg)?;
    let r = serde_json::to_writer(file, &data)
        .map_err(msg)
        .and_then(|_| fs::rename(&tmp, path).map_err(msg));
    if r.is_err() {
        let _ = fs::remove_file(tmp);
    }
    r
}

pub fn shape(src: [u32; 2], px: [u32; 2], max: u32, hz: u32) -> [u32; 3] {
    let factor = (px[0].min(8192) as f64 / src[0].max(1) as f64)
        .min(px[1].min(8192) as f64 / src[1].max(1) as f64)
        .min(1.);
    let even = |v: u32| ((v as f64 * factor).round() as u32 & !1).clamp(2, 8192);
    [
        even(src[0]),
        even(src[1]),
        max.min(if hz == 0 { 90 } else { hz }).clamp(1, 90),
    ]
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn final_rect_intersects_monitor_or_omits_position() {
        let mut l = Layout::new(60, ViewScale::Fit, false);
        l.size = Some([480., 400.]);
        l.position = Some([-20., -200.]);
        let m = Bounds {
            x: 0.,
            y: 0.,
            w: 800.,
            h: 600.,
        };
        assert_eq!(l.geometry(&[m], Some(m)), ([480., 400.], Some([0., 0.])));
        l.position = Some([-600., 0.]);
        assert_eq!(l.geometry(&[m], Some(m)).1, None);
        l.position = Some([20., 0.]);
        assert_eq!(l.geometry(&[], Some(m)), ([480., 400.], None));
    }
    #[test]
    fn device_pixels_and_all_three_caps() {
        assert_eq!(
            shape([1920, 1080], [480 * 2, 300 * 2], 120, 60),
            [960, 540, 60]
        );
        assert_eq!(
            shape([16384, 8192], [20000, 20000], 100, 0),
            [8192, 4096, 90]
        );
        assert_eq!(shape([1920, 1080], [4000, 4000], 30, 144), [1920, 1080, 30]);
    }
}
