//! Gives srsendd.exe its icon and its name. Does nothing on other systems.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=SRSENDD_VERSION");
    #[cfg(windows)]
    windows();
}

#[cfg(windows)]
fn windows() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let nightly = std::env::var("SRSENDD_VERSION").is_ok_and(|v| v.contains("-nightly"));
    let (icon, name) = if nightly {
        ("../../assets/brand/windows-nightly.ico", "srsendd Nightly")
    } else {
        ("../../assets/brand/windows.ico", "srsendd")
    };
    let mut resource = winresource::WindowsResource::new();
    resource.set("ProductName", name);
    resource.set("FileDescription", name);
    // The package on crates.io has no assets folder.
    if std::path::Path::new(icon).exists() {
        println!("cargo:rerun-if-changed={icon}");
        resource.set_icon(icon);
    }
    // srsendd works without an icon, so a missing resource compiler does not
    // stop the build. The test in tests/icon.rs sees when it is missing.
    if let Err(error) = resource.compile() {
        println!("cargo:warning=srsendd.exe gets no icon: {error}");
    }
}
