fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        // Consumers should find a bundled dylib via their own rpath, even after
        // the Cargo build directory on the producing machine has gone away.
        println!("cargo::rustc-cdylib-link-arg=-Wl,-install_name,@rpath/libscraps_ui_ffi.dylib");
    }
}
