//! 단일화 이전의 두 하드코딩 표를 그대로 옮겨 와 전 코드 대역(0..=65535)에서
//! 새 표와 대조한다 — 여기서 통과하면 단일화가 매핑 하나도 바꾸지 않았다는 뜻.
//! 생성된 Swift 파일이 단일 소스와 일치하는지 golden 검사도 함께 한다.

use keymap::KeyMapping;

fn standard_keyboard_additions(code: u16) -> (Option<u16>, Option<u16>, Option<u16>) {
    match code {
        24 => (Some(72), Some(0xaf), Some(115)),
        25 => (Some(73), Some(0xae), Some(114)),
        82 => (None, Some(0x5d), Some(127)),
        85 => (None, Some(0xb3), Some(164)),
        86 => (None, Some(0xb2), Some(166)),
        87 => (None, Some(0xb0), Some(163)),
        88 => (None, Some(0xb1), Some(165)),
        116 => (None, Some(0x91), Some(70)),
        120 => (None, Some(0x2c), Some(99)),
        121 => (None, Some(0x13), Some(119)),
        164 => (Some(74), Some(0xad), Some(113)),
        326..=337 => {
            let i = code - 326;
            let mac = [105, 107, 113, 106, 64, 79, 80, 90]
                .get(i as usize)
                .copied();
            (mac, Some(0x7c + i), Some(183 + i))
        }
        _ => (None, None, None),
    }
}

// ---- 옛 macOS 표(native/macos-capture-shim CaptureSession+Input.swift) ----

fn old_mac(android: u16) -> Option<u16> {
    let letters: [u16; 26] = [
        0, 11, 8, 2, 14, 3, 5, 4, 34, 38, 40, 37, 46, 45, 31, 35, 12, 15, 1, 17, 32, 9, 13, 7, 16,
        6,
    ];
    if (29..=54).contains(&android) {
        return Some(letters[(android - 29) as usize]);
    }
    let digits: [u16; 10] = [29, 18, 19, 20, 21, 23, 22, 26, 28, 25];
    if (7..=16).contains(&android) {
        return Some(digits[(android - 7) as usize]);
    }
    let keypad: [u16; 10] = [82, 83, 84, 85, 86, 87, 88, 89, 91, 92];
    if (144..=153).contains(&android) {
        return Some(keypad[(android - 144) as usize]);
    }
    let function_keys: [u16; 12] = [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111];
    if (131..=142).contains(&android) {
        return Some(function_keys[(android - 131) as usize]);
    }
    let upper_function_keys: [u16; 8] = [105, 107, 113, 106, 64, 79, 80, 90];
    if android == 184 {
        // 2026-09-21 의도적 변경(원 표는 107): F14 신호 키는 macOS 밝기 낮춤
        // 단축키(kVK_F14=107)와 충돌해 소비 실패 시 화면이 어두워진다 —
        // 시스템 바인딩이 없는 kVK_F18(79)로 배달한다.
        return Some(79);
    }
    if (183..=190).contains(&android) {
        return Some(upper_function_keys[(android - 183) as usize]);
    }
    match android {
        19 => Some(126),
        20 => Some(125),
        21 => Some(123),
        22 => Some(124),
        23 => Some(36),
        55 => Some(43),
        56 => Some(47),
        57 => Some(58),
        58 => Some(61),
        59 => Some(56),
        60 => Some(60),
        61 => Some(48),
        62 => Some(49),
        66 => Some(36),
        67 => Some(51),
        68 => Some(50),
        69 => Some(27),
        70 => Some(24),
        71 => Some(33),
        72 => Some(30),
        73 => Some(42),
        74 => Some(41),
        75 => Some(39),
        76 => Some(44),
        92 => Some(116),
        93 => Some(121),
        111 => Some(53),
        112 => Some(117),
        113 => Some(59),
        114 => Some(62),
        115 => Some(57),
        117 => Some(55),
        118 => Some(54),
        122 => Some(115),
        123 => Some(119),
        124 => Some(114),
        143 => Some(71),
        154 => Some(75),
        155 => Some(67),
        156 => Some(78),
        157 => Some(69),
        158 => Some(65),
        159 => Some(95),
        160 => Some(76),
        161 => Some(81),
        _ => None,
    }
}

// ---- 옛 Windows 표(apps/host-desktop windows_backend/input.rs) ----

fn old_windows(android: u16) -> Option<u16> {
    if (29..=54).contains(&android) {
        return Some(0x41 + (android - 29)); // VK_A..
    }
    if (7..=16).contains(&android) {
        return Some(0x30 + (android - 7)); // VK_0..
    }
    if (131..=142).contains(&android) {
        return Some(0x70 + (android - 131)); // VK_F1..
    }
    if (144..=153).contains(&android) {
        return Some(0x60 + (android - 144)); // VK_NUMPAD0..
    }
    if (183..=190).contains(&android) {
        return Some(0x7C + (android - 183)); // VK_F13..
    }
    match android {
        19 => Some(0x26),
        20 => Some(0x28),
        21 => Some(0x25),
        22 => Some(0x27),
        23 => Some(0x0D),
        55 => Some(0xBC),
        56 => Some(0xBE),
        57 => Some(0x12),
        58 => Some(0xA5),
        59 => Some(0xA0),
        60 => Some(0xA1),
        61 => Some(0x09),
        62 => Some(0x20),
        66 => Some(0x0D),
        67 => Some(0x08),
        68 => Some(0xC0),
        69 => Some(0xBD),
        70 => Some(0xBB),
        71 => Some(0xDB),
        72 => Some(0xDD),
        73 => Some(0xDC),
        74 => Some(0xBA),
        75 => Some(0xDE),
        76 => Some(0xBF),
        92 => Some(0x21),
        93 => Some(0x22),
        111 => Some(0x1B),
        112 => Some(0x2E),
        113 => Some(0xA2),
        114 => Some(0xA3),
        115 => Some(0x14),
        117 => Some(0x5B),
        118 => Some(0x5C),
        122 => Some(0x24),
        123 => Some(0x23),
        124 => Some(0x2D),
        143 => Some(0x90),
        154 => Some(0x6F),
        155 => Some(0x6A),
        156 => Some(0x6D),
        157 => Some(0x6B),
        158 => Some(0x6E),
        159 => Some(0xBC),
        160 => Some(0x0D),
        161 => Some(0xBB),
        _ => None,
    }
}

