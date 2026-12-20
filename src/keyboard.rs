//! High-level EVision V2 (AJAZZ AK820) keyboard API.

use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::layout::{parse_color, KEYS, MAP_SIZE};
use crate::modes::{mode_by_id, resolve_mode, CUSTOM_MODE_ID};
use crate::protocol::*;

pub const CONFIG_LEN: usize = 0x1D;
pub const O_PROFILE: usize = 0;
pub const O_MODE: usize = 1;
pub const O_BRIGHTNESS: usize = 2;
pub const O_SPEED: usize = 3;
pub const O_DIRECTION: usize = 4;
pub const O_RANDOM: usize = 5;
pub const O_RGB: usize = 6;
pub const O_VARIANT: usize = 18;
pub const O_CUSTOM_GROUP: usize = 25;

pub const MAX_BRIGHTNESS: i64 = 4;
pub const MAX_SPEED: i64 = 4;
pub const MAX_VARIANT: i64 = 3;
pub const COLORSETS: usize = CUSTOM_AREAS;
pub const BACKUP_FORMAT: &str = "ajazz-ak820-backup";
pub const BACKUP_VERSION: i64 = 1;

#[derive(Default, Clone, Debug)]
pub struct EffectFields {
    pub mode: Option<String>,
    pub brightness: Option<i64>,
    pub speed: Option<i64>,
    pub color: Option<String>,
    pub direction: Option<i64>,
    pub random: Option<bool>,
    pub variant: Option<i64>,
    pub custom_group: Option<i64>,
}

impl EffectFields {
    pub fn is_empty(&self) -> bool {
        self.mode.is_none()
            && self.brightness.is_none()
            && self.speed.is_none()
            && self.color.is_none()
            && self.direction.is_none()
            && self.random.is_none()
            && self.variant.is_none()
            && self.custom_group.is_none()
    }
}

pub fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn unhex(text: &str) -> Result<Vec<u8>, String> {
    if text.len() % 2 != 0 || !text.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("invalid hex string".into());
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).map_err(|e| e.to_string()))
        .collect()
}

fn as_int(value: i64, name: &str, lo: i64, hi: i64) -> Result<i64, String> {
    if !(lo..=hi).contains(&value) {
        return Err(format!("{name} must be {lo}..{hi}, got {value}"));
    }
    Ok(value)
}

fn check_group(colorset: usize) -> Result<usize, String> {
    if colorset >= COLORSETS {
        Err(format!("colorset must be 0..{}", COLORSETS - 1))
    } else {
        Ok(colorset)
    }
}

pub fn decode_config(cfg: &[u8]) -> Value {
    if cfg.len() < 9 {
        return json!({"error": "config block too short"});
    }
    let mode_id = cfg[O_MODE];
    let (mode, label) = match mode_by_id(mode_id) {
        Some(m) => (m.name.to_string(), m.label.to_string()),
        None => (format!("unknown_{mode_id:02x}"), "Unknown".to_string()),
    };
    json!({
        "profile": cfg[O_PROFILE],
        "mode_id": mode_id,
        "mode": mode,
        "mode_label": label,
        "brightness": cfg[O_BRIGHTNESS],
        "speed": cfg[O_SPEED],
        "direction": cfg[O_DIRECTION],
        "random": cfg[O_RANDOM] != 0,
        "color": hex(&cfg[O_RGB..O_RGB + 3]),
        "variant": cfg.get(O_VARIANT).copied(),
        "custom_group": cfg.get(O_CUSTOM_GROUP).copied().unwrap_or(0),
    })
}

pub fn frame_to_colors(frame: &[u8]) -> Result<Vec<(String, String)>, String> {
    if frame.len() != CUSTOM_AREA_SIZE {
        return Err(format!("frame must be {CUSTOM_AREA_SIZE} bytes"));
    }
    Ok(KEYS
        .iter()
        .map(|k| {
            let off = k.slot as usize * 3;
            (k.name.to_string(), hex(&frame[off..off + 3]))
        })
        .collect())
}

