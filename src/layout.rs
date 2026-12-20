// Generated from the reverse-engineered vendor layout.
pub const MAP_SIZE: usize = 128;
pub const PANEL_WIDTH: i32 = 673;
pub const PANEL_HEIGHT: i32 = 218;

#[derive(Clone, Copy, Debug)]
pub struct Key {
    pub name: &'static str,
    pub slot: u8,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub display: &'static str,
}

pub const KEYS: &[Key] = &[
    Key { name: "F1", slot: 8, x: 136, y: 17, w: 28, h: 28, display: "F1" },
    Key { name: "F2", slot: 16, x: 165, y: 17, w: 28, h: 28, display: "F2" },
    Key { name: "F3", slot: 24, x: 194, y: 17, w: 28, h: 28, display: "F3" },
    Key { name: "F4", slot: 32, x: 223, y: 17, w: 28, h: 28, display: "F4" },
    Key { name: "F5", slot: 40, x: 259, y: 17, w: 28, h: 28, display: "F5" },
    Key { name: "F6", slot: 48, x: 288, y: 17, w: 28, h: 28, display: "F6" },
    Key { name: "F7", slot: 56, x: 317, y: 17, w: 28, h: 28, display: "F7" },
    Key { name: "F8", slot: 64, x: 346, y: 17, w: 28, h: 28, display: "F8" },
    Key { name: "F9", slot: 72, x: 382, y: 17, w: 28, h: 28, display: "F9" },
    Key { name: "F10", slot: 80, x: 411, y: 17, w: 28, h: 28, display: "F10" },
    Key { name: "F11", slot: 88, x: 440, y: 17, w: 28, h: 28, display: "F11" },
    Key { name: "F12", slot: 96, x: 469, y: 17, w: 27, h: 28, display: "F12" },
    Key { name: "Delete", slot: 114, x: 505, y: 17, w: 28, h: 28, display: "Del" },
    Key { name: "Esc", slot: 0, x: 100, y: 18, w: 27, h: 26, display: "Esc" },
    Key { name: "Grave", slot: 1, x: 100, y: 53, w: 27, h: 27, display: "`" },
    Key { name: "Home", slot: 121, x: 547, y: 53, w: 27, h: 27, display: "Home" },
    Key { name: "1", slot: 9, x: 129, y: 54, w: 27, h: 26, display: "1" },
    Key { name: "2", slot: 17, x: 158, y: 54, w: 27, h: 26, display: "2" },
    Key { name: "3", slot: 25, x: 187, y: 54, w: 27, h: 26, display: "3" },
    Key { name: "4", slot: 33, x: 216, y: 54, w: 27, h: 26, display: "4" },
    Key { name: "5", slot: 41, x: 245, y: 54, w: 27, h: 26, display: "5" },
    Key { name: "6", slot: 49, x: 274, y: 54, w: 27, h: 26, display: "6" },
    Key { name: "7", slot: 57, x: 303, y: 54, w: 27, h: 26, display: "7" },
    Key { name: "8", slot: 65, x: 332, y: 54, w: 27, h: 26, display: "8" },
    Key { name: "9", slot: 73, x: 361, y: 54, w: 26, h: 26, display: "9" },
    Key { name: "0", slot: 81, x: 390, y: 54, w: 26, h: 26, display: "0" },
    Key { name: "Minus", slot: 89, x: 419, y: 54, w: 26, h: 26, display: "-" },
    Key { name: "Equal", slot: 97, x: 448, y: 54, w: 26, h: 26, display: "+" },
    Key { name: "Backspace", slot: 105, x: 476, y: 54, w: 56, h: 26, display: "Backspace" },
    Key { name: "Tab", slot: 2, x: 100, y: 82, w: 42, h: 27, display: "Tab" },
    Key { name: "Q", slot: 10, x: 143, y: 82, w: 27, h: 27, display: "Q" },
    Key { name: "W", slot: 18, x: 172, y: 82, w: 27, h: 27, display: "W" },
    Key { name: "E", slot: 26, x: 201, y: 82, w: 27, h: 27, display: "E" },
    Key { name: "R", slot: 34, x: 230, y: 82, w: 27, h: 27, display: "R" },
    Key { name: "T", slot: 42, x: 259, y: 82, w: 27, h: 27, display: "T" },
    Key { name: "Y", slot: 50, x: 288, y: 82, w: 27, h: 27, display: "Y" },
    Key { name: "U", slot: 58, x: 317, y: 82, w: 27, h: 27, display: "U" },
    Key { name: "I", slot: 66, x: 346, y: 82, w: 27, h: 27, display: "I" },
    Key { name: "O", slot: 74, x: 375, y: 82, w: 27, h: 27, display: "O" },
    Key { name: "P", slot: 82, x: 404, y: 82, w: 27, h: 27, display: "P" },
    Key { name: "LBracket", slot: 90, x: 433, y: 82, w: 27, h: 27, display: "[" },
    Key { name: "RBracket", slot: 98, x: 462, y: 82, w: 27, h: 27, display: "]" },
    Key { name: "Backslash", slot: 106, x: 491, y: 82, w: 41, h: 27, display: "\\" },
    Key { name: "PageUp", slot: 122, x: 547, y: 82, w: 27, h: 27, display: "PgUp" },
    Key { name: "CapsLock", slot: 3, x: 100, y: 111, w: 49, h: 27, display: "Caps" },
    Key { name: "A", slot: 11, x: 150, y: 111, w: 28, h: 27, display: "A" },
    Key { name: "S", slot: 19, x: 179, y: 111, w: 28, h: 27, display: "S" },
    Key { name: "D", slot: 27, x: 208, y: 111, w: 28, h: 27, display: "D" },
    Key { name: "F", slot: 35, x: 237, y: 111, w: 28, h: 27, display: "F" },
    Key { name: "G", slot: 43, x: 266, y: 111, w: 28, h: 27, display: "G" },
    Key { name: "H", slot: 51, x: 295, y: 111, w: 28, h: 27, display: "H" },
    Key { name: "J", slot: 59, x: 324, y: 111, w: 28, h: 27, display: "J" },
    Key { name: "K", slot: 67, x: 353, y: 111, w: 28, h: 27, display: "K" },
    Key { name: "L", slot: 75, x: 382, y: 111, w: 28, h: 27, display: "L" },
    Key { name: "Semicolon", slot: 83, x: 411, y: 111, w: 28, h: 27, display: ";" },
    Key { name: "Quote", slot: 91, x: 440, y: 111, w: 28, h: 27, display: "\\'" },
    Key { name: "Enter", slot: 107, x: 469, y: 111, w: 63, h: 27, display: "Enter" },
    Key { name: "PageDown", slot: 115, x: 547, y: 111, w: 27, h: 27, display: "PgDn" },
    Key { name: "LShift", slot: 4, x: 100, y: 140, w: 63, h: 27, display: "Shift" },
    Key { name: "Z", slot: 20, x: 165, y: 140, w: 27, h: 27, display: "Z" },
    Key { name: "X", slot: 28, x: 194, y: 140, w: 27, h: 27, display: "X" },
    Key { name: "C", slot: 36, x: 223, y: 140, w: 27, h: 27, display: "C" },
    Key { name: "V", slot: 44, x: 252, y: 140, w: 27, h: 27, display: "V" },
    Key { name: "B", slot: 52, x: 281, y: 140, w: 27, h: 27, display: "B" },
    Key { name: "N", slot: 60, x: 310, y: 140, w: 27, h: 27, display: "N" },
    Key { name: "M", slot: 68, x: 339, y: 140, w: 27, h: 27, display: "M" },
    Key { name: "Comma", slot: 76, x: 368, y: 140, w: 27, h: 27, display: "," },
    Key { name: "Period", slot: 84, x: 397, y: 140, w: 27, h: 27, display: "." },
    Key { name: "Slash", slot: 92, x: 426, y: 140, w: 27, h: 27, display: "/" },
    Key { name: "RShift", slot: 108, x: 454, y: 140, w: 49, h: 27, display: "RShift" },
    Key { name: "End", slot: 123, x: 547, y: 140, w: 27, h: 27, display: "End" },
    Key { name: "Up", slot: 116, x: 512, y: 147, w: 26, h: 26, display: "↑" },
    Key { name: "LCtrl", slot: 5, x: 100, y: 170, w: 34, h: 26, display: "Ctrl" },
    Key { name: "LWin", slot: 13, x: 136, y: 170, w: 34, h: 26, display: "Win" },
    Key { name: "LAlt", slot: 21, x: 172, y: 170, w: 35, h: 26, display: "Alt" },
    Key { name: "Space", slot: 45, x: 208, y: 170, w: 179, h: 26, display: "Space" },
    Key { name: "RAlt", slot: 77, x: 389, y: 170, w: 28, h: 26, display: "RAlt" },
    Key { name: "Fn", slot: 85, x: 418, y: 170, w: 28, h: 26, display: "Fn" },
    Key { name: "RCtrl", slot: 93, x: 447, y: 170, w: 28, h: 26, display: "RCtrl" },
    Key { name: "Left", slot: 109, x: 483, y: 176, w: 26, h: 26, display: "←" },
    Key { name: "Down", slot: 117, x: 512, y: 176, w: 26, h: 26, display: "↓" },
    Key { name: "Right", slot: 125, x: 541, y: 176, w: 26, h: 26, display: "→" },
];

