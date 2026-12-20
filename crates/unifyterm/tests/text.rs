//! The window can draw text on this system. GPUI 0.3.0 keeps the text of macOS
//! (font-kit) and of Linux (wayland, x11) behind features, and without them
//! draws every window with no text at all, saying so only in the log:
//! UnifyTerm 0.42.0 to 0.44.0 had none on macOS and Linux. GPUI's stand-in for
//! a missing text system knows no font, so a text system that knows none fails.

fn main() {
    // The platform the window gets (gpui_platform::application), not a headless one.
    let platform = gpui_platform::current_platform(false);
    let fonts = platform.text_system().all_font_names();
    assert!(
        !fonts.is_empty(),
        "GPUI's text system here knows no font: it was built without this system's text \
         (crates/unifyterm/Cargo.toml, gpui_platform's features)"
    );
    println!("text: {} fonts", fonts.len());
}