pub fn apply_fields(cfg: &mut [u8], f: &EffectFields) -> Result<(), String> {
    if cfg.len() < CONFIG_LEN {
        return Err(format!("config block must be at least {CONFIG_LEN} bytes"));
    }
    let new_mode = match &f.mode {
        Some(m) => Some(resolve_mode(m)?.id),
        None => None,
    };
    let new_brightness = f.brightness.map(|v| as_int(v, "brightness", 0, MAX_BRIGHTNESS)).transpose()?;
    let new_speed = f.speed.map(|v| as_int(v, "speed", 0, MAX_SPEED)).transpose()?;
    let new_direction = f.direction.map(|v| as_int(v, "direction", 0, 255)).transpose()?;
    let new_random = f.random.map(|v| if v { 1u8 } else { 0u8 });
    let new_rgb = f.color.as_deref().map(parse_color).transpose()?;
    let new_variant = f.variant.map(|v| as_int(v, "variant", 0, MAX_VARIANT)).transpose()?;
    let new_group = f.custom_group.map(|v| check_group(v as usize)).transpose()?;

    cfg[O_PROFILE] = 0;
    if let Some(v) = new_mode { cfg[O_MODE] = v; }
    if let Some(v) = new_brightness { cfg[O_BRIGHTNESS] = v as u8; }
    if let Some(v) = new_speed { cfg[O_SPEED] = v as u8; }
    if let Some(v) = new_direction { cfg[O_DIRECTION] = v as u8; }
    if let Some(v) = new_random { cfg[O_RANDOM] = v; }
    if let Some(v) = new_rgb { cfg[O_RGB..O_RGB + 3].copy_from_slice(&v); }
    if let Some(v) = new_variant { cfg[O_VARIANT] = v as u8; }
    if let Some(v) = new_group { cfg[O_CUSTOM_GROUP] = v as u8; }
    Ok(())
}

pub fn parse_assignments(pairs: &[String]) -> Result<Vec<(u8, [u8; 3])>, String> {
    let mut out = Vec::new();
    for pair in pairs {
        let Some((name, color)) = pair.split_once('=') else {
            return Err(format!("expected KEY=RRGGBB, got {pair:?}"));
        };
        let name = name.trim();
        if name.is_empty() {
            return Err(format!("missing key name in {pair:?}"));
        }
        let slot = crate::layout::slot_of(name)?;
        out.push((slot, parse_color(color.trim())?));
    }
    Ok(out)
}

pub struct Keyboard {
    session: Arc<Mutex<Session>>,
    label: String,
    path: String,
}

