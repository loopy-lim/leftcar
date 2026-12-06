use super::*;
use viewer_desktop::InputEvent;
const CODES: &[(&str, u16)] = &[
    ("KeyA", 29),
    ("KeyB", 30),
    ("KeyC", 31),
    ("KeyD", 32),
    ("KeyE", 33),
    ("KeyF", 34),
    ("KeyG", 35),
    ("KeyH", 36),
    ("KeyI", 37),
    ("KeyJ", 38),
    ("KeyK", 39),
    ("KeyL", 40),
    ("KeyM", 41),
    ("KeyN", 42),
    ("KeyO", 43),
    ("KeyP", 44),
    ("KeyQ", 45),
    ("KeyR", 46),
    ("KeyS", 47),
    ("KeyT", 48),
    ("KeyU", 49),
    ("KeyV", 50),
    ("KeyW", 51),
    ("KeyX", 52),
    ("KeyY", 53),
    ("KeyZ", 54),
    ("Digit0", 7),
    ("Digit1", 8),
    ("Digit2", 9),
    ("Digit3", 10),
    ("Digit4", 11),
    ("Digit5", 12),
    ("Digit6", 13),
    ("Digit7", 14),
    ("Digit8", 15),
    ("Digit9", 16),
    ("F1", 131),
    ("F2", 132),
    ("F3", 133),
    ("F4", 134),
    ("F5", 135),
    ("F6", 136),
    ("F7", 137),
    ("F8", 138),
    ("F9", 139),
    ("F10", 140),
    ("F11", 141),
    ("F12", 142),
    ("F13", 326),
    ("F14", 327),
    ("F15", 328),
    ("F16", 329),
    ("F17", 330),
    ("F18", 331),
    ("F19", 332),
    ("F20", 333),
    ("F21", 334),
    ("F22", 335),
    ("F23", 336),
    ("F24", 337),
    ("ArrowUp", 19),
    ("ArrowDown", 20),
    ("ArrowLeft", 21),
    ("ArrowRight", 22),
    ("Backspace", 67),
    ("Delete", 112),
    ("Insert", 124),
    ("PageUp", 92),
    ("PageDown", 93),
    ("Home", 122),
    ("End", 123),
    ("Tab", 61),
    ("Enter", 66),
    ("Space", 62),
    ("Comma", 55),
    ("Period", 56),
    ("Backquote", 68),
    ("Minus", 69),
    ("Equal", 70),
    ("BracketLeft", 71),
    ("BracketRight", 72),
    ("Backslash", 73),
    ("Semicolon", 74),
    ("Quote", 75),
    ("Slash", 76),
    ("ShiftLeft", 59),
    ("ShiftRight", 60),
    ("AltLeft", 57),
    ("AltRight", 58),
    ("ControlLeft", 113),
    ("ControlRight", 114),
    ("MetaLeft", 117),
    ("MetaRight", 118),
];
#[derive(Deserialize)]
pub struct Key {
    code: String,
    meta: u32,
    down: bool,
    repeat: bool,
}
impl Key {
    fn input(&self) -> Option<InputEvent> {
        let (_, key_code) = CODES.iter().find(|(code, _)| *code == self.code)?;
        Some(InputEvent::Key {
            key_code: *key_code,
            meta_state: self.meta & 0x11003,
            down: self.down,
            repeat: u16::from(self.repeat),
        })
    }
}
#[tauri::command]
pub fn viewer_input(
    window: WebviewWindow,
    keys: Vec<Key>,
    texts: Vec<String>,
    release_all: Option<bool>,
) -> Result<(), String> {
    let s = stream(&window)?;
    if release_all == Some(true) {
        s.capture(false);
        return Ok(());
    }
    for k in keys {
        if k.code == "Escape" {
            s.capture(false);
            return Ok(());
        }
        if let Some(e) = k.input() {
            s.input(e)?;
        }
    }
    for text in texts.into_iter().filter(|t| !t.is_empty()) {
        s.input(InputEvent::Text(text))?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    #[test]
    fn unique_supported_physical_codes() {
        let mut physical = HashSet::new();
        let mut android = HashSet::new();
        for &(k, c) in CODES {
            assert!(
                physical.insert(k) && android.insert(c) && keymap::lookup(c).is_some(),
                "{k}: {c}"
            );
        }
        assert!(!physical.contains("Escape"));
    }
    #[test]
    fn dom_key_accepts_android_modifiers_only() {
        for meta in [1, 2, 0x1000, 0x10000, 0x11003] {
            let k: Key = serde_json::from_value(
                json!({"code":"KeyA","meta":meta|0x80,"down":true,"repeat":false}),
            )
            .unwrap();
            assert!(
                matches!(k.input(),Some(InputEvent::Key{key_code:29,meta_state,down:true,repeat:0}) if meta_state==meta)
            );
        }
    }
}
