//! The icon of `fr3.exe` for the Windows program. `windows/fr3.res` holds `windows/fr3.ico`, the two pictures of the original's resources:
//! `windres -O res` of a script with the line `1 ICON "windows/fr3.ico"`.

use std::path::Path;
use std::process::Command;

fn main() {
    println!("cargo::rerun-if-changed=windows/fr3.res");
    let target = |what: &str| std::env::var(format!("CARGO_CFG_TARGET_{what}")).unwrap_or_default();
    if target("OS") != "windows" {
        return;
    }
    if target("ENV") == "msvc" {
        let here = std::env::var("CARGO_MANIFEST_DIR").unwrap();
        println!("cargo::rustc-link-arg-bins={here}/windows/fr3.res");
        return;
    }
    // the linker of MinGW wants an object
    let object = Path::new(&std::env::var("OUT_DIR").unwrap()).join("icon.o");
    let windres = format!("{}-w64-mingw32-windres", target("ARCH"));
    let made = Command::new(windres)
        .args(["-J", "res", "-O", "coff", "-i", "windows/fr3.res", "-o"])
        .arg(&object)
        .status();
    if made.is_ok_and(|s| s.success()) {
        println!("cargo::rustc-link-arg-bins={}", object.display());
    } else {
        println!("cargo::warning=no windres: the program has no icon");
    }
}
