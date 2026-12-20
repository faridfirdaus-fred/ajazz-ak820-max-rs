//! EVision V2 lighting protocol (HID report ID 4, 64-byte reports).

use std::fs::{File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::time::{Duration, Instant};

pub const REPORT_ID: u8 = 0x04;
pub const PACKET_SIZE: usize = 64;
pub const CHUNK_SIZE: usize = 0x38;

pub const CMD_BEGIN: u8 = 0x01;
pub const CMD_END: u8 = 0x02;
pub const CMD_READ_CAPS: u8 = 0x03;
pub const CMD_READ_CONFIG: u8 = 0x05;
pub const CMD_WRITE_CONFIG: u8 = 0x06;
pub const CMD_READ_KEYMAP: u8 = 0x07;
pub const CMD_READ_CUSTOM: u8 = 0x0A;
pub const CMD_WRITE_CUSTOM: u8 = 0x0B;
pub const CMD_DIRECT: u8 = 0x12;
pub const CMD_DIRECT_END: u8 = 0x13;
pub const CMD_READ_LED_TABLE: u8 = 0x1B;

pub const READ_ONLY_COMMANDS: &[u8] = &[
    CMD_READ_CAPS,
    CMD_READ_CONFIG,
    CMD_READ_KEYMAP,
    CMD_READ_CUSTOM,
    CMD_READ_LED_TABLE,
];
pub const WRITE_COMMANDS: &[u8] = &[
    CMD_BEGIN,
    CMD_END,
    CMD_WRITE_CONFIG,
    CMD_WRITE_CUSTOM,
    CMD_DIRECT,
    CMD_DIRECT_END,
];

pub const MAP_SIZE: usize = 128;
pub const CONFIG_READ_MAX: usize = 0x80;
pub const CONFIG_WRITE_MAX: usize = 0x1D;
pub const CAPS_SIZE: usize = 0x22;
pub const KEYMAP_SIZE: usize = 3 * MAP_SIZE;
pub const CUSTOM_AREA_SIZE: usize = 3 * MAP_SIZE;
pub const CUSTOM_AREA_STRIDE: usize = 0x200;
pub const CUSTOM_AREAS: usize = 3;
pub const LED_TABLE_SIZE: usize = 0x80;

pub fn is_write_command(cmd: u8) -> bool {
    WRITE_COMMANDS.contains(&cmd)
}

fn ranges(cmd: u8) -> Vec<(usize, usize)> {
    match cmd {
        CMD_READ_CAPS => vec![(0, CAPS_SIZE)],
        CMD_READ_CONFIG => vec![(0, CONFIG_READ_MAX)],
        CMD_WRITE_CONFIG => vec![(0, CONFIG_WRITE_MAX)],
        CMD_READ_KEYMAP => vec![(0, KEYMAP_SIZE)],
        CMD_READ_CUSTOM | CMD_WRITE_CUSTOM => (0..CUSTOM_AREAS)
            .map(|a| (CUSTOM_AREA_STRIDE * a, CUSTOM_AREA_STRIDE * a + CUSTOM_AREA_SIZE))
            .collect(),
        CMD_DIRECT => vec![(0, KEYMAP_SIZE)],
        CMD_READ_LED_TABLE => vec![(0, LED_TABLE_SIZE)],
        CMD_BEGIN | CMD_END | CMD_DIRECT_END => vec![(0, 0)],
        _ => vec![],
    }
}

pub fn checksum(packet: &[u8]) -> u16 {
    let end = packet.len().min(PACKET_SIZE);
    packet[3..end].iter().map(|b| *b as u16).sum::<u16>() & 0xFFFF
}

pub fn build_packet(cmd: u8, length: usize, offset: usize, data: &[u8]) -> Result<Vec<u8>, String> {
    if length > CHUNK_SIZE {
        return Err(format!("length must be 0..{CHUNK_SIZE}, got {length}"));
    }
    if offset > 0xFFFF {
        return Err(format!("offset must be 0..0xffff, got {offset}"));
    }
    if data.len() > CHUNK_SIZE {
        return Err(format!("data too long for one packet ({} > {CHUNK_SIZE})", data.len()));
    }
    if !data.is_empty() && data.len() != length {
        return Err("data length must match the length field".into());
    }
    let mut buf = vec![0u8; PACKET_SIZE];
    buf[0] = REPORT_ID;
    buf[3] = cmd;
    buf[4] = length as u8;
    buf[5] = (offset & 0xFF) as u8;
    buf[6] = ((offset >> 8) & 0xFF) as u8;
    buf[8..8 + data.len()].copy_from_slice(data);
    let c = checksum(&buf);
    buf[1] = (c & 0xFF) as u8;
    buf[2] = (c >> 8) as u8;
    Ok(buf)
}

pub fn validate_request(cmd: u8, length: usize, offset: usize, data: &[u8]) -> Result<(), String> {
    if !READ_ONLY_COMMANDS.contains(&cmd) && !WRITE_COMMANDS.contains(&cmd) {
        return Err(format!("command {cmd:#04x} is not on the allow-list"));
    }
    if length > CHUNK_SIZE {
        return Err(format!("length {length} outside 0..{CHUNK_SIZE}"));
    }
    if data.len() > CHUNK_SIZE || (!data.is_empty() && data.len() != length) {
        return Err("data length does not match the request length".into());
    }
    if offset > 0xFFFF {
        return Err(format!("offset {offset} outside 0..0xffff"));
    }
    let span = length.max(data.len());
    if !ranges(cmd).iter().any(|(lo, hi)| *lo <= offset && offset + span <= *hi) {
        return Err(format!(
            "command {cmd:#04x} at offset {offset:#x} length {span:#x} is outside the ranges the vendor application uses"
        ));
    }
    Ok(())
}

pub trait Transport: Send {
    fn write_packet(&mut self, packet: &[u8]) -> Result<(), String>;
    fn read_packet(&mut self, timeout_ms: u64) -> Result<Option<Vec<u8>>, String>;
    fn drain(&mut self) -> Result<(), String>;
}

pub struct HidrawTransport {
    file: File,
    path: String,
}

impl HidrawTransport {
    pub fn open(path: &str) -> Result<Self, String> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NOCTTY | libc::O_CLOEXEC)
            .open(path)
            .map_err(|e| match e.kind() {
                io::ErrorKind::PermissionDenied => format!(
                    "permission denied opening {path}. Install the udev rule (scripts/install-udev.sh) or run with sudo"
                ),
                _ => format!("cannot open {path}: {e}"),
            })?;
        Ok(Self { file, path: path.to_string() })
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    fn poll_readable(&self, timeout_ms: u64) -> Result<bool, String> {
        let mut pfd = libc::pollfd { fd: self.file.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        let rc = unsafe { libc::poll(&mut pfd, 1, timeout_ms.min(i32::MAX as u64) as i32) };
        if rc < 0 {
            let err = io::Error::last_os_error();
            if err.kind() == io::ErrorKind::Interrupted {
                return Ok(false);
            }
            return Err(format!("poll failed: {err}"));
        }
        Ok(rc > 0 && (pfd.revents & (libc::POLLIN | libc::POLLERR | libc::POLLHUP)) != 0)
    }

    fn read_once(&self) -> Result<Option<Vec<u8>>, String> {
        let mut buf = [0u8; PACKET_SIZE];
        let rc = unsafe { libc::read(self.file.as_raw_fd(), buf.as_mut_ptr() as *mut libc::c_void, buf.len()) };
        if rc < 0 {
            let err = io::Error::last_os_error();
            if err.kind() == io::ErrorKind::Interrupted || err.kind() == io::ErrorKind::WouldBlock {
                return Ok(None);
            }
            return Err(format!("read failed: {err}"));
        }
        if rc == 0 {
            return Err("device disconnected".into());
        }
        Ok(Some(buf[..rc as usize].to_vec()))
    }
}

impl Transport for HidrawTransport {
    fn write_packet(&mut self, packet: &[u8]) -> Result<(), String> {
        let mut written = 0usize;
        while written < packet.len() {
            let rc = unsafe {
                libc::write(
                    self.file.as_raw_fd(),
                    packet[written..].as_ptr() as *const libc::c_void,
                    packet.len() - written,
                )
            };
            if rc < 0 {
                let err = io::Error::last_os_error();
                if err.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(format!("write failed: {err}"));
            }
            if rc == 0 {
                return Err("short write: 0 bytes".into());
            }
            written += rc as usize;
        }
        Ok(())
    }

    fn read_packet(&mut self, timeout_ms: u64) -> Result<Option<Vec<u8>>, String> {
        let deadline = Instant::now() + Duration::from_millis(timeout_ms);
        loop {
            let now = Instant::now();
            if now >= deadline {
                return Ok(None);
            }
            let remaining = (deadline - now).as_millis() as u64;
            if !self.poll_readable(remaining)? {
                return Ok(None);
            }
            match self.read_once()? {
                Some(data) => return Ok(Some(data)),
                None => continue,
            }
        }
    }

    fn drain(&mut self) -> Result<(), String> {
        for _ in 0..256 {
            if !self.poll_readable(0)? {
                return Ok(());
            }
            match self.read_once()? {
                Some(_) => {}
                None => return Ok(()),
            }
        }
        Ok(())
    }
}

pub struct Session {
    transport: Box<dyn Transport>,
    pub allow_writes: bool,
    pub verbose: bool,
    pub timeout_ms: u64,
    pub retries: u32,
}

impl Session {
    pub fn new(transport: Box<dyn Transport>, allow_writes: bool, verbose: bool) -> Self {
        Self { transport, allow_writes, verbose, timeout_ms: 300, retries: 2 }
    }

    fn log(&self, prefix: &str, packet: &[u8]) {
        if self.verbose {
            let hex: Vec<String> = packet.iter().map(|b| format!("{b:02x}")).collect();
            eprintln!("{prefix} {}", hex.join(" "));
        }
    }

    pub fn query(&mut self, cmd: u8, length: usize, offset: usize, data: &[u8]) -> Result<Vec<u8>, String> {
        if is_write_command(cmd) && !self.allow_writes {
            return Err(format!("command {cmd:#04x} writes to the device; open with writes enabled"));
        }
        validate_request(cmd, length, offset, data)?;
        let packet = build_packet(cmd, length, offset, data)?;
        for attempt in 0..=self.retries {
            self.transport.drain()?;
            self.log(">>", &packet);
            self.transport.write_packet(&packet)?;
            if let Some(reply) = self.wait_reply(&packet, cmd)? {
                return Ok(reply);
            }
            if self.verbose {
                eprintln!(".. no echo for {cmd:#04x} (attempt {}/{})", attempt + 1, self.retries + 1);
            }
        }
        Err(format!("no reply to command {cmd:#04x} after {} attempt(s)", self.retries + 1))
    }

    fn wait_reply(&mut self, packet: &[u8], cmd: u8) -> Result<Option<Vec<u8>>, String> {
        let deadline = Instant::now() + Duration::from_millis(self.timeout_ms);
        loop {
            let now = Instant::now();
            if now >= deadline {
                return Ok(None);
            }
            let remaining = (deadline - now).as_millis() as u64;
            let Some(reply) = self.transport.read_packet(remaining)? else {
                return Ok(None);
            };
            self.log("<<", &reply);
            if reply.len() < 8 || reply[0] != REPORT_ID {
                continue;
            }
            if reply[1..4] == packet[1..4] && reply[5..7] == packet[5..7] {
                if reply[7] != 0 {
                    return Err(format!("device error status {:#04x} for command {cmd:#04x}", reply[7]));
                }
                return Ok(Some(reply));
            }
        }
    }

    pub fn read_block(&mut self, cmd: u8, total: usize, offset: usize) -> Result<Vec<u8>, String> {
        let mut out = Vec::with_capacity(total);
        while out.len() < total {
            let n = CHUNK_SIZE.min(total - out.len());
            let reply = self.query(cmd, n, offset + out.len(), &[])?;
            if reply.len() < 8 + n {
                return Err(format!(
                    "short reply to command {cmd:#04x}: {}/{} data bytes",
                    reply.len().saturating_sub(8),
                    n
                ));
            }
            out.extend_from_slice(&reply[8..8 + n]);
        }
        Ok(out)
    }

    pub fn write_block(&mut self, cmd: u8, data: &[u8], offset: usize) -> Result<(), String> {
        for (i, part) in data.chunks(CHUNK_SIZE).enumerate() {
            self.query(cmd, part.len(), offset + i * CHUNK_SIZE, part)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packet_layout_and_checksum() {
        let p = build_packet(CMD_READ_CONFIG, 0, 0, &[]).unwrap();
        assert_eq!(p.len(), 64);
        assert_eq!(p[0], 0x04);
        assert_eq!(p[3], 0x05);
        let c = checksum(&p);
        assert_eq!(p[1], (c & 0xFF) as u8);
        assert_eq!(p[2], (c >> 8) as u8);
    }

    #[test]
    fn ranges_reject_outside_vendor_use() {
        assert!(validate_request(CMD_WRITE_CONFIG, 0x1D, 0, &[]).is_ok());
        assert!(validate_request(CMD_WRITE_CONFIG, 1, 0x1D, &[0]).is_err());
        assert!(validate_request(0xAA, 0, 0, &[]).is_err());
        assert!(validate_request(CMD_READ_CUSTOM, 0x38, 0x200, &[]).is_ok());
        assert!(validate_request(CMD_READ_CUSTOM, 0x38, 0x600, &[]).is_err());
    }

    #[test]
    fn write_block_chunks_56_bytes() {
        let mut data = vec![0u8; 70];
        for (i, b) in data.iter_mut().enumerate() { *b = i as u8; }
        let parts: Vec<&[u8]> = data.chunks(CHUNK_SIZE).collect();
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].len(), 56);
        assert_eq!(parts[1].len(), 14);
    }
}
