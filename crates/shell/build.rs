//! Gives the program its icon, its manifest and what Explorer says about it.
fn main() {
    println!("cargo:rerun-if-changed=res");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("res/harbor.ico")
        .set_manifest_file("res/harbor.manifest")
        .set("ProductName", "Harbor")
        .set("FileDescription", "Harbor")
        .set("CompanyName", "Smooth contributors")
        .set("OriginalFilename", "harbor.exe")
        .set("InternalName", "harbor")
        .set("LegalCopyright", "Smooth contributors, GPL-3.0");
    if let Err(e) = r.compile() {
        // The program works without it, for those who build without the resource compiler.
        println!("cargo:warning=no icon: {e}");
    }
}
