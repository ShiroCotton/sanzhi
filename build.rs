fn main() {
    // The menu bar app does not load Mac frameworks it never uses.
    // Not for sanzhi-reader: it finds Vision and ScreenCaptureKit by name, so the linker thinks they are unused.
    println!("cargo:rustc-link-arg-bin=sanzhi=-Wl,-dead_strip_dylibs");
    println!("cargo:rerun-if-changed=build.rs");
}
