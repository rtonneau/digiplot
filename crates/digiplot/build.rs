//! Compiles the Slint UI (`ui/app.slint`) into Rust, included by `slint::include_modules!()`,
//! and on Windows embeds the brand icon in `digiplot.exe`.

fn main() {
    slint_build::compile("ui/app.slint").expect("compile ui/app.slint");
    embed_exe_icon();
}

/// The icon of the executable (Explorer, taskbar, shortcuts). Windows targets only; the
/// `winresource` build-dependency is not even built elsewhere.
#[cfg(windows)]
fn embed_exe_icon() {
    const ICON: &str = "../../assets/brand/icon.ico";
    println!("cargo:rerun-if-changed={ICON}");
    // Cross-compiling from another host to Windows has no resource compiler here: skip the icon.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon(ICON);
    resource.compile().expect("embed assets/brand/icon.ico");
}

#[cfg(not(windows))]
fn embed_exe_icon() {}
