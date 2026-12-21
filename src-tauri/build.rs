fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        // The RAR library asks for libpthread, which Android keeps inside libc, and needs the C++ runtime.
        let out = std::env::var("OUT_DIR").unwrap();
        std::fs::write(format!("{out}/libpthread.a"), "INPUT(-lc)").unwrap();
        println!("cargo:rustc-link-search=native={out}");
        println!("cargo:rustc-link-lib=c++_static");
        println!("cargo:rustc-link-lib=c++abi");
        // Newer phones load libraries in 16 KB pages.
        println!("cargo:rustc-link-arg-cdylib=-Wl,-z,max-page-size=16384");
    }
    tauri_build::build()
}
