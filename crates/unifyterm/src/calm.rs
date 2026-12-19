//! Whether the system asks programs to move less: Windows' "Animation
//! effects" off, macOS' "Reduce motion" on, GNOME's animations off. Then
//! UnifyTerm draws no effect at all (`[effects]`), whatever the settings and
//! the theme say. It is asked when the settings are read: at the start, and
//! whenever the settings file changes.

/// The system asks for less motion. Where it cannot be asked: no.
#[cfg(windows)]
pub(crate) fn asked() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW};

    let mut animated: i32 = 1;
    // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL to the place given, which lives through the call.
    let read = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut animated).cast(), 0) };
    read != 0 && animated == 0
}

/// The system asks for less motion. Where it cannot be asked: no.
#[cfg(target_os = "macos")]
pub(crate) fn asked() -> bool {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;

    let Some(class) = objc2::runtime::AnyClass::get(c"NSWorkspace") else { return false };
    // SAFETY: `sharedWorkspace` takes nothing and answers the one NSWorkspace, or nil before AppKit is loaded.
    let workspace: *mut AnyObject = unsafe { msg_send![class, sharedWorkspace] };
    if workspace.is_null() {
        return false;
    }
    // SAFETY: `workspace` is the NSWorkspace, not nil; the property takes nothing and answers a BOOL.
    unsafe { msg_send![workspace, accessibilityDisplayShouldReduceMotion] }
}

/// The system asks for less motion: GNOME's `enable-animations` is false. Where it cannot be asked: no.
#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) fn asked() -> bool {
    std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "enable-animations"])
        .stderr(std::process::Stdio::null())
        .output()
        .is_ok_and(|output| output.status.success() && String::from_utf8_lossy(&output.stdout).trim() == "false")
}

use unifyterm_config::effects::Effects;

/// What the system asks of the programs' motion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asks {
    LessMotion,
    Nothing,
}

/// The effects to draw: none when the system asks for less motion. The system is asked only
/// when something would move.
pub(crate) fn effects(wanted: Effects) -> Effects {
    if !wanted.any() {
        return wanted;
    }
    under(wanted, if asked() { Asks::LessMotion } else { Asks::Nothing })
}

/// `wanted`, under what the system asks.
fn under(wanted: Effects, asks: Asks) -> Effects {
    match asks {
        Asks::LessMotion => {
            log::info!("effects: the system asks for less motion: none are drawn");
            Effects::NONE
        }
        Asks::Nothing => wanted,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn less_motion_asked_for_stops_every_effect_and_otherwise_none_is_changed() {
        let moving = unifyterm_config::EffectsConfig {
            background: Some(unifyterm_config::effects::Background::Ember),
            typing_sparks: Some(true),
            ..unifyterm_config::EffectsConfig::default()
        }
        .resolved();
        assert_eq!(under(moving, Asks::LessMotion), Effects::NONE);
        assert_eq!(under(moving, Asks::Nothing), moving);
        assert_eq!(effects(Effects::NONE), Effects::NONE, "nothing moves: the system is not asked");
        // The machine's own answer: one of the two, and asking does not fail.
        assert!([Effects::NONE, moving].contains(&effects(moving)));
    }
}
