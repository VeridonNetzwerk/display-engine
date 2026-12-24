// SPDX-License-Identifier: GPL-3.0-or-later
//! Weitere Werte ohne Treiber: Lautstärke (Core Audio), Temperatur der Laufwerke (wie die
//! Windows-Einstellungen unter „Datenträger“, `StorageDeviceTemperatureProperty`) und der Name
//! des Prozessors (Registrierung).

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    IMMDeviceEnumerator, MMDeviceEnumerator, eCapture, eConsole, eRender,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::{
    IOCTL_STORAGE_QUERY_PROPERTY, PropertyStandardQuery, STORAGE_PROPERTY_QUERY,
    STORAGE_TEMPERATURE_DATA_DESCRIPTOR, StorageDeviceTemperatureProperty,
};
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::core::{HSTRING, w};

/// Lautstärke des Standard-Lautsprechers in Prozent (0 bei Stumm).
pub fn volume() -> Option<f64> {
    unsafe {
        // Schon initialisiert (auch in anderer Art) ist kein Fehler für uns.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let en: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let dev = en.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
        let vol: IAudioEndpointVolume = dev.Activate(CLSCTX_ALL, None).ok()?;
        if vol.GetMute().ok()?.as_bool() {
            return Some(0.0);
        }
        Some((vol.GetMasterVolumeLevelScalar().ok()? as f64 * 100.0).round())
    }
}

/// Ist das Standard-Mikrofon stumm? `None` ohne Mikrofon. Liest nur den Schalter, keinen Ton.
pub fn mic_muted() -> Option<bool> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let en: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let dev = en.GetDefaultAudioEndpoint(eCapture, eConsole).ok()?;
        let vol: IAudioEndpointVolume = dev.Activate(CLSCTX_ALL, None).ok()?;
        Some(vol.GetMute().ok()?.as_bool())
    }
}

/// Temperatur des physischen Laufwerks `n` (`\\.\PhysicalDriveN`) in °C. Braucht keinen
/// Treiber; NVMe- und die meisten SATA-Laufwerke melden sie.
pub fn drive_temp(n: u32) -> Option<f64> {
    unsafe {
        // Ohne Lese-/Schreibrechte geöffnet: reicht für Abfragen und braucht keinen Admin.
        let h: HANDLE = CreateFileW(
            &HSTRING::from(format!(r"\\.\PhysicalDrive{n}")),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
        .ok()?;
        let q = STORAGE_PROPERTY_QUERY {
            PropertyId: StorageDeviceTemperatureProperty,
            QueryType: PropertyStandardQuery,
            ..Default::default()
        };
        let mut buf = [0u8; 512];
        let mut got = 0u32;
        let ok = DeviceIoControl(
            h,
            IOCTL_STORAGE_QUERY_PROPERTY,
            Some(&q as *const _ as *const _),
            size_of::<STORAGE_PROPERTY_QUERY>() as u32,
            Some(buf.as_mut_ptr() as *mut _),
            buf.len() as u32,
            Some(&mut got),
            None,
        )
        .is_ok();
        let _ = CloseHandle(h);
        if !ok || (got as usize) < size_of::<STORAGE_TEMPERATURE_DATA_DESCRIPTOR>() {
            return None;
        }
        let d =
            std::ptr::read_unaligned(buf.as_ptr() as *const STORAGE_TEMPERATURE_DATA_DESCRIPTOR);
        if d.InfoCount == 0 {
            return None;
        }
        // Erster Eintrag = das Laufwerk selbst. Werte unter -50 oder über 150 sind ungültig.
        let t = d.TemperatureInfo[0].Temperature as f64;
        (-50.0..=150.0).contains(&t).then_some(t)
    }
}

/// Name des Prozessors, wie Windows ihn kennt (z. B. „AMD Ryzen 7 5700X3D 8-Core Processor“).
pub fn cpu_name() -> Option<String> {
    let mut buf = [0u16; 256];
    let mut len = (buf.len() * 2) as u32;
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0"),
            w!("ProcessorNameString"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut len),
        )
        .ok()
        .ok()?;
    }
    let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    let s = String::from_utf16_lossy(&buf[..end]).trim().to_string();
    (!s.is_empty()).then_some(s)
}
