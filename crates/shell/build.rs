//! Gives the program its icon, its manifest and what Explorer says about it, and packs `hyaloctl.exe` into it.
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=res");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("res/hyalo.ico").set_manifest_file("res/hyalo.manifest").set("ProductName", "Hyalo").set("FileDescription", "Hyalo").set("LegalCopyright", "Hyalo and Smooth contributors, GPL-3.0");
    if let Err(e) = r.compile() {
        // The program works without it, for those who build without the resource compiler.
        println!("cargo:warning=no icon: {e}");
    }
    // `HYALO_CTL` names a finished hyaloctl.exe, see `scripts/package.ps1`. Without it nothing is packed, and Hyalo
    // looks for the file beside itself.
    println!("cargo:rerun-if-env-changed=HYALO_CTL");
    let packed = std::env::var_os("HYALO_CTL").filter(|p| !p.is_empty()).map(PathBuf::from).map_or(vec![], |p| {
        println!("cargo:rerun-if-changed={}", p.display());
        std::fs::read(&p).unwrap_or_else(|e| panic!("HYALO_CTL: {}: {e}", p.display()))
    });
    std::fs::write(PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("hyaloctl.bin"), packed).unwrap();
    println!("cargo:rerun-if-env-changed=HYALO_TEST_SERVER");
}
