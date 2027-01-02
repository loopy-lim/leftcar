#[cfg(target_os = "linux")]
mod platform {
    use crate::{TrayAction, TraySnapshotInput, TrayUpdateOutput};
    use ksni::blocking::{Handle, TrayMethods};
    use ksni::menu::{MenuItem, StandardItem};
    use ksni::{Category, Icon, Status, ToolTip, Tray};
    use std::collections::VecDeque;
    use std::io::Cursor;
    use std::sync::{Mutex, Once, OnceLock};
    use std::time::{Duration, Instant};

    const TRAY_ICON: &[u8] = include_bytes!("../../src-tauri/icons/64x64.png");
    const TRAY_ICON_EDGE: i32 = 64;
    const LIVE_DOT_CENTER: (i32, i32) = (48, 48);
    const LIVE_DOT_RADIUS: i32 = 10;
    const LIVE_DOT_RING: i32 = 12;
    const LIVE_RGB: [u8; 3] = [0x50, 0x55, 0xBE];
    const MAX_QUEUED_ACTIONS: usize = 32;
    const RESPAWN_COOLDOWN: Duration = Duration::from_secs(15);

    pub struct TrayModel {
        pub snapshot: TraySnapshotInput,
    }

    impl Tray for TrayModel {
        fn id(&self) -> String {
            "leftcar-host".into()
        }

        fn title(&self) -> String {
            self.snapshot.title.clone()
        }

        fn status(&self) -> Status {
            Status::Active
        }

        fn category(&self) -> Category {
            Category::ApplicationStatus
        }

        fn icon_name(&self) -> String {
            String::new()
        }

        fn icon_pixmap(&self) -> Vec<Icon> {
            vec![tray_icon(self.snapshot.sharing)]
        }

        fn tool_tip(&self) -> ToolTip {
            ToolTip {
                title: self.snapshot.title.clone(),
                description: self.snapshot.detail.clone(),
                ..Default::default()
            }
        }

        fn activate(&mut self, _x: i32, _y: i32, _xdg_token: Option<String>) {
            push_action(TrayAction::Activate);
        }

        fn menu(&self) -> Vec<MenuItem<Self>> {
            let mut items = vec![
                menu_item(&self.snapshot.show_label, TrayAction::Show),
                menu_item(&self.snapshot.pairing_label, TrayAction::Pairing),
            ];
            if self.snapshot.sharing {
                items.push(MenuItem::Separator);
                items.push(menu_item(
                    &self.snapshot.stop_label,
                    TrayAction::StopSharing,
                ));
            }
            items.push(MenuItem::Separator);
            items.push(menu_item(&self.snapshot.quit_label, TrayAction::Quit));
            items
        }
    }

    fn menu_item(label: &str, action: TrayAction) -> MenuItem<TrayModel> {
        StandardItem {
            label: label.to_string(),
            activate: Box::new(move |_, _| push_action(action)),
            ..Default::default()
        }
        .into()
    }

    static TRAY: Mutex<Option<Handle<TrayModel>>> = Mutex::new(None);
    static TRAY_ACTIONS: Mutex<VecDeque<TrayAction>> = Mutex::new(VecDeque::new());
    static TRAY_FAILURE: Mutex<Option<(String, Instant)>> = Mutex::new(None);
    static REGISTER_ATEXIT: Once = Once::new();

    fn push_action(action: TrayAction) {
        if let Ok(mut queue) = TRAY_ACTIONS.lock()
            && queue.len() < MAX_QUEUED_ACTIONS
        {
            queue.push_back(action);
        }
    }

    extern "C" fn remove_tray_on_exit() {
        shutdown();
    }

    fn spawn() -> std::result::Result<Handle<TrayModel>, ksni::Error> {
        let handle = TrayModel {
            snapshot: TraySnapshotInput::default(),
        }
        .spawn()?;
        REGISTER_ATEXIT.call_once(|| unsafe {
            libc::atexit(remove_tray_on_exit);
        });
        Ok(handle)
    }

    fn failure_detail() -> String {
        TRAY_FAILURE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
            .map(|(detail, _)| detail.clone())
            .unwrap_or_default()
    }

