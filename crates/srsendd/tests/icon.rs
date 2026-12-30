//! srsendd.exe carries its icon.
#![cfg(windows)]

#[test]
fn the_program_has_its_icon() {
    let nightly = option_env!("SRSENDD_VERSION").is_some_and(|v| v.contains("-nightly"));
    let file = if nightly {
        "../../assets/brand/windows-nightly.ico"
    } else {
        "../../assets/brand/windows.ico"
    };
    let icon = std::fs::read(file).unwrap();
    let program = std::fs::read(env!("CARGO_BIN_EXE_srsendd")).unwrap();
    // The last picture of the icon is a PNG, which goes into the program as it is.
    let start = icon.windows(4).position(|w| w == b"\x89PNG").unwrap();
    let picture = &icon[start..];
    assert!(program.windows(picture.len()).any(|w| w == picture));
}
