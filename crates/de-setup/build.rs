// SPDX-License-Identifier: GPL-3.0-or-later
//! Übersetzt die Oberfläche, packt die Programmdateien ein und bettet Symbol, Manifest und
//! Versionsangaben ein.
//!
//! - `DE_SETUP_PAYLOAD=<Ordner>`: Die Dateien aus [`pack::FILES`] in diesem Ordner werden
//!   eingebettet; das Ergebnis ist der Installer. Ohne die Variable bleibt das Paket leer und
//!   das Programm ist der Deinstaller (`uninstall.exe`). `tools/build-installer.ps1` baut beides.
//! - Im Release-Build verlangt das Manifest Administratorrechte (Program Files, Registrierung
//!   für alle Nutzer, Autostart mit höchsten Rechten). `DE_AS_INVOKER=1` schaltet das ab.

use std::path::{Path, PathBuf};

#[allow(dead_code)]
#[path = "src/pack.rs"]
mod pack;

fn main() {
    slint_build::compile_with_config(
        "ui/setup.slint",
        slint_build::CompilerConfiguration::new().with_style("fluent-dark".into()),
    )
    .expect("Slint-Oberfläche lässt sich nicht übersetzen");

    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    payload(&out);

    println!("cargo:rerun-if-env-changed=DE_AS_INVOKER");
    println!("cargo:rerun-if-changed=../de-ui/ui/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    resources(&out);
}

fn payload(out: &Path) {
    println!("cargo:rerun-if-env-changed=DE_SETUP_PAYLOAD");
    let dest = out.join("payload.bin");
    let Some(dir) = std::env::var_os("DE_SETUP_PAYLOAD") else {
        std::fs::write(&dest, []).unwrap();
        return;
    };
    let dir = PathBuf::from(dir);
    let mut files = Vec::new();
    for name in pack::FILES {
        let p = dir.join(name);
        println!("cargo:rerun-if-changed={}", p.display());
        match std::fs::read(&p) {
            Ok(data) => files.push((name.to_string(), data)),
            Err(e) => panic!("DE_SETUP_PAYLOAD: {} fehlt ({e})", p.display()),
        }
    }
    std::fs::write(&dest, pack::pack(&files)).unwrap();
}

fn resources(out: &Path) {
    let release = std::env::var("PROFILE").as_deref() == Ok("release");
    let as_invoker = std::env::var("DE_AS_INVOKER").as_deref() == Ok("1");
    let level = if release && !as_invoker {
        "requireAdministrator"
    } else {
        "asInvoker"
    };
    let manifest = out.join("setup.manifest");
    std::fs::write(
        &manifest,
        format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security><requestedPrivileges>
      <requestedExecutionLevel level="{level}" uiAccess="false"/>
    </requestedPrivileges></security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application><supportedOS Id="{{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}}"/></application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </windowsSettings>
  </application>
  <dependency><dependentAssembly>
    <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
  </dependentAssembly></dependency>
</assembly>
"#
        ),
    )
    .unwrap();
    let icon = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap())
        .join("..")
        .join("de-ui")
        .join("ui")
        .join("icon.ico");
    let esc = |p: &Path| {
        let s = p.display().to_string();
        s.strip_prefix(r"\\?\").unwrap_or(&s).replace('\\', "\\\\")
    };
    let v = std::env::var("CARGO_PKG_VERSION").unwrap();
    let mut n = v.split(['.', '-']).map(|x| x.parse::<u16>().unwrap_or(0));
    let (a, b, c) = (
        n.next().unwrap_or(0),
        n.next().unwrap_or(0),
        n.next().unwrap_or(0),
    );
    let rc = out.join("setup.rc");
    std::fs::write(
        &rc,
        format!(
            r#"1 ICON "{icon}"
1 24 "{manifest}"
1 VERSIONINFO
FILEVERSION {a},{b},{c},0
PRODUCTVERSION {a},{b},{c},0
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040704b0"
    BEGIN
      VALUE "CompanyName", "VeridonNetzwerk"
      VALUE "FileDescription", "Display Engine Setup"
      VALUE "FileVersion", "{v}"
      VALUE "ProductName", "Display Engine"
      VALUE "ProductVersion", "{v}"
      VALUE "LegalCopyright", "GPL-3.0-or-later"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x0407, 1200
  END
END
"#,
            icon = esc(&icon),
            manifest = esc(&manifest),
        ),
    )
    .unwrap();
    embed_resource::compile(&rc, embed_resource::NONE)
        .manifest_required()
        .unwrap();
}
