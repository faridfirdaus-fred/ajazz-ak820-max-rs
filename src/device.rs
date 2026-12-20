//! HID device discovery on Linux via sysfs hidraw nodes.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use crate::keyboard::Keyboard;
use crate::protocol::{HidrawTransport, Session, REPORT_ID};
use crate::sino::SinoKeyboard;

pub const VENDOR_USAGE_PAGE: u16 = 0xFF1C;
pub const VENDOR_USAGE: u16 = 0x92;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProtocolKind {
    EVision,
    Sino,
}

pub const SUPPORTED_IDS: &[(u16, u16, &str, ProtocolKind)] = &[
    (0x0C45, 0x1007, "AJAZZ AK820 wired (vendor Keyboard.json, chip VS11K34A)", ProtocolKind::EVision),
    (0x320F, 0x505B, "AJAZZ AK820 wired EVision V2", ProtocolKind::EVision),
    (0x258A, 0x013B, "Sino Wealth / BY Tech 80% (258a:013b)", ProtocolKind::Sino),
];

#[derive(Clone, Debug, Default)]
pub struct DescriptorInfo {
    pub vendor_marker: bool,
    pub report_ids: Vec<u8>,
    pub output_bits: BTreeMap<u8, usize>,
    pub input_bits: BTreeMap<u8, usize>,
    pub feature_bits: BTreeMap<u8, usize>,
    pub top_usages: Vec<(u16, u16)>,
}

#[derive(Clone, Debug)]
pub struct HidDeviceInfo {
    pub path: String,
    pub hidraw: String,
    pub bus: u16,
    pub vid: u16,
    pub pid: u16,
    pub name: String,
    pub phys: String,
    pub descriptor: DescriptorInfo,
}

impl HidDeviceInfo {
    pub fn id_text(&self) -> String {
        format!("{:04x}:{:04x}", self.vid, self.pid)
    }

    pub fn protocol(&self) -> Option<ProtocolKind> {
        if self.vid == 0x258A && self.pid == 0x013B {
            let f0a = self.descriptor.feature_bits.get(&0x0A).copied().unwrap_or(0);
            let f0b = self.descriptor.feature_bits.get(&0x0B).copied().unwrap_or(0);
            if f0a >= 41 * 8 && f0b >= 126 * 8 {
                return Some(ProtocolKind::Sino);
            }
        }
        if SUPPORTED_IDS
            .iter()
            .any(|(v, p, _, k)| *v == self.vid && *p == self.pid && *k == ProtocolKind::EVision)
        {
            return Some(ProtocolKind::EVision);
        }
        None
    }

    pub fn supported(&self) -> bool {
        self.protocol().is_some()
    }

    pub fn score(&self) -> u32 {
        match self.protocol() {
            Some(ProtocolKind::Sino) => 120,
            Some(ProtocolKind::EVision) => {
                let mut score = 0;
                if self.descriptor.vendor_marker {
                    score += 100;
                }
                if self.descriptor.report_ids.contains(&REPORT_ID) {
                    score += 40;
                }
                if self.descriptor.output_bits.get(&REPORT_ID).copied().unwrap_or(0) >= 8 * 56 {
                    score += 10;
                }
                score
            }
            None => 0,
        }
    }

    pub fn label(&self) -> String {
        format!("{}  {}  score={}  {}", self.path, self.id_text(), self.score(), self.name)
    }
}

pub fn parse_report_descriptor(data: &[u8]) -> DescriptorInfo {
    let mut usage_page: u16 = 0;
    let mut report_size: usize = 0;
    let mut report_count: usize = 0;
    let mut report_id: u8 = 0;
    let mut local_usages: Vec<(u16, u16)> = Vec::new();
    let mut info = DescriptorInfo::default();
    let mut report_ids = std::collections::BTreeSet::new();

    let mut i = 0usize;
    let n = data.len();
    while i < n {
        let prefix = data[i];
        i += 1;
        if prefix == 0xFE {
            if i + 2 > n {
                break;
            }
            let size = data[i] as usize;
            i += 2 + size;
            continue;
        }
        let size_code = prefix & 0x03;
        let size = [0usize, 1, 2, 4][size_code as usize];
        let item_type = (prefix >> 2) & 0x03;
        let tag = (prefix >> 4) & 0x0F;
        if i + size > n {
            break;
        }
        let value: u32 = match size {
            0 => 0,
            1 => data[i] as u32,
            2 => u16::from_le_bytes([data[i], data[i + 1]]) as u32,
            4 => u32::from_le_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]),
            _ => 0,
        };
        i += size;

        match item_type {
            0 => {
                if tag == 0x08 || tag == 0x09 || tag == 0x0B {
                    let bits = report_size * report_count;
                    let map = match tag {
                        0x09 => &mut info.output_bits,
                        0x08 => &mut info.input_bits,
                        _ => &mut info.feature_bits,
                    };
                    *map.entry(report_id).or_insert(0) += bits;
                } else if tag == 0x0A && !local_usages.is_empty() {
                    info.top_usages.push(local_usages[0]);
                }
                local_usages.clear();
            }
            1 => match tag {
                0x00 => usage_page = value as u16,
                0x07 => report_size = value as usize,
                0x08 => {
                    report_id = value as u8;
                    report_ids.insert(report_id);
                }
                0x09 => report_count = value as usize,
                _ => {}
            },
            2 => {
                if tag == 0x00 {
                    let (up, use_) = if size == 4 {
                        (((value >> 16) & 0xFFFF) as u16, (value & 0xFFFF) as u16)
                    } else {
                        (usage_page, value as u16)
                    };
                    local_usages.push((up, use_));
                    if (up, use_) == (VENDOR_USAGE_PAGE, VENDOR_USAGE) {
                        info.vendor_marker = true;
                    }
                }
            }
            _ => {}
        }
    }
    info.report_ids = report_ids.into_iter().collect();
    info
}

