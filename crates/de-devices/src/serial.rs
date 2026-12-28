// SPDX-License-Identifier: GPL-3.0-or-later
//! Serial displays (USB-serial, COM port): list ports and send bytes.
//!
//! `list_ports` only reads what Windows already knows about the ports (device instance
//! and COM name). A port is only opened after consent, see Engine.

use std::collections::VecDeque;
use std::time::Duration;

/// A COM port with the USB identifier of the device behind it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortInfo {
    /// e.g. `COM5`
    pub name: String,
    pub vid: u16,
    pub pid: u16,
    pub serial: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum SerialError {
    #[error(
        "Port {0} lässt sich nicht öffnen ({1}). Meist benutzt ihn gerade ein anderes Programm."
    )]
    Busy(String, String),
    #[error("Serielle Verbindung gestört: {0}")]
    Io(String),
}

/// A serial connection. Only bytes, no commands: the drivers know those.
pub trait SerialLink {
    fn write(&mut self, data: &[u8]) -> Result<(), SerialError>;
    /// Reads up to `n` bytes; fewer if nothing more arrives within `timeout`.
    fn read(&mut self, n: usize, timeout: Duration) -> Result<Vec<u8>, SerialError>;
    /// Discards received, not yet read bytes.
    fn flush_input(&mut self);
}

/// Fake connection for tests: records write operations, returns pre-set answers.
#[derive(Default)]
pub struct FakeSerial {
    pub writes: Vec<Vec<u8>>,
    pub replies: VecDeque<Vec<u8>>,
    pub flushes: usize,
}

impl FakeSerial {
    pub fn with_replies(replies: Vec<Vec<u8>>) -> Self {
        Self {
            replies: replies.into(),
            ..Default::default()
        }
    }

    /// All written bytes in one go.
    pub fn all_bytes(&self) -> Vec<u8> {
        self.writes.concat()
    }
}

impl SerialLink for FakeSerial {
    fn write(&mut self, data: &[u8]) -> Result<(), SerialError> {
        self.writes.push(data.to_vec());
        Ok(())
    }

    fn read(&mut self, n: usize, _timeout: Duration) -> Result<Vec<u8>, SerialError> {
        let mut r = self.replies.pop_front().unwrap_or_default();
        r.truncate(n);
        Ok(r)
    }

    fn flush_input(&mut self) {
        self.flushes += 1;
    }
}

/// Reads VID, PID and serial number from a Windows device instance like
/// `USB\VID_1A86&PID_5722\USB35INCHIPSV2`. On composite devices (`&MI_00`) there is no
/// serial number there; it is then on the parent device.
pub fn parse_instance_id(id: &str) -> Option<(u16, u16, Option<String>, bool)> {
    let up = id.to_ascii_uppercase();
    let vid_at = up.find("VID_")? + 4;
    let pid_at = up.find("PID_")? + 4;
    let vid = u16::from_str_radix(up.get(vid_at..vid_at + 4)?, 16).ok()?;
    let pid = u16::from_str_radix(up.get(pid_at..pid_at + 4)?, 16).ok()?;
    let composite = up.contains("&MI_");
    let parts: Vec<&str> = id.split('\\').collect();
    let serial = match parts.get(2) {
        // Identifiers invented by Windows contain '&' (e.g. `7&2a3b&0&1`) – no serial number.
        Some(s) if !composite && !s.contains('&') && !s.is_empty() => Some(s.to_string()),
        _ => None,
    };
    Some((vid, pid, serial, composite))
}

