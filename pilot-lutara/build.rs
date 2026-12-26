use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-env-changed=WINDRES");
    println!("cargo:rerun-if-env-changed=KIVI_REQUIRE_WIN_RES");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let icon_path = manifest_dir.join("assets").join("icon.ico");
    if !icon_path.is_file() {
        println!("cargo:warning=Missing assets/icon.ico; skipping Windows resources");
        return;
    }

    let icon_rc = icon_path.display().to_string().replace('\\', "/");
    let app_manifest = out_dir.join("kivituner.manifest");
    let manifest_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity version="0.1.16.0" processorArchitecture="*" name="com.kivituner.native" type="win32"/>
  <description>kiviTuner Native ECU Calibration Workbench (Offline Test Build)</description>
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
      <dpiAwareness xmlns="http://schemas.microsoft-com:SMI/2016/WindowsSettings">PerMonitorV2, PerMonitor</dpiAwareness>
    </windowsSettings>
  </application>
</assembly>
"#;
    fs::write(&app_manifest, manifest_xml).expect("write kivituner.manifest");
    let manifest_rc = app_manifest.display().to_string().replace('\\', "/");

    let rc_path = out_dir.join("kivituner.rc");
    let rc_text = format!(
        "1 ICON \"{icon_rc}\"\n\
1 24 \"{manifest_rc}\"\n\
1 VERSIONINFO\n\
FILEVERSION 0,1,16,0\n\
PRODUCTVERSION 0,1,16,0\n\
FILEOS 0x40004\n\
FILETYPE 0x1\n\
BEGIN\n\
  BLOCK \"StringFileInfo\"\n\
  BEGIN\n\
    BLOCK \"040904B0\"\n\
    BEGIN\n\
      VALUE \"CompanyName\", \"kiviTuner Community\"\n\
      VALUE \"FileDescription\", \"kiviTuner Native (Offline Test Build)\"\n\
      VALUE \"FileVersion\", \"0.1.16.0\"\n\
      VALUE \"InternalName\", \"kivituner-lutara-pilot\"\n\
      VALUE \"LegalCopyright\", \"Copyright (c) 2026 kiviTuner Community (GPL-3.0-or-later)\"\n\
      VALUE \"OriginalFilename\", \"kiviTuner-native-windows-x64.exe\"\n\
      VALUE \"ProductName\", \"kiviTuner Native\"\n\
      VALUE \"ProductVersion\", \"0.1.16\"\n\
    END\n\
  END\n\
  BLOCK \"VarFileInfo\"\n\
  BEGIN\n\
    VALUE \"Translation\", 0x0409, 1200\n\
  END\n\
END\n"
    );
    fs::write(&rc_path, rc_text).expect("write kivituner.rc");

    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let require_res = env::var("KIVI_REQUIRE_WIN_RES").ok().as_deref() == Some("1");
    let res_obj = out_dir.join(if target_env == "msvc" {
        "kivituner.res"
    } else {
        "kivituner_res.o"
    });

    let candidates: Vec<String> = if let Ok(custom) = env::var("WINDRES") {
        vec![custom]
    } else if target_env == "msvc" {
        vec!["rc.exe".to_owned(), "rc".to_owned()]
    } else {
        vec![
            "x86_64-w64-mingw32-windres".to_owned(),
            "windres".to_owned(),
        ]
    };

    for tool in &candidates {
        let status = if tool.ends_with("rc.exe") || tool == "rc" {
            Command::new(tool)
                .arg("/nologo")
                .arg(format!("/fo{}", res_obj.display()))
                .arg(&rc_path)
                .status()
        } else {
            Command::new(tool)
                .arg("-i")
                .arg(&rc_path)
                .arg("-O")
                .arg("coff")
                .arg("-o")
                .arg(&res_obj)
                .status()
        };
        if let Ok(st) = status {
            if st.success() && Path::new(&res_obj).is_file() {
                println!("cargo:rustc-link-arg-bins={}", res_obj.display());
                return;
            }
            if require_res {
                panic!("Windows resource compiler '{tool}' failed with {st}");
            }
            println!("cargo:warning=Windows resource compiler '{tool}' failed with {st}");
            return;
        }
    }

    if require_res {
        panic!("No Windows resource compiler found (tried {candidates:?})");
    }
    println!(
        "cargo:warning=No Windows resource compiler found (tried {candidates:?}); icon/DPI manifest omitted"
    );
}
