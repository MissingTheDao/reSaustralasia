//! Gives the program for Windows its icon, its version and a note that it needs no more rights than the player has. A tool named windres does that
//! (`WINDRES`, or that of MinGW-w64). Without it the program is built all the same, and only looks plainer.

use std::path::PathBuf;
use std::process::Command;

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security>
  </trustInfo>
</assembly>
"#;

fn main() {
    println!("cargo:rerun-if-env-changed=WINDRES");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|system| system == "windows") {
        if let Err(e) = describe() {
            println!("cargo:warning=the program for Windows has neither icon nor version: {e}");
        }
    }
}

fn describe() -> Result<(), String> {
    let variable = |name: &str| std::env::var(name).map_err(|e| format!("{name}: {e}"));
    let folder = PathBuf::from(variable("OUT_DIR")?);
    let version = variable("CARGO_PKG_VERSION")?;
    let numbers = version.replace('.', ",") + ",0";
    let failed = |e: std::io::Error| e.to_string();
    std::fs::copy("assets/icon.ico", folder.join("icon.ico")).map_err(failed)?;
    std::fs::write(folder.join("program.manifest"), MANIFEST).map_err(failed)?;
    let lines: String = [("FileDescription", "reSaustralasia"), ("ProductName", "reSaustralasia"), ("FileVersion", &version), ("ProductVersion", &version), ("OriginalFilename", "resaustralasia.exe")]
        .iter().map(|(name, value)| format!("VALUE \"{name}\", \"{value}\\0\"\n")).collect();
    let script = format!("1 ICON \"icon.ico\"\n1 24 \"program.manifest\"\n1 VERSIONINFO\nFILEVERSION {numbers}\nPRODUCTVERSION {numbers}\nFILEOS 0x40004\nFILETYPE 1\nBEGIN\n\
        BLOCK \"StringFileInfo\"\nBEGIN\nBLOCK \"040904B0\"\nBEGIN\n{lines}END\nEND\nBLOCK \"VarFileInfo\"\nBEGIN\nVALUE \"Translation\", 0x409, 1200\nEND\nEND\n");
    std::fs::write(folder.join("program.rc"), script).map_err(failed)?;
    let tool = std::env::var("WINDRES").unwrap_or_else(|_| "x86_64-w64-mingw32-windres".into());
    let done = Command::new(&tool).current_dir(&folder).args(["program.rc", "-O", "coff", "-o", "program.o"]).status().map_err(|e| format!("{tool}: {e}"))?;
    if !done.success() {
        return Err(format!("{tool}: {done}"));
    }
    println!("cargo:rustc-link-arg-bins={}", folder.join("program.o").display());
    Ok(())
}
