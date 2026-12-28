// SPDX-License-Identifier: GPL-3.0-or-later
//! Translates the Slint UI and embeds the symbol and manifest.
//!
//! The manifest requires administrator privileges in release builds (sensors from phase 4).
//! `DE_AS_INVOKER=1` at build time disables this (measurements, development). Debug builds
//! always run without administrator privileges.

use std::path::PathBuf;

fn main() {
    slint_build::compile_with_config(
        "ui/app.slint",
        slint_build::CompilerConfiguration::new().with_style("fluent-dark".into()),
    )
    .expect("Slint-Oberfläche lässt sich nicht übersetzen");

    println!("cargo:rerun-if-env-changed=DE_AS_INVOKER");
    println!("cargo:rerun-if-changed=ui/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let release = std::env::var("PROFILE").as_deref() == Ok("release");
    let as_invoker = std::env::var("DE_AS_INVOKER").as_deref() == Ok("1");
    let level = if release && !as_invoker {
        "requireAdministrator"
    } else {
        "asInvoker"
    };
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let manifest = out.join("app.manifest");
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
        .join("ui")
        .join("icon.ico");
    let esc = |p: &std::path::Path| {
        let s = p.display().to_string();
        s.strip_prefix(r"\\?\").unwrap_or(&s).replace('\\', "\\\\")
    };
    let rc = out.join("app.rc");
    std::fs::write(
        &rc,
        format!("1 ICON \"{}\"\n1 24 \"{}\"\n", esc(&icon), esc(&manifest)),
    )
    .unwrap();
    embed_resource::compile(&rc, embed_resource::NONE)
        .manifest_required()
        .unwrap();
}
