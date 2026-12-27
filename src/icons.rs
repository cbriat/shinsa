//! The app icon chosen in Settings → General (the Ensō by default): the Dock
//! icon while Shinsa runs (macOS), the icon near the clock (Windows) and the
//! browser tab's icon. The app's own icon in Finder or Explorer stays the
//! Ensō: changing it would change the signed app. Made by scripts/make-icons.sh.

/// (name, label) of each choice; the first is the default.
pub const ICONS: &[(&str, &str)] = &[
    ("enso", "Ensō"),
    ("seal", "Seal 審"),
    ("papers", "Stack and seal"),
    ("reading", "Close reading"),
    ("journals", "Journal shelf"),
    ("pen", "Referee’s pen"),
];

/// The name kept for `chosen`, or the default for an unknown or empty one.
pub fn name(chosen: &str) -> &'static str {
    ICONS.iter().find(|(n, _)| *n == chosen).map(|(n, _)| *n).unwrap_or(ICONS[0].0)
}

pub fn known(chosen: &str) -> bool {
    chosen.is_empty() || ICONS.iter().any(|(n, _)| *n == chosen)
}

macro_rules! by_name {
    ($n:expr, $suffix:literal) => {
        match name($n) {
            "seal" => &include_bytes!(concat!("../assets/icon/choices/seal", $suffix))[..],
            "papers" => &include_bytes!(concat!("../assets/icon/choices/papers", $suffix))[..],
            "reading" => &include_bytes!(concat!("../assets/icon/choices/reading", $suffix))[..],
            "journals" => &include_bytes!(concat!("../assets/icon/choices/journals", $suffix))[..],
            "pen" => &include_bytes!(concat!("../assets/icon/choices/pen", $suffix))[..],
            _ => &include_bytes!(concat!("../assets/icon/choices/enso", $suffix))[..],
        }
    };
}

/// 512 px PNG (the macOS Dock icon).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn png(chosen: &str) -> &'static [u8] {
    by_name!(chosen, ".png")
}

/// 64 px PNG (the browser tab).
pub fn png_small(chosen: &str) -> &'static [u8] {
    by_name!(chosen, "-64.png")
}

/// 32×32 RGBA (Windows: the icon near the clock).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn rgba32(chosen: &str) -> &'static [u8] {
    by_name!(chosen, "-32.rgba")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_choices() {
        assert_eq!(name(""), "enso");
        assert_eq!(name("nope"), "enso");
        assert_eq!(name("seal"), "seal");
        assert!(known("") && known("pen") && !known("nope"));
        for (n, _) in ICONS {
            assert!(png(n).starts_with(b"\x89PNG") && png_small(n).starts_with(b"\x89PNG"), "{n}");
            assert_eq!(rgba32(n).len(), 32 * 32 * 4, "{n}");
        }
        assert_ne!(png("seal"), png("enso"));
    }
}
