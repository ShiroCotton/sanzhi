//! Puts the icon and the description of the program into Sanzhi.exe.
fn main() {
    for f in ["build.rs", "icon.ico", "app.manifest"] { println!("cargo:rerun-if-changed={f}") }
    // Only a Windows computer has the tool for this. On another system the code is only checked.
    if !cfg!(windows) { return }
    let mut r = winresource::WindowsResource::new();
    r.set_icon("icon.ico").set_manifest_file("app.manifest").set("ProductName", "Sanzhi").set("FileDescription", "Sanzhi 三只").set("LegalCopyright", "ShiroCotton");
    r.compile().expect("icon and manifest");
}