pub fn key_by_name(name: &str) -> Option<&'static Key> {
    let lower = name.trim().to_ascii_lowercase();
    KEYS.iter().find(|k| k.name.to_ascii_lowercase() == lower || k.display.to_ascii_lowercase() == lower)
}

pub fn key_by_slot(slot: u8) -> Option<&'static Key> {
    KEYS.iter().find(|k| k.slot == slot)
}

pub fn slot_of(name: &str) -> Result<u8, String> {
    if let Some(k) = key_by_name(name) {
        return Ok(k.slot);
    }
    let trimmed = name.trim();
    let parsed = if let Some(hex) = trimmed.strip_prefix("0x").or_else(|| trimmed.strip_prefix("0X")) {
        u8::from_str_radix(hex, 16).ok()
    } else {
        trimmed.parse::<u8>().ok()
    };
    match parsed {
        Some(slot) if (slot as usize) < MAP_SIZE => Ok(slot),
        _ => Err(format!("unknown key {name:?}")),
    }
}

pub const COLOR_NAMES: &[(&str, &str)] = &[
    ("red", "ff0000"), ("green", "00ff00"), ("blue", "0000ff"), ("white", "ffffff"),
    ("black", "000000"), ("off", "000000"), ("yellow", "ffff00"), ("cyan", "00ffff"),
    ("magenta", "ff00ff"), ("orange", "ff6000"), ("purple", "8000ff"), ("pink", "ff3080"),
];

pub fn parse_color(value: &str) -> Result<[u8; 3], String> {
    let raw = value.trim();
    let lowered = raw.to_ascii_lowercase();
    let mapped = COLOR_NAMES.iter().find(|(n, _)| *n == lowered).map(|(_, h)| *h).unwrap_or(raw);
    let text = mapped.strip_prefix('#').unwrap_or(mapped);
    if text.len() != 6 || !text.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("bad colour {value:?}; expected RRGGBB"));
    }
    Ok([
        u8::from_str_radix(&text[0..2], 16).unwrap(),
        u8::from_str_radix(&text[2..4], 16).unwrap(),
        u8::from_str_radix(&text[4..6], 16).unwrap(),
    ])
}

pub fn color_hex(rgb: [u8; 3]) -> String {
    format!("{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2])
}

pub fn frame_from(updates: &[(u8, [u8; 3])], default: [u8; 3]) -> Vec<u8> {
    let mut buf = Vec::with_capacity(MAP_SIZE * 3);
    for _ in 0..MAP_SIZE { buf.extend_from_slice(&default); }
    for (slot, rgb) in updates {
        let off = (*slot as usize) * 3;
        buf[off..off + 3].copy_from_slice(rgb);
    }
    buf
}
