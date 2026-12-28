// SPDX-License-Identifier: GPL-3.0-or-later
//! Autostart via a task in the Windows Task Scheduler: "at logon, with highest privileges". This
//! starts Display Engine at logon in the notification area without a UAC prompt.
//!
//! Only the current logged-in user's own task `Display Engine` is created and deleted, using
//! Windows' `schtasks.exe`.

use std::path::Path;

pub const TASK_NAME: &str = "Display Engine";

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Task as XML (Task Scheduler schema 1.2).
pub fn task_xml(exe: &Path, user: &str) -> String {
    let exe = xml_escape(&exe.display().to_string());
    let user = xml_escape(user);
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Startet Display Engine beim Anmelden im Infobereich.</Description>
  </RegistrationInfo>
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>
      <UserId>{user}</UserId>
    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>{user}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>false</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>
    <IdleSettings>
      <StopOnIdleEnd>false</StopOnIdleEnd>
      <RestartOnIdle>false</RestartOnIdle>
    </IdleSettings>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <RunOnlyIfIdle>false</RunOnlyIfIdle>
    <WakeToRun>false</WakeToRun>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>7</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>"{exe}"</Command>
      <Arguments>--tray</Arguments>
    </Exec>
  </Actions>
</Task>
"#
    )
}

/// `DOMAIN\User` of the logged-in user.
pub fn current_user() -> Option<String> {
    let user = std::env::var("USERNAME").ok()?;
    Some(match std::env::var("USERDOMAIN") {
        Ok(d) if !d.is_empty() => format!("{d}\\{user}"),
        _ => user,
    })
}

#[cfg(windows)]
fn schtasks(args: &[&str]) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let sys = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let exe = Path::new(&sys).join("System32").join("schtasks.exe");
    let out = std::process::Command::new(exe)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| e.to_string())?;
    // schtasks writes in the OEM codepage; for the message a lossless approximation suffices.
    let text = String::from_utf8_lossy(if out.status.success() {
        &out.stdout
    } else {
        &out.stderr
    })
    .trim()
    .to_string();
    if out.status.success() {
        Ok(text)
    } else {
        Err(text)
    }
}

/// Is the task created? Read-only.
#[cfg(windows)]
pub fn is_enabled() -> bool {
    schtasks(&["/Query", "/TN", TASK_NAME]).is_ok()
}

/// Creates the task (or replaces it). Requires admin rights.
#[cfg(windows)]
pub fn enable(exe: &Path) -> Result<(), String> {
    let user = current_user().ok_or("Nutzername unbekannt")?;
    let xml = task_xml(exe, &user);
    // The Task Scheduler expects UTF-16 with BOM.
    let mut bytes = vec![0xFF, 0xFE];
    for u in xml.encode_utf16() {
        bytes.extend_from_slice(&u.to_le_bytes());
    }
    let path = std::env::temp_dir().join(format!("display-engine-task-{}.xml", std::process::id()));
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    let p = path.display().to_string();
    let r = schtasks(&["/Create", "/TN", TASK_NAME, "/XML", &p, "/F"]);
    let _ = std::fs::remove_file(&path);
    r.map(|_| ())
}

/// Deletes the task. If it is already missing, that is not an error.
#[cfg(windows)]
pub fn disable() -> Result<(), String> {
    if !is_enabled() {
        return Ok(());
    }
    schtasks(&["/Delete", "/TN", TASK_NAME, "/F"]).map(|_| ())
}

#[cfg(not(windows))]
pub fn is_enabled() -> bool {
    false
}

#[cfg(not(windows))]
pub fn enable(_exe: &Path) -> Result<(), String> {
    Err("nur unter Windows".into())
}

#[cfg(not(windows))]
pub fn disable() -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xml_has_logon_trigger_highest_rights_and_escapes() {
        let x = task_xml(
            Path::new(r"C:\Program Files\A&B\display-engine.exe"),
            "PC\\Nutzer",
        );
        assert!(x.contains("<LogonTrigger>"));
        assert!(x.contains("<RunLevel>HighestAvailable</RunLevel>"));
        assert!(x.contains("<LogonType>InteractiveToken</LogonType>"));
        assert!(x.contains(r#"<Command>"C:\Program Files\A&amp;B\display-engine.exe"</Command>"#));
        assert!(x.contains("<Arguments>--tray</Arguments>"));
        assert!(x.contains("<UserId>PC\\Nutzer</UserId>"));
        assert!(x.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
    }
}
