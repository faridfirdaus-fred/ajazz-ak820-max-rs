#[derive(Clone, Copy, Debug)]
pub struct Mode {
    pub id: u8,
    pub name: &'static str,
    pub label: &'static str,
    pub aliases: &'static [&'static str],
    pub note: &'static str,
}

pub const CUSTOM_MODE_ID: u8 = 0x14;

pub const MODES: &[Mode] = &[
    Mode { id: 1, name: "corrugated", label: "Corrugated", aliases: &["wave_text"], note: "" },
    Mode { id: 2, name: "cloud", label: "Cloud", aliases: &[], note: "" },
    Mode { id: 3, name: "serpentine", label: "Serpentine", aliases: &["vortex"], note: "" },
    Mode { id: 4, name: "spectrum", label: "Spectrum", aliases: &["mix_color"], note: "" },
    Mode { id: 5, name: "breath", label: "Breath", aliases: &["breathing"], note: "" },
    Mode { id: 6, name: "normal", label: "Normal (static)", aliases: &["static"], note: "" },
    Mode { id: 7, name: "reaction", label: "Reaction", aliases: &["reactive"], note: "" },
    Mode { id: 8, name: "ripples", label: "Ripples", aliases: &["ripple", "stone"], note: "" },
    Mode { id: 9, name: "traverse", label: "Traverse", aliases: &[], note: "" },
    Mode { id: 10, name: "stars", label: "Stars", aliases: &["starlight"], note: "" },
    Mode { id: 11, name: "flowers", label: "Flowers", aliases: &["firework", "firework_open"], note: "" },
    Mode { id: 12, name: "roll", label: "Roll", aliases: &[], note: "" },
    Mode { id: 13, name: "wave", label: "Wave", aliases: &["wave_bar"], note: "" },
    Mode { id: 14, name: "cartoon", label: "Cartoon", aliases: &[], note: "" },
    Mode { id: 15, name: "rain", label: "Rain", aliases: &[], note: "" },
    Mode { id: 16, name: "scan", label: "Scan", aliases: &[], note: "" },
    Mode { id: 17, name: "surmount", label: "Surmount", aliases: &["zzcc"], note: "" },
    Mode { id: 18, name: "speed", label: "Speed", aliases: &[], note: "" },
    Mode { id: 20, name: "custom", label: "Custom (per-key)", aliases: &[], note: "" },
    Mode { id: 29, name: "audio_wave", label: "Audio wave", aliases: &["audiorecord"], note: "Vendor-listed mode; host audio processing is not implemented here." },
    Mode { id: 30, name: "capture", label: "Capture", aliases: &["capturecolor"], note: "Vendor-listed mode; screen capture processing is not implemented here." },
];

pub fn mode_by_id(id: u8) -> Option<Mode> {
    MODES.iter().copied().find(|m| m.id == id)
}

pub fn resolve_mode(value: &str) -> Result<Mode, String> {
    let key = value.trim().to_ascii_lowercase().replace([' ', '-'], "_");
    if let Some(m) = MODES.iter().find(|m| m.name == key || m.aliases.iter().any(|a| *a == key)) {
        return Ok(*m);
    }
    let id = if let Some(hex) = key.strip_prefix("0x") {
        u8::from_str_radix(hex, 16).ok()
    } else {
        key.parse::<u8>().ok()
    };
    match id.and_then(mode_by_id) {
        Some(m) => Ok(m),
        None => Err(format!("unknown mode {value:?}; choose one of: {}", MODES.iter().map(|m| m.name).collect::<Vec<_>>().join(", "))),
    }
}