    pub fn update(snapshot: TraySnapshotInput) -> TrayUpdateOutput {
        let mut slot = TRAY.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if slot.is_none() {
            let on_cooldown = TRAY_FAILURE
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .as_ref()
                .is_some_and(|(_, failed_at)| failed_at.elapsed() < RESPAWN_COOLDOWN);
            if on_cooldown {
                return TrayUpdateOutput {
                    ok: false,
                    detail: failure_detail(),
                };
            }
            match spawn() {
                Ok(handle) => *slot = Some(handle),
                Err(error) => {
                    let detail = error.to_string();
                    eprintln!("leftcar-host-unikit: system tray unavailable: {detail}");
                    *TRAY_FAILURE
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner()) =
                        Some((detail.clone(), Instant::now()));
                    return TrayUpdateOutput { ok: false, detail };
                }
            }
        }
        let Some(handle) = slot.as_ref().filter(|handle| !handle.is_stopped()) else {
            *slot = None;
            return TrayUpdateOutput {
                ok: false,
                detail: "Tray service stopped".to_string(),
            };
        };
        handle.update(|model| model.snapshot = snapshot);
        TrayUpdateOutput {
            ok: true,
            detail: String::new(),
        }
    }

    pub fn take_actions() -> Vec<TrayAction> {
        TRAY_ACTIONS
            .lock()
            .map(|mut queue| queue.drain(..).collect())
            .unwrap_or_default()
    }

    pub fn shutdown() {
        if let Some(handle) = TRAY
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take()
        {
            handle.shutdown().wait();
        }
    }

    pub fn quit() -> ! {
        shutdown();
        crate::hostd::shutdown_managed_hostd();
        std::process::exit(0)
    }

    fn decode_tray_icon() -> Vec<u8> {
        let mut decoder = png::Decoder::new(Cursor::new(TRAY_ICON));
        decoder.set_transformations(png::Transformations::ALPHA);
        let mut reader = decoder
            .read_info()
            .expect("embedded tray icon must be a valid PNG");
        let mut rgba = vec![0u8; reader.output_buffer_size()];
        let info = reader
            .next_frame(&mut rgba)
            .expect("embedded tray icon must decode");
        assert_eq!(
            (info.width as i32, info.height as i32),
            (TRAY_ICON_EDGE, TRAY_ICON_EDGE)
        );
        assert_eq!(info.buffer_size(), rgba.len());
        for pixel in rgba.as_chunks_mut::<4>().0 {
            pixel.rotate_right(1);
        }
        rgba
    }

    fn tray_icon(sharing: bool) -> Icon {
        static IDLE: OnceLock<Vec<u8>> = OnceLock::new();
        let mut data = IDLE.get_or_init(decode_tray_icon).clone();
        if sharing {
            for y in 0..TRAY_ICON_EDGE {
                for x in 0..TRAY_ICON_EDGE {
                    let dx = x - LIVE_DOT_CENTER.0;
                    let dy = y - LIVE_DOT_CENTER.1;
                    let distance = (dx * dx + dy * dy).isqrt();
                    if distance <= LIVE_DOT_RING {
                        let pixel = &mut data[(y * TRAY_ICON_EDGE + x) as usize * 4..][..4];
                        let [red, green, blue] = if distance <= LIVE_DOT_RADIUS {
                            LIVE_RGB
                        } else {
                            [0xFF, 0xFF, 0xFF]
                        };
                        pixel[0] = 0xFF;
                        pixel[1] = red;
                        pixel[2] = green;
                        pixel[3] = blue;
                    }
                }
            }
        }
        Icon {
            width: TRAY_ICON_EDGE,
            height: TRAY_ICON_EDGE,
            data,
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn idle_icon_matches_the_embedded_png_and_sharing_adds_an_opaque_live_dot() {
            let idle = tray_icon(false);
            assert_eq!((idle.width, idle.height), (TRAY_ICON_EDGE, TRAY_ICON_EDGE));
            assert_eq!(idle.data.len(), 64 * 64 * 4);
            let mut decoder = png::Decoder::new(Cursor::new(TRAY_ICON));
            decoder.set_transformations(png::Transformations::ALPHA);
            let mut reader = decoder.read_info().unwrap();
            let mut rgba = vec![0u8; reader.output_buffer_size()];
            reader.next_frame(&mut rgba).unwrap();
            assert_eq!(idle.data[0], rgba[3], "first byte is the alpha channel");
            assert_eq!(
                idle.data[1..4],
                rgba[0..3],
                "remaining bytes stay in RGB order"
            );
            let sharing = tray_icon(true);
            assert_eq!(
                sharing.data[(48 * 64 + 48) * 4..][..4],
                [0xFF, 0x50, 0x55, 0xBE]
            );
            assert_eq!(
                sharing.data[(48 * 64 + 59) * 4..][..4],
                [0xFF, 0xFF, 0xFF, 0xFF]
            );
            let corner = (48 * 64 + 12) * 4;
            assert_eq!(
                sharing.data[corner..corner + 4],
                idle.data[corner..corner + 4],
                "pixels outside the dot stay unchanged"
            );
        }

        #[test]
        fn menu_lists_stop_sharing_only_while_sharing() {
            let labels = |sharing| {
                let model = TrayModel {
                    snapshot: TraySnapshotInput {
                        sharing,
                        show_label: "show".into(),
                        pairing_label: "pairing".into(),
                        stop_label: "stop".into(),
                        quit_label: "quit".into(),
                        ..TraySnapshotInput::default()
                    },
                };
                let menu = model.menu();
                menu.iter()
                    .map(|item| match item {
                        MenuItem::Separator => "-".to_string(),
                        MenuItem::Standard(standard) => standard.label.clone(),
                        _ => "?".to_string(),
                    })
                    .collect::<Vec<_>>()
            };
            let words =
                |list: &[&str]| list.iter().map(|word| word.to_string()).collect::<Vec<_>>();
            assert_eq!(labels(false), words(&["show", "pairing", "-", "quit"]));
            assert_eq!(
                labels(true),
                words(&["show", "pairing", "-", "stop", "-", "quit"])
            );
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod platform {
    use crate::{TrayAction, TraySnapshotInput, TrayUpdateOutput};

    pub fn update(_: TraySnapshotInput) -> TrayUpdateOutput {
        TrayUpdateOutput {
            ok: false,
            detail: "The system tray is only available on Linux".to_string(),
        }
    }

    pub fn take_actions() -> Vec<TrayAction> {
        Vec::new()
    }

    pub fn quit() -> ! {
        crate::hostd::shutdown_managed_hostd();
        std::process::exit(0)
    }
}

pub use platform::{quit, take_actions, update};