#[test]
fn mac_table_matches_previous_hardcoded_table() {
    for code in 0..=u16::MAX {
        assert_eq!(
            keymap::mac(code),
            old_mac(code).or_else(|| standard_keyboard_additions(code).0),
            "android keycode {code} mac mapping drifted"
        );
    }
}

#[test]
fn windows_table_matches_previous_hardcoded_table() {
    for code in 0..=u16::MAX {
        assert_eq!(
            keymap::windows(code),
            old_windows(code).or_else(|| standard_keyboard_additions(code).1),
            "android keycode {code} windows mapping drifted"
        );
    }
}

// ---- 새 Linux evdev 표(input-event-codes.h 기준, 첫 도입값을 고정한다) ----

fn first_linux(android: u16) -> Option<u16> {
    let letters: [u16; 26] = [
        30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, 50, 49, 24, 25, 16, 19, 31, 20, 22, 47, 17,
        45, 21, 44,
    ];
    if (29..=54).contains(&android) {
        return Some(letters[(android - 29) as usize]);
    }
    let digits: [u16; 10] = [11, 2, 3, 4, 5, 6, 7, 8, 9, 10];
    if (7..=16).contains(&android) {
        return Some(digits[(android - 7) as usize]); // KEY_0, KEY_1..KEY_9
    }
    let function_keys: [u16; 12] = [59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 87, 88];
    if (131..=142).contains(&android) {
        return Some(function_keys[(android - 131) as usize]);
    }
    let keypad: [u16; 10] = [82, 79, 80, 81, 75, 76, 77, 71, 72, 73];
    if (144..=153).contains(&android) {
        return Some(keypad[(android - 144) as usize]);
    }
    if (183..=190).contains(&android) {
        return Some(183 + (android - 183)); // KEY_F13..KEY_F20
    }
    match android {
        19 => Some(103),
        20 => Some(108),
        21 => Some(105),
        22 => Some(106),
        23 | 66 => Some(28),
        55 => Some(51),
        56 => Some(52),
        57 => Some(56),
        58 => Some(100),
        59 => Some(42),
        60 => Some(54),
        61 => Some(15),
        62 => Some(57),
        67 => Some(14),
        68 => Some(41),
        69 => Some(12),
        70 => Some(13),
        71 => Some(26),
        72 => Some(27),
        73 => Some(43),
        74 => Some(39),
        75 => Some(40),
        76 => Some(53),
        92 => Some(104),
        93 => Some(109),
        111 => Some(1),
        112 => Some(111),
        113 => Some(29),
        114 => Some(97),
        115 => Some(58),
        117 => Some(125),
        118 => Some(126),
        122 => Some(102),
        123 => Some(107),
        124 => Some(110),
        143 => Some(69),
        154 => Some(98),
        155 => Some(55),
        156 => Some(74),
        157 => Some(78),
        158 => Some(83),
        159 => Some(121),
        160 => Some(96),
        161 => Some(117),
        _ => None,
    }
}

#[test]
fn linux_table_matches_first_commit() {
    for code in 0..=u16::MAX {
        assert_eq!(
            keymap::linux(code),
            first_linux(code).or_else(|| standard_keyboard_additions(code).2),
            "android keycode {code} linux mapping drifted"
        );
    }
}

#[test]
fn linux_digits_map_zero_to_key_0_and_one_to_nine_to_key_1_through_key_9() {
    assert_eq!(keymap::linux(7), Some(11));
    for d in 0u16..9 {
        assert_eq!(keymap::linux(8 + d), Some(2 + d));
    }
}

#[test]
fn lookup_never_returns_all_none() {
    for code in 0..=u16::MAX {
        if let Some(KeyMapping {
            mac,
            windows,
            linux,
        }) = keymap::lookup(code)
        {
            assert!(
                mac.is_some() || windows.is_some() || linux.is_some(),
                "code {code} maps nothing"
            );
        }
    }
}

// ---- 생성 Swift 파일 golden 검사 ----

const COMMITTED_SWIFT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../native/macos-capture-shim/Sources/Transport/AndroidKeyMap.swift"
));

#[test]
fn generated_swift_file_matches_single_source() {
    let rendered = keymap::render_swift();
    assert_eq!(
        rendered,
        COMMITTED_SWIFT,
        "AndroidKeyMap.swift가 crates/keymap과 어긋난다 — `cargo run -p keymap --bin gen-swift`으로 재생성"
    );
}
