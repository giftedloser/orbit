// Embed the app icon and version info into orbit.exe (native Windows builds).
fn main() {
    println!("cargo:rerun-if-changed=../assets/icon/orbit.ico");
    #[cfg(windows)]
    {
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("../assets/icon/orbit.ico");
            res.set("ProductName", "Orbit");
            res.set("FileDescription", "Orbit terminal");
            if let Err(e) = res.compile() {
                println!("cargo:warning=could not embed icon: {e}");
            }
        }
    }
}
