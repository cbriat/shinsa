// On Windows, gives shinsa.exe its icon and name (File Explorer, taskbar).
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon/shinsa.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("assets/icon/shinsa.ico");
        r.set("ProductName", "Shinsa");
        r.set("FileDescription", "Shinsa");
        if let Err(e) = r.compile() {
            println!("cargo:warning=shinsa.exe gets no icon: {e}");
        }
    }
}