fn parse_hid_id(text: &str) -> Option<(u16, u16, u16)> {
    let mut parts = text.trim().split(':');
    let bus = u16::from_str_radix(parts.next()?, 16).ok()?;
    let vid = u16::from_str_radix(parts.next()?, 16).ok()?;
    let pid = u16::from_str_radix(parts.next()?, 16).ok()?;
    Some((bus, vid, pid))
}

pub fn list_hidraw() -> Vec<HidDeviceInfo> {
    list_hidraw_from(Path::new("/sys/class/hidraw"), Path::new("/dev"))
}

pub fn list_hidraw_from(sys_class: &Path, dev_dir: &Path) -> Vec<HidDeviceInfo> {
    let mut nodes: Vec<(u32, std::path::PathBuf)> = fs::read_dir(sys_class)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .map(|n| n.starts_with("hidraw"))
                        .unwrap_or(false)
                })
                .map(|p| {
                    let idx = p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .and_then(|n| n.trim_start_matches("hidraw").parse::<u32>().ok())
                        .unwrap_or(0);
                    (idx, p)
                })
                .collect()
        })
        .unwrap_or_default();
    nodes.sort_by_key(|(i, _)| *i);

    let mut out = Vec::new();
    for (_, node) in nodes {
        let Some(hidraw) = node.file_name().and_then(|n| n.to_str()).map(|s| s.to_string()) else {
            continue;
        };
        let uevent = fs::read_to_string(node.join("device/uevent")).unwrap_or_default();
        let mut fields = std::collections::HashMap::new();
        for line in uevent.lines() {
            if let Some((k, v)) = line.split_once('=') {
                fields.insert(k.to_string(), v.to_string());
            }
        }
        let Some((bus, vid, pid)) = fields.get("HID_ID").and_then(|s| parse_hid_id(s)) else {
            continue;
        };
        let desc_bytes = fs::read(node.join("device/report_descriptor")).unwrap_or_default();
        let descriptor = if desc_bytes.is_empty() {
            DescriptorInfo::default()
        } else {
            parse_report_descriptor(&desc_bytes)
        };
        let path = dev_dir.join(&hidraw);
        if !path.exists() {
            continue;
        }
        out.push(HidDeviceInfo {
            path: path.to_string_lossy().to_string(),
            hidraw,
            bus,
            vid,
            pid,
            name: fields.get("HID_NAME").cloned().unwrap_or_default(),
            phys: fields.get("HID_PHYS").cloned().unwrap_or_default(),
            descriptor,
        });
    }
    out
}

fn pick_candidate(candidates: &[HidDeviceInfo]) -> Result<HidDeviceInfo, String> {
    if candidates.len() == 1 {
        return Ok(candidates[0].clone());
    }
    let best_score = candidates.iter().map(|c| c.score()).max().unwrap_or(0);
    let best: Vec<&HidDeviceInfo> = candidates.iter().filter(|c| c.score() == best_score).collect();
    if best_score > 0 && best.len() == 1 {
        return Ok(best[0].clone());
    }
    let rid4: Vec<&HidDeviceInfo> = candidates
        .iter()
        .filter(|c| c.descriptor.report_ids.contains(&REPORT_ID))
        .collect();
    if rid4.len() == 1 {
        return Ok(rid4[0].clone());
    }
    let lines = candidates.iter().map(|c| format!("  {}", c.label())).collect::<Vec<_>>().join("\n");
    Err(format!("multiple hidraw interfaces match; choose one with --path:\n{lines}"))
}