#[cfg(windows)]
mod win {
    use super::*;
    use windows::Win32::Devices::Communication::{
        COMMTIMEOUTS, DCB, NOPARITY, ONESTOPBIT, PURGE_RXCLEAR, PurgeComm, SetCommState,
        SetCommTimeouts, SetupComm,
    };
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        CM_Get_Device_IDW, CM_Get_Parent, CR_SUCCESS, DICS_FLAG_GLOBAL, DIGCF_DEVICEINTERFACE,
        DIGCF_PRESENT, DIREG_DEV, SP_DEVINFO_DATA, SetupDiDestroyDeviceInfoList,
        SetupDiEnumDeviceInfo, SetupDiGetClassDevsW, SetupDiGetDeviceInstanceIdW,
        SetupDiOpenDevRegKey,
    };
    use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE};
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_NONE, OPEN_EXISTING, ReadFile, WriteFile,
    };
    use windows::Win32::System::Registry::{KEY_READ, RegCloseKey, RegQueryValueExW};
    use windows::core::{GUID, HSTRING, w};

    /// Device class "COM port" (GUID_DEVINTERFACE_COMPORT from the Windows headers).
    const COMPORT: GUID = GUID::from_u128(0x86e0d1e0_8089_11d0_9ce4_08003e301f73);

    fn wide_to_string(buf: &[u16]) -> String {
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..end])
    }

    pub fn list_ports() -> Vec<PortInfo> {
        let mut out = Vec::new();
        // SAFETY: standard SetupAPI calls; all buffers live until the end of the call, the list is
        // freed at the end.
        unsafe {
            let Ok(set) = SetupDiGetClassDevsW(
                Some(&COMPORT),
                None,
                None,
                DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
            ) else {
                return out;
            };
            let mut i = 0;
            loop {
                let mut data = SP_DEVINFO_DATA {
                    cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
                    ..Default::default()
                };
                if SetupDiEnumDeviceInfo(set, i, &mut data).is_err() {
                    break;
                }
                i += 1;
                let mut buf = [0u16; 512];
                if SetupDiGetDeviceInstanceIdW(set, &data, Some(&mut buf), None).is_err() {
                    continue;
                }
                let id = wide_to_string(&buf);
                let Some((vid, pid, mut serial, composite)) = parse_instance_id(&id) else {
                    continue;
                };
                if composite {
                    let mut parent = 0u32;
                    if CM_Get_Parent(&mut parent, data.DevInst, 0) == CR_SUCCESS {
                        let mut pbuf = [0u16; 512];
                        if CM_Get_Device_IDW(parent, &mut pbuf, 0) == CR_SUCCESS {
                            serial = parse_instance_id(&wide_to_string(&pbuf)).and_then(|p| p.2);
                        }
                    }
                }
                let Ok(key) =
                    SetupDiOpenDevRegKey(set, &data, DICS_FLAG_GLOBAL.0, 0, DIREG_DEV, KEY_READ.0)
                else {
                    continue;
                };
                let mut name = [0u16; 64];
                let mut len = (name.len() * 2) as u32;
                let r = RegQueryValueExW(
                    key,
                    w!("PortName"),
                    None,
                    None,
                    Some(name.as_mut_ptr().cast()),
                    Some(&mut len),
                );
                let _ = RegCloseKey(key);
                if r.is_err() {
                    continue;
                }
                let name = wide_to_string(&name);
                if name.to_ascii_uppercase().starts_with("COM") {
                    out.push(PortInfo {
                        name,
                        vid,
                        pid,
                        serial,
                    });
                }
            }
            let _ = SetupDiDestroyDeviceInfoList(set);
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }

    /// Opened COM port: 115200 baud, 8N1, RTS/CTS flow control.
    pub struct ComPort {
        h: HANDLE,
        name: String,
    }

    // SAFETY: The handle belongs only to this object; Windows allows use from another thread, as
    // long as not simultaneously.
    unsafe impl Send for ComPort {}

    impl ComPort {
        pub fn open(name: &str) -> Result<Self, SerialError> {
            let path = HSTRING::from(format!(r"\\.\{name}"));
            let busy = |e: windows::core::Error| SerialError::Busy(name.into(), e.message());
            // SAFETY: valid, null-terminated path; the handle is closed in Drop.
            let h = unsafe {
                CreateFileW(
                    &path,
                    (GENERIC_READ | GENERIC_WRITE).0,
                    FILE_SHARE_NONE,
                    None,
                    OPEN_EXISTING,
                    FILE_FLAGS_AND_ATTRIBUTES(0),
                    None,
                )
            }
            .map_err(busy)?;
            let port = ComPort {
                h,
                name: name.into(),
            };
            // fBinary | fOutxCtsFlow | DTR on | RTS handshake – like pyserial with rtscts=True.
            let dcb = DCB {
                DCBlength: std::mem::size_of::<DCB>() as u32,
                BaudRate: 115_200,
                _bitfield: 1 | (1 << 2) | (1 << 4) | (2 << 12),
                ByteSize: 8,
                Parity: NOPARITY,
                StopBits: ONESTOPBIT,
                ..Default::default()
            };
            let io = |e: windows::core::Error| SerialError::Io(e.message());
            // SAFETY: valid handle and valid structures.
            unsafe {
                let _ = SetupComm(port.h, 1 << 16, 1 << 16);
                SetCommState(port.h, &dcb).map_err(io)?;
            }
            port.set_read_timeout(Duration::from_secs(1))?;
            Ok(port)
        }

        pub fn name(&self) -> &str {
            &self.name
        }

        fn set_read_timeout(&self, t: Duration) -> Result<(), SerialError> {
            let ms = t.as_millis().clamp(1, u32::MAX as u128) as u32;
            let to = COMMTIMEOUTS {
                ReadIntervalTimeout: 0,
                ReadTotalTimeoutMultiplier: 0,
                ReadTotalTimeoutConstant: ms,
                WriteTotalTimeoutMultiplier: 0,
                WriteTotalTimeoutConstant: 10_000,
            };
            // SAFETY: valid handle and structure.
            unsafe { SetCommTimeouts(self.h, &to) }.map_err(|e| SerialError::Io(e.message()))
        }
    }

    impl SerialLink for ComPort {
        fn write(&mut self, data: &[u8]) -> Result<(), SerialError> {
            let mut done = 0usize;
            while done < data.len() {
                let mut n = 0u32;
                // SAFETY: buffer and counter live until the end of the synchronous call.
                unsafe { WriteFile(self.h, Some(&data[done..]), Some(&mut n), None) }
                    .map_err(|e| SerialError::Io(e.message()))?;
                if n == 0 {
                    return Err(SerialError::Io("Zeitüberschreitung beim Senden".into()));
                }
                done += n as usize;
            }
            Ok(())
        }

        fn read(&mut self, n: usize, timeout: Duration) -> Result<Vec<u8>, SerialError> {
            self.set_read_timeout(timeout)?;
            let mut buf = vec![0u8; n];
            let mut got = 0u32;
            // SAFETY: buffer and counter live until the end of the synchronous call.
            unsafe { ReadFile(self.h, Some(&mut buf), Some(&mut got), None) }
                .map_err(|e| SerialError::Io(e.message()))?;
            buf.truncate(got as usize);
            Ok(buf)
        }

        fn flush_input(&mut self) {
            // SAFETY: valid handle.
            let _ = unsafe { PurgeComm(self.h, PURGE_RXCLEAR) };
        }
    }

    impl Drop for ComPort {
        fn drop(&mut self) {
            // SAFETY: handle belongs to us and is closed exactly once.
            let _ = unsafe { CloseHandle(self.h) };
        }
    }
}

#[cfg(windows)]
pub use win::{ComPort, list_ports};

#[cfg(not(windows))]
pub fn list_ports() -> Vec<PortInfo> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instance_ids_are_parsed() {
        assert_eq!(
            parse_instance_id(r"USB\VID_1A86&PID_5722\USB35INCHIPSV2"),
            Some((0x1a86, 0x5722, Some("USB35INCHIPSV2".into()), false))
        );
        assert_eq!(
            parse_instance_id(r"USB\VID_1A86&PID_FE0C&MI_00\7&1C2B&0&0000"),
            Some((0x1a86, 0xfe0c, None, true))
        );
        assert_eq!(
            parse_instance_id(r"USB\VID_0525&PID_A4A7\5&2ABC&0&3"),
            Some((0x0525, 0xa4a7, None, false))
        );
        assert_eq!(parse_instance_id(r"ACPI\PNP0501\1"), None);
    }
}
