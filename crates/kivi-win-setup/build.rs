use std::path::Path;

fn main() {
    println!("cargo:rerun-if-env-changed=KIVI_WIN_PAYLOAD");
    let out_dir = std::env::var_os("OUT_DIR").expect("OUT_DIR not set by Cargo");
    let out_file = Path::new(&out_dir).join("embedded_payload.rs");

    let generated = if let Ok(payload_path) = std::env::var("KIVI_WIN_PAYLOAD") {
        let path = Path::new(&payload_path);
        if !path.is_file() {
            panic!("KIVI_WIN_PAYLOAD points to missing file: {}", path.display());
        }
        let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        println!("cargo:rerun-if-changed={}", abs.display());
        // Strip Windows verbatim prefix `\\?\` if present for clean raw literal embedding.
        let clean = abs.to_string_lossy();
        let trimmed = clean.strip_prefix(r"\\?\").unwrap_or(&clean);
        format!("pub const EMBEDDED_PAYLOAD: Option<&[u8]> = Some(include_bytes!(r#\"{trimmed}\"#));\n")
    } else {
        "pub const EMBEDDED_PAYLOAD: Option<&[u8]> = None;\n".to_string()
    };
    std::fs::write(&out_file, generated).expect("failed to write embedded_payload.rs");

    #[cfg(target_os = "windows")]
    embed_windows_resources();
}

#[cfg(target_os = "windows")]
fn embed_windows_resources() {
    let icon_path = Path::new("../../src-tauri/icons/icon.ico");
    println!("cargo:rerun-if-changed={}", icon_path.display());

    let mut res = tauri_winres::WindowsResource::new();
    res.set_icon(&icon_path.to_string_lossy());
    res.set("FileDescription", "kiviTuner Workstation Setup");
    res.set("ProductName", "kiviTuner Setup");
    res.set("CompanyName", "kiviTuner Community");
    res.set(
        "LegalCopyright",
        "Copyright (c) 2026 kiviTuner Community (GPL-3.0-or-later)",
    );
    res.set_manifest(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity version="1.0.0.0" processorArchitecture="*" name="com.kivituner.setup" type="win32"/>
  <description>kiviTuner Workstation Setup</description>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="urn:schemas-microsoft-com:SMI/2016/WindowsSettings">PerMonitorV2, PerMonitor</dpiAwareness>
    </windowsSettings>
  </application>
</assembly>"#,
    );
    res.compile()
        .expect("failed to compile Windows installer icon and manifest");
}
