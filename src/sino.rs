//! Sino Wealth 258a:013b (BY Tech / Machenike 80%) lighting protocol.
//!
//! Uses HID feature reports on the vendor collection (usage page 0xFF00):
//!   0x0A (42 B)  lighting mode / speed / brightness (read + write)
//!   0x0B (127 B) Game Mode per-key on/off mask
//!
//! Writes to 0x0A/0x0B erase a flash sector on this MCU, so callers should
//! apply a setting once instead of streaming it in a loop.

use std::fs::{File, OpenOptions};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::thread;
use std::time::Duration;

const fn ioc(dir: u64, magic: u8, nr: u8, size: usize) -> libc::c_ulong {
    ((dir << 30) | ((size as u64) << 16) | ((magic as u64) << 8) | nr as u64) as libc::c_ulong
}

const fn hid_get_feature(size: usize) -> libc::c_ulong {
    ioc(3, b'H', 0x07, size)
}

const fn hid_set_feature(size: usize) -> libc::c_ulong {
    ioc(3, b'H', 0x06, size)
}

pub const SINO_MODES: &[(u8, &str)] = &[
    (0, "off"),
    (1, "steady"),
    (2, "breathing"),
    (3, "reactive"),
    (4, "stream"),
    (5, "sweep"),
    (6, "wave"),
    (7, "snake"),
    (8, "waterfall"),
    (9, "ripples"),
    (10, "rain"),
    (11, "windmill"),
    (12, "game"),
];

pub fn resolve_sino_mode(value: &str) -> Result<u8, String> {
    let key = value.trim().to_ascii_lowercase();
    if let Some((id, _)) = SINO_MODES.iter().find(|(_, name)| *name == key) {
        return Ok(*id);
    }
    let id: u8 = key
        .parse()
        .map_err(|_| format!("unknown Sino Wealth mode {value:?}; valid: {}", SINO_MODES.iter().map(|(_, n)| *n).collect::<Vec<_>>().join(", ")))?;
    if SINO_MODES.iter().any(|(m, _)| *m == id) {
        Ok(id)
    } else {
        Err(format!("unknown Sino Wealth mode ID {id}"))
    }
}

pub fn sino_mode_name(id: u8) -> &'static str {
    SINO_MODES.iter().find(|(m, _)| *m == id).map(|(_, n)| *n).unwrap_or("unknown")
}

#[derive(Clone, Copy, Debug)]
pub struct SinoStatus {
    pub mode: u8,
    pub speed: u8,
    pub brightness: u8,
}

pub struct SinoKeyboard {
    file: File,
    path: String,
}

impl SinoKeyboard {
    pub fn open(path: &str) -> Result<Self, String> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NOCTTY | libc::O_CLOEXEC)
            .open(path)
            .map_err(|e| match e.kind() {
                std::io::ErrorKind::PermissionDenied => format!(
                    "permission denied opening {path}. Install the udev rule (scripts/install-udev.sh) or run with sudo"
                ),
                _ => format!("cannot open {path}: {e}"),
            })?;
        Ok(Self { file, path: path.to_string() })
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    fn get_feature(&self, report_id: u8, len: usize) -> Result<Vec<u8>, String> {
        let mut buf = vec![0u8; len];
        buf[0] = report_id;
        let req = hid_get_feature(len);
        let rc = unsafe { libc::ioctl(self.file.as_raw_fd(), req, buf.as_mut_ptr()) };
        if rc < 0 {
            return Err(format!("HIDIOCGFEATURE({report_id:#04x}, {len}) failed: {}", std::io::Error::last_os_error()));
        }
        Ok(buf)
    }

    fn set_feature(&self, buf: &mut [u8]) -> Result<(), String> {
        let req = hid_set_feature(buf.len());
        let rc = unsafe { libc::ioctl(self.file.as_raw_fd(), req, buf.as_mut_ptr()) };
        if rc < 0 {
            return Err(format!("HIDIOCSFEATURE({:#04x}, {}) failed: {}", buf[0], buf.len(), std::io::Error::last_os_error()));
        }
        Ok(())
    }

    fn read_0a(&self) -> Result<Vec<u8>, String> {
        let buf = self.get_feature(0x0A, 42)?;
        if buf[0] != 0x0A
            || buf[1] > 12
            || buf[9] != 0x93
            || (buf[14] != 0x10 && buf[14] != 0x0A)
            || buf[15..].iter().any(|b| *b != 0)
        {
            return Err(format!("unexpected 0x0A signature: {:02x?}", &buf[..buf.len().min(16)]));
        }
        Ok(buf)
    }

    pub fn status(&self) -> Result<SinoStatus, String> {
        let r = self.read_0a()?;
        Ok(SinoStatus {
            mode: r[1],
            speed: (6i16 - r[3] as i16).clamp(1, 5) as u8,
            brightness: (r[4] as i16 + 1).clamp(1, 5) as u8,
        })
    }

    pub fn set_lighting(
        &self,
        mode: u8,
        speed: Option<u8>,
        brightness: Option<u8>,
    ) -> Result<SinoStatus, String> {
        if !SINO_MODES.iter().any(|(m, _)| *m == mode) {
            return Err(format!("unsupported Sino Wealth mode {mode}"));
        }
        if let Some(s) = speed {
            if !(1..=5).contains(&s) {
                return Err(format!("speed must be 1..=5, got {s}"));
            }
        }
        if let Some(b) = brightness {
            if !(1..=5).contains(&b) {
                return Err(format!("brightness must be 1..=5, got {b}"));
            }
        }
        if mode == 12 {
            let mut mask = vec![0u8; 127];
            mask[0] = 0x0B;
            mask[1] = 0x01;
            for slot in [11usize, 16, 17, 23, 91, 96, 97, 103] {
                mask[slot] = 0x07;
            }
            self.set_feature(&mut mask)?;
            thread::sleep(Duration::from_millis(30));
        }
        let mut last_err = String::new();
        for attempt in 0..5u64 {
            if attempt > 0 {
                thread::sleep(Duration::from_millis(120 * attempt));
            }
            let mut r = match self.read_0a() {
                Ok(r) => r,
                Err(e) => {
                    last_err = e;
                    continue;
                }
            };
            r[1] = mode;
            if let Some(s) = speed {
                r[3] = 6 - s;
            }
            if let Some(b) = brightness {
                // Raw IRAM[0x14] is 0..4; raw >= 5 overflows the PWM period.
                r[4] = b - 1;
            }
            if let Err(e) = self.set_feature(&mut r) {
                last_err = e;
                continue;
            }
            thread::sleep(Duration::from_millis(30));
            match self.read_0a() {
                Ok(chk) if chk[1] == r[1] && chk[3] == r[3] && chk[4] == r[4] => {
                    return Ok(SinoStatus {
                        mode: chk[1],
                        speed: (6i16 - chk[3] as i16).clamp(1, 5) as u8,
                        brightness: (chk[4] as i16 + 1).clamp(1, 5) as u8,
                    });
                }
                Ok(_) => last_err = "readback mismatch after setting lighting".into(),
                Err(e) => last_err = e,
            }
        }
        Err(format!("keyboard busy or rejected the request: {last_err}"))
    }
}