impl Keyboard {
    pub fn new(session: Session, label: String, path: String) -> Self {
        Self { session: Arc::new(Mutex::new(session)), label, path }
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    fn ensure_writable(&self) -> Result<(), String> {
        let s = self.session.lock().map_err(|_| "session lock poisoned")?;
        if !s.allow_writes {
            return Err("keyboard was opened read-only".into());
        }
        Ok(())
    }

    pub fn capabilities(&self) -> Result<Vec<u8>, String> {
        self.session.lock().map_err(|_| "session lock poisoned")?.read_block(CMD_READ_CAPS, CAPS_SIZE, 0)
    }

    pub fn read_config(&self, length: usize, offset: usize) -> Result<Vec<u8>, String> {
        self.session.lock().map_err(|_| "session lock poisoned")?.read_block(CMD_READ_CONFIG, length, offset)
    }

    pub fn read_keymap(&self) -> Result<Vec<u8>, String> {
        self.session.lock().map_err(|_| "session lock poisoned")?.read_block(CMD_READ_KEYMAP, KEYMAP_SIZE, 0)
    }

    pub fn read_custom(&self, colorset: usize) -> Result<Vec<u8>, String> {
        let group = check_group(colorset)?;
        self.session.lock().map_err(|_| "session lock poisoned")?.read_block(
            CMD_READ_CUSTOM,
            CUSTOM_AREA_SIZE,
            CUSTOM_AREA_STRIDE * group,
        )
    }

    pub fn read_led_table(&self) -> Result<Vec<u8>, String> {
        self.session.lock().map_err(|_| "session lock poisoned")?.read_block(CMD_READ_LED_TABLE, LED_TABLE_SIZE, 0)
    }

    pub fn info(&self) -> Result<Value, String> {
        let caps = self.capabilities()?;
        let cfg = self.read_config(CONFIG_LEN, 0)?;
        let mut out = json!({
            "device": self.label,
            "caps_hex": hex(&caps),
            "caps_map_size_byte": caps.get(5).copied(),
            "map_size": MAP_SIZE,
            "config_hex": hex(&cfg),
        });
        let decoded = decode_config(&cfg);
        if let (Some(dst), Some(src)) = (out.as_object_mut(), decoded.as_object()) {
            for (k, v) in src {
                dst.insert(k.clone(), v.clone());
            }
        }
        Ok(out)
    }

    pub fn get_custom(&self, colorset: usize) -> Result<Vec<(String, String)>, String> {
        frame_to_colors(&self.read_custom(colorset)?)
    }

    pub fn keymap_info(&self) -> Result<Value, String> {
        let raw = self.read_keymap()?;
        let mut keys = serde_json::Map::new();
        for k in KEYS {
            let off = k.slot as usize * 3;
            keys.insert(k.name.to_string(), Value::String(hex(&raw[off..off + 3])));
        }
        Ok(json!({"raw_hex": hex(&raw), "keys": keys}))
    }

    fn commit(&self, cfg: &[u8], frame: Option<&[u8]>, mirror_group: usize) -> Result<(), String> {
        self.ensure_writable()?;
        if cfg.len() != CONFIG_LEN {
            return Err(format!("config block must be exactly {CONFIG_LEN} bytes"));
        }
        if let Some(f) = frame {
            if f.len() != CUSTOM_AREA_SIZE {
                return Err(format!("custom frame must be {CUSTOM_AREA_SIZE} bytes"));
            }
        }
        let mirror_group = check_group(mirror_group)?;
        {
            let mut s = self.session.lock().map_err(|_| "session lock poisoned")?;
            s.query(CMD_BEGIN, 0, 0, &[])?;
            let result = (|| -> Result<(), String> {
                s.write_block(CMD_WRITE_CONFIG, cfg, 0)?;
                if let Some(f) = frame {
                    s.write_block(CMD_WRITE_CUSTOM, f, 0)?;
                    if mirror_group != 0 {
                        s.write_block(CMD_WRITE_CUSTOM, f, CUSTOM_AREA_STRIDE * mirror_group)?;
                    }
                }
                s.query(CMD_END, 0, 0, &[])?;
                Ok(())
            })();
            if let Err(e) = result {
                let _ = s.query(CMD_END, 0, 0, &[]);
                return Err(e);
            }
        }
        let back = self.read_config(CONFIG_LEN, 0)?;
        if back != cfg {
            return Err(format!("config readback mismatch: wrote {}, read {}", hex(cfg), hex(&back)));
        }
        if let Some(f) = frame {
            if self.read_custom(0)? != f {
                return Err("custom colour area 0 readback mismatch".into());
            }
            if mirror_group != 0 && self.read_custom(mirror_group)? != f {
                return Err(format!("custom colour area {mirror_group} readback mismatch"));
            }
        }
        Ok(())
    }

    fn write_custom_only(&self, frame: &[u8], group: usize) -> Result<(), String> {
        self.ensure_writable()?;
        let group = check_group(group)?;
        {
            let mut s = self.session.lock().map_err(|_| "session lock poisoned")?;
            s.query(CMD_BEGIN, 0, 0, &[])?;
            let result = (|| -> Result<(), String> {
                s.write_block(CMD_WRITE_CUSTOM, frame, CUSTOM_AREA_STRIDE * group)?;
                s.query(CMD_END, 0, 0, &[])?;
                Ok(())
            })();
            if let Err(e) = result {
                let _ = s.query(CMD_END, 0, 0, &[]);
                return Err(e);
            }
        }
        if self.read_custom(group)? != frame {
            return Err(format!("custom colour area {group} readback mismatch"));
        }
        Ok(())
    }

    pub fn set_effect(
        &self,
        fields: &EffectFields,
        custom: Option<&[u8]>,
        colorset: usize,
    ) -> Result<Value, String> {
        if fields.is_empty() && custom.is_none() {
            return Err("no effect fields given".into());
        }
        let group = check_group(colorset)?;
        let mut dummy = vec![0u8; CONFIG_LEN];
        apply_fields(&mut dummy, fields)?;
        if custom.is_some() {
            match &fields.mode {
                Some(m) if resolve_mode(m)?.id == CUSTOM_MODE_ID => {}
                _ => return Err("per-key custom colours require mode 'custom'".into()),
            }
        }
        let mut frame: Option<Vec<u8>> = None;
        let mut mirror_group = 0usize;
        if let Some(f) = custom {
            mirror_group = group;
            if f.len() != CUSTOM_AREA_SIZE {
                return Err(format!("custom frame must be {CUSTOM_AREA_SIZE} bytes"));
            }
            frame = Some(f.to_vec());
        }
        let mut cfg = self.read_config(CONFIG_LEN, 0)?;
        apply_fields(&mut cfg, fields)?;
        if cfg[O_MODE] == CUSTOM_MODE_ID {
            cfg[O_CUSTOM_GROUP] = 0;
            cfg[O_VARIANT] = 0;
            if frame.is_none() {
                frame = Some(self.read_custom(0)?);
            }
        } else if frame.is_some() {
            return Err("per-key custom colours require custom mode".into());
        }
        self.commit(&cfg, frame.as_deref(), mirror_group)?;
        Ok(decode_config(&cfg))
    }

    pub fn set_custom(&self, frame: &[u8], colorset: usize, activate: bool) -> Result<Value, String> {
        let group = check_group(colorset)?;
        if frame.len() != CUSTOM_AREA_SIZE {
            return Err(format!("custom frame must be {CUSTOM_AREA_SIZE} bytes"));
        }
        if !activate {
            self.write_custom_only(frame, group)?;
            return Ok(json!({"activated": false, "colorset": group}));
        }
        let mut cfg = self.read_config(CONFIG_LEN, 0)?;
        apply_fields(&mut cfg, &EffectFields { mode: Some("custom".into()), ..Default::default() })?;
        cfg[O_CUSTOM_GROUP] = 0;
        cfg[O_VARIANT] = 0;
        self.commit(&cfg, Some(frame), group)?;
        let mut out = decode_config(&cfg);
        if let Some(obj) = out.as_object_mut() {
            obj.insert("activated".into(), json!(true));
            obj.insert("colorset".into(), json!(group));
        }
        Ok(out)
    }

    pub fn backup(&self, path: &str) -> Result<Value, String> {
        let mut custom = serde_json::Map::new();
        for g in 0..COLORSETS {
            custom.insert(g.to_string(), Value::String(hex(&self.read_custom(g)?)));
        }
        let doc = json!({
            "format": BACKUP_FORMAT,
            "version": BACKUP_VERSION,
            "created": iso_timestamp(),
            "device": self.label,
            "caps_hex": hex(&self.capabilities()?),
            "config_hex": hex(&self.read_config(CONFIG_LEN, 0)?),
            "config_full_hex": hex(&self.read_config(CONFIG_READ_MAX, 0)?),
            "keymap_hex": hex(&self.read_keymap()?),
            "led_table_hex": hex(&self.read_led_table()?),
            "custom": custom,
        });
        let dest = Path::new(path);
        let parent = dest.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent).map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
        let tmp = parent.join(format!(".ajazz-backup-{}.tmp", std::process::id()));
        let text = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())? + "\n";
        fs::write(&tmp, text).map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
        fs::rename(&tmp, dest).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            format!("cannot write {}: {e}", dest.display())
        })?;
        Ok(doc)
    }

    pub fn load_backup(path: &str) -> Result<Value, String> {
        let text = fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}"))?;
        let doc: Value = serde_json::from_str(&text).map_err(|e| format!("invalid backup JSON: {e}"))?;
        if doc.get("format").and_then(|v| v.as_str()) != Some(BACKUP_FORMAT) {
            return Err("not an ajazz-ak820 backup file".into());
        }
        if doc.get("version").and_then(|v| v.as_i64()) != Some(BACKUP_VERSION) {
            return Err(format!("unsupported backup version {:?}", doc.get("version")));
        }
        Ok(doc)
    }

    pub fn restore(&self, path: &str, config: bool, custom: bool) -> Result<Value, String> {
        self.ensure_writable()?;
        if !config && !custom {
            return Err("nothing to restore".into());
        }
        let doc = Self::load_backup(path)?;
        let cfg: Option<Vec<u8>> = if config {
            let hexstr = doc.get("config_hex").and_then(|v| v.as_str()).ok_or("backup config_hex is missing or invalid")?;
            let bytes = unhex(hexstr).map_err(|_| "backup config_hex is missing or invalid")?;
            if bytes.len() != CONFIG_LEN {
                return Err(format!("backup config must be {CONFIG_LEN} bytes"));
            }
            Some(bytes)
        } else {
            None
        };
        let mut areas: BTreeMap<usize, Vec<u8>> = BTreeMap::new();
        if custom {
            let custom_obj = doc.get("custom").and_then(|v| v.as_object()).ok_or("backup custom data is missing or invalid")?;
            for g in 0..COLORSETS {
                let hexstr = custom_obj
                    .get(&g.to_string())
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| format!("backup custom area {g} is missing or invalid"))?;
                let bytes = unhex(hexstr).map_err(|_| format!("backup custom area {g} is missing or invalid"))?;
                if bytes.len() != CUSTOM_AREA_SIZE {
                    return Err(format!("backup custom area {g} must be {CUSTOM_AREA_SIZE} bytes"));
                }
                areas.insert(g, bytes);
            }
        }
        {
            let mut s = self.session.lock().map_err(|_| "session lock poisoned")?;
            s.query(CMD_BEGIN, 0, 0, &[])?;
            let result = (|| -> Result<(), String> {
                if let Some(c) = &cfg {
                    s.write_block(CMD_WRITE_CONFIG, c, 0)?;
                }
                for (g, area) in &areas {
                    s.write_block(CMD_WRITE_CUSTOM, area, CUSTOM_AREA_STRIDE * g)?;
                }
                s.query(CMD_END, 0, 0, &[])?;
                Ok(())
            })();
            if let Err(e) = result {
                let _ = s.query(CMD_END, 0, 0, &[]);
                return Err(e);
            }
        }
        if let Some(c) = &cfg {
            let back = self.read_config(CONFIG_LEN, 0)?;
            if &back != c {
                return Err(format!("config restore readback mismatch: wrote {}, read {}", hex(c), hex(&back)));
            }
        }
        for (g, area) in &areas {
            if &self.read_custom(*g)? != area {
                return Err(format!("custom area {g} restore readback mismatch"));
            }
        }
        Ok(json!({"config": cfg.is_some(), "custom": !areas.is_empty()}))
    }

    pub fn stream(&self, keepalive_s: f64) -> Result<Stream, String> {
        self.ensure_writable()?;
        Ok(Stream::new(self.session.clone(), keepalive_s))
    }
}

