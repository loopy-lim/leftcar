use crate::{engine_bridge::InputEvent as Remote, video::normalized};
use egui::{Event, ImeEvent, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2, RawInput};
const KEYCODES: &[(Key, u16)] = &{
    use Key::*;
    [
        (A, 29),
        (B, 30),
        (C, 31),
        (D, 32),
        (E, 33),
        (F, 34),
        (G, 35),
        (H, 36),
        (I, 37),
        (J, 38),
        (K, 39),
        (L, 40),
        (M, 41),
        (N, 42),
        (O, 43),
        (P, 44),
        (Q, 45),
        (R, 46),
        (S, 47),
        (T, 48),
        (U, 49),
        (V, 50),
        (W, 51),
        (X, 52),
        (Y, 53),
        (Z, 54),
        (Num0, 7),
        (Num1, 8),
        (Num2, 9),
        (Num3, 10),
        (Num4, 11),
        (Num5, 12),
        (Num6, 13),
        (Num7, 14),
        (Num8, 15),
        (Num9, 16),
        (F1, 131),
        (F2, 132),
        (F3, 133),
        (F4, 134),
        (F5, 135),
        (F6, 136),
        (F7, 137),
        (F8, 138),
        (F9, 139),
        (F10, 140),
        (F11, 141),
        (F12, 142),
        (F13, 326),
        (F14, 327),
        (F15, 328),
        (F16, 329),
        (F17, 330),
        (F18, 331),
        (F19, 332),
        (F20, 333),
        (F21, 334),
        (F22, 335),
        (F23, 336),
        (F24, 337),
        (ArrowUp, 19),
        (ArrowDown, 20),
        (ArrowLeft, 21),
        (ArrowRight, 22),
        (Backspace, 67),
        (Delete, 112),
        (Insert, 124),
        (PageUp, 92),
        (PageDown, 93),
        (Home, 122),
        (End, 123),
        (Tab, 61),
        (Enter, 66),
        (Space, 62),
        (Comma, 55),
        (Period, 56),
        (Backtick, 68),
        (Minus, 69),
        (Equals, 70),
        (OpenBracket, 71),
        (CloseBracket, 72),
        (Backslash, 73),
        (Semicolon, 74),
        (Quote, 75),
        (Slash, 76),
    ]
};
const MODIFIERS: [(u32, u16); 4] = [(1, 59), (2, 57), (0x1000, 113), (0x10000, 117)];
fn meta(m: Modifiers) -> u32 {
    u32::from(m.shift)
        | u32::from(m.alt) << 1
        | u32::from(m.ctrl) << 12
        | u32::from(m.mac_cmd) << 16
}
fn button_mask(b: PointerButton) -> u8 {
    match b {
        PointerButton::Primary => 1,
        PointerButton::Secondary => 2,
        PointerButton::Middle => 4,
        PointerButton::Extra1 => 8,
        PointerButton::Extra2 => 16,
    }
}
#[derive(Default)]
pub struct Capture {
    pub keyboard: bool,
    buttons: u32,
    modifiers: u32,
    held: std::collections::BTreeMap<u16, u16>,
    ime: bool,
    pointer: Option<Pos2>,
}
impl Capture {
    pub fn release(&mut self, send: &mut impl FnMut(Remote)) {
        send(Remote::ReleaseAll);
        *self = Self::default()
    }
    fn sync(&mut self, bits: u32, send: &mut impl FnMut(Remote)) {
        for (mask, code) in MODIFIERS {
            if (bits ^ self.modifiers) & mask != 0 {
                send(Remote::Key {
                    key_code: code,
                    meta_state: bits,
                    down: bits & mask != 0,
                    repeat: 0,
                })
            }
        }
        self.modifiers = bits;
    }
    pub fn route(
        &mut self,
        input: &mut RawInput,
        picture: impl Into<crate::video::PictureArea>,
        mut send: impl FnMut(Remote),
    ) {
        let picture = picture.into();
        let r = picture.frame;
        let hit = picture.visible;
        if !input.focused {
            if self.keyboard
                || self.buttons != 0
                || input.events.contains(&Event::WindowFocused(false))
            {
                self.release(&mut send)
            }
            return;
        }
        input.events.retain(|e| {
            match e {
                Event::Key { key: Key::F11, .. } => return true,
                Event::WindowFocused(false) => {
                    self.release(&mut send);
                    return true;
                }
                Event::PointerGone => {
                    self.pointer = None;
                    return true;
                }
                Event::PointerMoved(p) => {
                    self.pointer = Some(*p);
                    if hit.contains(*p) || self.buttons != 0 {
                        let (x, y) = normalized(*p, r);
                        send(Remote::PointerMove {
                            x,
                            y,
                            buttons: self.buttons,
                        })
                    }
                    return true;
                }
                Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    ..
                } => {
                    self.pointer = Some(*pos);
                    let b = button_mask(*button);
                    if hit.contains(*pos) || (!pressed && self.buttons & u32::from(b) != 0) {
                        let (x, y) = normalized(*pos, r);
                        if *pressed {
                            self.buttons |= u32::from(b);
                            self.keyboard = true
                        } else {
                            self.buttons &= !u32::from(b)
                        }
                        send(Remote::PointerButton {
                            x,
                            y,
                            button: b,
                            down: *pressed,
                        });
                        return false;
                    }
                    if *pressed && self.keyboard {
                        self.release(&mut send)
                    }
                    return true;
                }
                Event::MouseWheel { unit, delta, .. }
                    if self.pointer.is_some_and(|p| hit.contains(p)) =>
                {
                    let milli_lines = match unit {
                        MouseWheelUnit::Line => 1000.,
                        MouseWheelUnit::Point => 1000. / 40.,
                        MouseWheelUnit::Page => 1000. * r.height() / 40.,
                    };
                    send(Remote::Scroll {
                        h: (delta.x * milli_lines).round() as i32,
                        v: (delta.y * milli_lines).round() as i32,
                    });
                    return false;
                }
                _ if !self.keyboard => return true,
                Event::Key {
                    key: Key::Escape,
                    pressed: true,
                    ..
                } => self.release(&mut send),
                Event::Ime(ImeEvent::Commit(t)) => {
                    self.ime = false;
                    if !t.is_empty() {
                        send(Remote::Text(t.clone()))
                    }
                }
                Event::Ime(ImeEvent::Preedit(t)) => self.ime = !t.is_empty(),
                Event::Ime(ImeEvent::Disabled) => self.ime = false,
                Event::Ime(ImeEvent::Enabled) | Event::Text(_) => {}
                Event::Key {
                    key,
                    physical_key,
                    pressed,
                    repeat,
                    modifiers,
                } => {
                    if !self.ime || !pressed {
                        let lookup = |k| KEYCODES.iter().find(|(v, _)| *v == k);
                        if let Some((_, code)) =
                            physical_key.and_then(lookup).or_else(|| lookup(*key))
                        {
                            let count = if *pressed {
                                *self
                                    .held
                                    .entry(*code)
                                    .and_modify(|n| *n = n.saturating_add(1))
                                    .or_insert(u16::from(*repeat))
                            } else if self.held.remove(code).is_some() {
                                0
                            } else {
                                return false;
                            };
                            self.sync(meta(*modifiers), &mut send);
                            send(Remote::Key {
                                key_code: *code,
                                meta_state: meta(*modifiers),
                                down: *pressed,
                                repeat: count,
                            })
                        }
                    }
                }
                Event::Paste(_) | Event::Copy | Event::Cut => {
                    let shortcut_meta = if input.modifiers.mac_cmd {
                        0x10000
                    } else {
                        0x1000
                    };
                    self.sync(meta(input.modifiers) | shortcut_meta, &mut send);
                    let code = match e {
                        Event::Copy => 31,
                        Event::Cut => 52,
                        _ => 50,
                    };
                    for down in [true, false] {
                        send(Remote::Key {
                            key_code: code,
                            meta_state: self.modifiers,
                            down,
                            repeat: 0,
                        })
                    }
                }
                _ => return true,
            };
            false
        });
        if self.keyboard {
            self.sync(meta(input.modifiers), &mut send)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use egui::Rect;
    use std::collections::HashSet;
    #[test]
    fn defined_unique_host_keycodes() {
        let mut keys = HashSet::new();
        let mut codes = HashSet::new();
        for &(k, c) in KEYCODES {
            assert!(keys.insert(k));
            assert!(codes.insert(c));
            assert!(keymap::lookup(c).is_some(), "{k:?} {c}")
        }
        for (_, c) in MODIFIERS {
            assert!(codes.insert(c));
            assert!(keymap::lookup(c).is_some())
        }
        assert_eq!(
            KEYCODES
                .iter()
                .filter(|(k, _)| (Key::A..=Key::Z).contains(k))
                .count(),
            26
        );
    }
    fn key(k: Key, physical: Key) -> Event {
        Event::Key {
            key: k,
            physical_key: Some(physical),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }
    }
    #[test]
    fn physical_typing_and_ime_commit_do_not_duplicate_text() {
        let mut c = Capture {
            keyboard: true,
            ..Default::default()
        };
        let mut input = RawInput {
            events: vec![
                key(Key::Q, Key::A),
                Event::Text("q".into()),
                Event::Ime(ImeEvent::Preedit("ㅎ".into())),
                key(Key::G, Key::G),
                Event::Ime(ImeEvent::Commit("한".into())),
                Event::Text("한".into()),
            ],
            ..Default::default()
        };
        let mut sent = vec![];
        c.route(&mut input, Rect::EVERYTHING, |e| sent.push(e));
        assert!(
            matches!(sent.as_slice(), [Remote::Key { key_code: 29, .. }, Remote::Text(t)] if t=="한")
        );
        assert!(input.events.is_empty());
    }
    #[test]
    fn remote_paste_sends_shortcut_not_local_clipboard() {
        let mut c = Capture {
            keyboard: true,
            ..Default::default()
        };
        let mut input = RawInput {
            events: vec![Event::Paste("local only".into())],
            ..Default::default()
        };
        let mut sent = vec![];
        c.route(&mut input, Rect::EVERYTHING, |e| sent.push(e));
        assert!(sent.iter().all(|e| !matches!(e, Remote::Text(_))));
        assert!(sent.iter().any(|e| matches!(
            e,
            Remote::Key {
                key_code: 50,
                down: true,
                meta_state: 0x1000,
                ..
            }
        )));
    }
    #[test]
    fn escape_unlocks_toolbar_and_focus_loss_releases_remote_keys() {
        let mut c = Capture {
            keyboard: true,
            ..Default::default()
        };
        let mut input = RawInput {
            events: vec![key(Key::Escape, Key::Escape), key(Key::Tab, Key::Tab)],
            ..Default::default()
        };
        let mut sent = vec![];
        c.route(&mut input, Rect::EVERYTHING, |e| sent.push(e));
        assert!(!c.keyboard);
        assert_eq!(input.events.len(), 1);
        input.focused = false;
        input.events = vec![Event::WindowFocused(false)];
        c.route(&mut input, Rect::EVERYTHING, |e| sent.push(e));
        assert!(matches!(
            sent.as_slice(),
            [Remote::ReleaseAll, Remote::ReleaseAll]
        ));
    }
    #[test]
    fn clipped_native_frame_never_captures_toolbar_and_f11_stays_local() {
        let r = crate::video::PictureArea {
            frame: Rect::from_min_max(egui::pos2(-100., -100.), egui::pos2(1100., 900.)),
            visible: Rect::from_min_max(egui::pos2(0., 30.), egui::pos2(480., 320.)),
        };
        let mut c = Capture {
            keyboard: true,
            ..Default::default()
        };
        let events = vec![
            key(Key::F11, Key::F11),
            Event::PointerMoved(egui::pos2(20., 12.)),
        ];
        let mut raw = RawInput {
            events: events.clone(),
            ..Default::default()
        };
        let mut sent = vec![];
        c.route(&mut raw, r, |e| sent.push(e));
        assert!(sent.is_empty());
        assert_eq!(raw.events, events);
    }
    #[test]
    fn android_meta_bits() {
        assert_eq!(meta(Modifiers::SHIFT), 1);
        assert_eq!(meta(Modifiers::ALT), 2);
        assert_eq!(meta(Modifiers::CTRL), 0x1000);
        assert_eq!(meta(Modifiers::MAC_CMD), 0x10000);
        assert_eq!(meta(Modifiers::COMMAND), 0)
    }
}