fn inspect_path(path: &str) -> Result<HidDeviceInfo, String> {
    let base = Path::new(path).file_name().and_then(|n| n.to_str()).unwrap_or("");
    let devices = list_hidraw();
    if let Some(d) = devices.into_iter().find(|d| d.path == path || d.hidraw == base) {
        return Ok(d);
    }
    Err(format!("no hidraw device found for {path}"))
}

pub fn resolve_device(path: Option<&str>, vid: Option<u16>, pid: Option<u16>) -> Result<HidDeviceInfo, String> {
    if (vid.is_some()) != (pid.is_some()) {
        return Err("--vid and --pid must be given together".into());
    }
    if let Some(p) = path {
        return inspect_path(p);
    }
    let devices = list_hidraw();
    if let (Some(v), Some(p)) = (vid, pid) {
        let cands: Vec<HidDeviceInfo> = devices.into_iter().filter(|d| d.vid == v && d.pid == p).collect();
        if cands.is_empty() {
            return Err(format!(
                "no hidraw device with USB ID {v:04x}:{p:04x} found; use --path to select a node directly"
            ));
        }
        return pick_candidate(&cands);
    }
    let cands: Vec<HidDeviceInfo> = devices.iter().filter(|d| d.supported()).cloned().collect();
    if cands.is_empty() {
        let available = if devices.is_empty() {
            "none".to_string()
        } else {
            devices.iter().map(|d| d.id_text()).collect::<Vec<_>>().join(", ")
        };
        let supported = SUPPORTED_IDS
            .iter()
            .map(|(v, p, _, _)| format!("{v:04x}:{p:04x}"))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(format!(
            "no supported keyboard found (supported USB IDs: {supported}; present hidraw IDs: {available}). \
             Run 'ajazz-ak820 devices --all' to list every hidraw node."
        ));
    }
    let best_score = cands.iter().map(|c| c.score()).max().unwrap_or(0);
    let top: Vec<HidDeviceInfo> = cands.into_iter().filter(|c| c.score() == best_score).collect();
    pick_candidate(&top)
}

pub enum Device {
    EVision(Keyboard),
    Sino(SinoKeyboard),
}

impl Device {
    pub fn open(
        path: Option<&str>,
        vid: Option<u16>,
        pid: Option<u16>,
        allow_writes: bool,
        verbose: bool,
    ) -> Result<Self, String> {
        let info = resolve_device(path, vid, pid)?;
        match info.protocol() {
            Some(ProtocolKind::EVision) => {
                let transport = HidrawTransport::open(&info.path)?;
                let session = Session::new(Box::new(transport), allow_writes, verbose);
                Ok(Device::EVision(Keyboard::new(session, info.label(), info.path.clone())))
            }
            Some(ProtocolKind::Sino) => Ok(Device::Sino(SinoKeyboard::open(&info.path)?)),
            None => Err(format!(
                "{} ({}) uses an unsupported protocol",
                info.path,
                info.id_text()
            )),
        }
    }

    pub fn protocol_name(&self) -> &'static str {
        match self {
            Device::EVision(_) => "EVision V2",
            Device::Sino(_) => "Sino Wealth (BY Tech)",
        }
    }

    pub fn path(&self) -> &str {
        match self {
            Device::EVision(kb) => kb.path(),
            Device::Sino(kb) => kb.path(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptor_parser_finds_evisison_vendor_collection() {
        // Minimal descriptor: vendor usage page 0xFF1C, usage 0x92, report id 4, 64-bit output.
        let desc = [
            0x06, 0x1C, 0xFF, // usage page 0xFF1C
            0x09, 0x92, // usage 0x92
            0xA1, 0x01, // collection application
            0x85, 0x04, // report id 4
            0x75, 0x08, // report size 8
            0x95, 0x08, // report count 8
            0x91, 0x02, // output
            0xC0,
        ];
        let info = parse_report_descriptor(&desc);
        assert!(info.vendor_marker);
        assert!(info.report_ids.contains(&4));
        assert_eq!(info.output_bits.get(&4), Some(&64));
    }

    #[test]
    fn descriptor_parser_finds_sino_feature_reports() {
        let desc = [
            0x06, 0x00, 0xFF, // usage page 0xFF00
            0x09, 0x01, // usage 1
            0xA1, 0x01, // collection application
            0x85, 0x0A, // report id 0x0A
            0x75, 0x08,
            0x95, 0x29, // 41 bytes
            0xB1, 0x02, // feature
            0x85, 0x0B, // report id 0x0B
            0x75, 0x08,
            0x95, 0x7E, // 126 bytes
            0xB1, 0x02,
            0xC0,
        ];
        let info = parse_report_descriptor(&desc);
        assert_eq!(info.feature_bits.get(&0x0A), Some(&(41 * 8)));
        assert_eq!(info.feature_bits.get(&0x0B), Some(&(126 * 8)));
    }
}