fn iso_timestamp() -> String {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let (h, m, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // Civil-from-days (Howard Hinnant).
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mth = mp + if mp < 10 { 3 } else { -9 };
    let year = y + if mth <= 2 { 1 } else { 0 };
    format!("{year:04}-{mth:02}-{d:02}T{h:02}:{m:02}:{s:02}+00:00")
}

pub struct Stream {
    inner: Arc<StreamInner>,
}

struct StreamInner {
    session: Arc<Mutex<Session>>,
    frame: Mutex<Vec<u8>>,
    dirty: Mutex<bool>,
    cv: Condvar,
    stop: AtomicBool,
    paused: AtomicBool,
    keepalive: Duration,
    error: Mutex<Option<String>>,
    frames_sent: AtomicU64,
    closed: AtomicBool,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl Stream {
    fn new(session: Arc<Mutex<Session>>, keepalive_s: f64) -> Self {
        let inner = Arc::new(StreamInner {
            session,
            frame: Mutex::new(vec![0u8; CUSTOM_AREA_SIZE]),
            dirty: Mutex::new(false),
            cv: Condvar::new(),
            stop: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            keepalive: Duration::from_secs_f64(keepalive_s.max(0.001)),
            error: Mutex::new(None),
            frames_sent: AtomicU64::new(0),
            closed: AtomicBool::new(false),
            thread: Mutex::new(None),
        });
        let worker = inner.clone();
        let handle = thread::Builder::new()
            .name("ajazz-stream".into())
            .spawn(move || stream_loop(worker))
            .ok();
        if let Ok(mut t) = inner.thread.lock() {
            *t = handle;
        }
        Self { inner }
    }

    pub fn set(&self, slot: u8, rgb: [u8; 3]) {
        if let Ok(mut f) = self.inner.frame.lock() {
            let off = slot as usize * 3;
            if off + 3 <= f.len() {
                f[off..off + 3].copy_from_slice(&rgb);
            }
        }
    }

    pub fn set_many(&self, updates: &[(u8, [u8; 3])]) {
        for (slot, rgb) in updates {
            self.set(*slot, *rgb);
        }
    }

    pub fn fill(&self, rgb: [u8; 3]) {
        if let Ok(mut f) = self.inner.frame.lock() {
            for chunk in f.chunks_exact_mut(3) {
                chunk.copy_from_slice(&rgb);
            }
        }
    }

    pub fn set_frame(&self, frame: &[u8]) -> Result<(), String> {
        if frame.len() != CUSTOM_AREA_SIZE {
            return Err(format!("frame must be {CUSTOM_AREA_SIZE} bytes"));
        }
        if let Ok(mut f) = self.inner.frame.lock() {
            f.copy_from_slice(frame);
        }
        Ok(())
    }

    pub fn frame(&self) -> Vec<u8> {
        self.inner.frame.lock().map(|f| f.clone()).unwrap_or_else(|_| vec![0u8; CUSTOM_AREA_SIZE])
    }

    pub fn show(&self) {
        if let Ok(mut d) = self.inner.dirty.lock() {
            *d = true;
        }
        self.inner.cv.notify_all();
    }

    pub fn error(&self) -> Option<String> {
        self.inner.error.lock().ok().and_then(|e| e.clone())
    }

    pub fn close(&self) {
        if self.inner.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        self.inner.stop.store(true, Ordering::SeqCst);
        self.inner.cv.notify_all();
        if let Ok(mut t) = self.inner.thread.lock() {
            if let Some(h) = t.take() {
                let _ = h.join();
            }
        }
        let dirty = self.inner.dirty.lock().map(|d| *d).unwrap_or(false);
        if !self.inner.paused.load(Ordering::SeqCst) && dirty {
            let snap = self.frame();
            if let Ok(mut s) = self.inner.session.lock() {
                let _ = s.write_block(CMD_DIRECT, &snap, 0);
                self.inner.frames_sent.fetch_add(1, Ordering::SeqCst);
            }
            if let Ok(mut d) = self.inner.dirty.lock() {
                *d = false;
            }
        }
        if let Ok(mut s) = self.inner.session.lock() {
            let _ = s.query(CMD_DIRECT_END, 0, 0, &[]);
        }
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.close();
    }
}

fn stream_loop(inner: Arc<StreamInner>) {
    loop {
        let dirty = match inner.dirty.lock() {
            Ok(d) => d,
            Err(_) => return,
        };
        let (mut guard, _) = match inner.cv.wait_timeout(dirty, inner.keepalive) {
            Ok(v) => v,
            Err(_) => return,
        };
        if inner.stop.load(Ordering::SeqCst) {
            break;
        }
        *guard = false;
        drop(guard);
        if inner.paused.load(Ordering::SeqCst) {
            continue;
        }
        let snap = inner.frame.lock().map(|f| f.clone()).unwrap_or_else(|_| vec![0u8; CUSTOM_AREA_SIZE]);
        let res = match inner.session.lock() {
            Ok(mut s) => s.write_block(CMD_DIRECT, &snap, 0),
            Err(_) => Err("session lock poisoned".into()),
        };
        match res {
            Ok(()) => {
                inner.frames_sent.fetch_add(1, Ordering::SeqCst);
                if let Ok(mut e) = inner.error.lock() {
                    *e = None;
                }
            }
            Err(e) => {
                if let Ok(mut slot) = inner.error.lock() {
                    *slot = Some(e);
                }
                thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_parsing_rejects_signed_and_short_values() {
        assert_eq!(parse_color("#ff8800").unwrap(), [0xff, 0x88, 0x00]);
        assert_eq!(parse_color("red").unwrap(), [0xff, 0x00, 0x00]);
        assert!(parse_color("-10000").is_err());
        assert!(parse_color("12345").is_err());
    }

    #[test]
    fn apply_fields_validates_ranges() {
        let mut cfg = vec![0u8; CONFIG_LEN];
        let fields = EffectFields {
            mode: Some("wave".into()),
            brightness: Some(2),
            speed: Some(3),
            color: Some("ff8800".into()),
            direction: Some(1),
            random: Some(true),
            variant: Some(2),
            ..Default::default()
        };
        apply_fields(&mut cfg, &fields).unwrap();
        assert_eq!(cfg[O_MODE], 0x0D);
        assert_eq!(cfg[O_BRIGHTNESS], 2);
        assert_eq!(cfg[O_RGB..O_RGB + 3], [0xff, 0x88, 0x00]);
        let bad = EffectFields { brightness: Some(9), ..Default::default() };
        assert!(apply_fields(&mut cfg, &bad).is_err());
    }

    #[test]
    fn frame_roundtrip_uses_key_slots() {
        let frame = crate::layout::frame_from(&[(crate::layout::slot_of("W").unwrap(), [1, 2, 3])], [0, 0, 0]);
        let colors = frame_to_colors(&frame).unwrap();
        let map: BTreeMap<_, _> = colors.into_iter().collect();
        assert_eq!(map.get("W").map(String::as_str), Some("010203"));
        assert_eq!(map.get("A").map(String::as_str), Some("000000"));
    }
}
