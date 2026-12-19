//! Motion in the window (`[effects]`): the cursor going to where it is
//! moved, a mark where it lands, a light at the window's edge when a command
//! ends, sparks as keys are typed, and a picture behind the text that moves.
//!
//! The settings file and a theme file have the same table, put together as
//! `[prompt]` is: the settings' own over the theme's over UnifyTerm's
//! defaults ([`EffectsConfig::over`], then [`EffectsConfig::resolved`]).
//! `enabled` is the settings file's alone: `false` turns every effect off.
//!
//! UnifyTerm's defaults move little: the cursor goes to its new cell and
//! fades in and out, and the edge lights up when a command ends. A theme
//! that moves more says so in its file.

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

use crate::prompt::Layer;

/// What moves behind the text.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Background {
    /// Nothing: the theme's background color.
    #[default]
    None,
    /// Three bands of light that drift and change their width.
    Aurora,
    /// Stars in three layers that drift at three speeds, and now and then a falling one.
    Space,
    /// Embers that rise from the bottom and sway.
    Ember,
}

/// What is drawn where the cursor lands after it jumps.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Vfx {
    #[default]
    None,
    /// Two rings that spread from the cursor.
    Ripple,
    /// One ring that spreads fast and thins out.
    Sonicboom,
    /// Specks along the way, which drift and fade.
    Pixiedust,
    /// A beam from where the cursor was, and specks thrown to its sides.
    Railgun,
    /// A thick beam from where the cursor was, and specks left on the way.
    Torpedo,
    /// The cursor's outline, growing as it fades.
    Wireframe,
}

/// How the cursor blinks.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Blink {
    /// It does not: always shown.
    Off,
    /// It fades out and in, and stays shown a while after each key and once typing has stopped long.
    #[default]
    Fade,
}

/// The table `[effects]`, as a file gives it: what is left out comes from the layer under.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
#[serde(default, deny_unknown_fields)]
pub struct EffectsConfig {
    /// The settings file's alone: `false` turns every effect off. Not set: on.
    pub enabled: Option<bool>,
    pub background: Option<Background>,
    /// The cursor goes to its new cell over a few frames, not at once.
    pub cursor_glide: Option<bool>,
    /// As it goes, a shape from where it was to where it goes, which shrinks.
    pub cursor_trail: Option<bool>,
    /// What is drawn where it lands after a jump of three cells or more.
    pub cursor_vfx: Option<Vfx>,
    /// A light around the cursor, in its color.
    pub cursor_glow: Option<bool>,
    pub cursor_blink: Option<Blink>,
    /// When a command ends, the window's edge lights up (green: it worked; red: it failed); a
    /// long one that ends in another tab marks that tab.
    pub command_flash: Option<bool>,
    /// A few sparks at the cursor for each key typed.
    pub typing_sparks: Option<bool>,
}

/// The effects in use: the layers put together, nothing left to choose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a switch of its own in the settings file, on or off whatever the others are"
)]
pub struct Effects {
    pub background: Background,
    pub cursor_glide: bool,
    pub cursor_trail: bool,
    pub cursor_vfx: Vfx,
    pub cursor_glow: bool,
    pub cursor_blink: Blink,
    pub command_flash: bool,
    pub typing_sparks: bool,
}

impl Effects {
    /// Nothing moves: with `enabled = false`, and when the system asks for less motion.
    pub const NONE: Self = Self {
        background: Background::None,
        cursor_glide: false,
        cursor_trail: false,
        cursor_vfx: Vfx::None,
        cursor_glow: false,
        cursor_blink: Blink::Off,
        command_flash: false,
        typing_sparks: false,
    };

    /// Whether anything moves at all.
    #[must_use]
    pub fn any(&self) -> bool {
        *self != Self::NONE
    }
}

impl Default for Effects {
    /// UnifyTerm's own, under every theme: the cursor glides and fades, a command's end lights the edge.
    fn default() -> Self {
        EffectsConfig::default().resolved()
    }
}

impl EffectsConfig {
    /// Every key the table has, as the file writes it. A theme file's key
    /// that is not one of these is passed over (see [`crate::themes::effects`]).
    pub const KEYS: [&'static str; 9] = [
        "enabled",
        "background",
        "cursor_glide",
        "cursor_trail",
        "cursor_vfx",
        "cursor_glow",
        "cursor_blink",
        "command_flash",
        "typing_sparks",
    ];

    /// What the table says may be said, in the file `layer` it is in.
    pub fn check(&self, layer: Layer) -> Result<()> {
        if layer == Layer::Theme && self.enabled.is_some() {
            bail!("effects.enabled is for the settings file: a theme does not turn the effects on or off");
        }
        Ok(())
    }

    /// This layer's values, with `under`'s where this one leaves one out.
    /// `enabled` is this layer's: only the settings file has it.
    #[must_use]
    pub fn over(self, under: &Self) -> Self {
        Self {
            enabled: self.enabled,
            background: self.background.or(under.background),
            cursor_glide: self.cursor_glide.or(under.cursor_glide),
            cursor_trail: self.cursor_trail.or(under.cursor_trail),
            cursor_vfx: self.cursor_vfx.or(under.cursor_vfx),
            cursor_glow: self.cursor_glow.or(under.cursor_glow),
            cursor_blink: self.cursor_blink.or(under.cursor_blink),
            command_flash: self.command_flash.or(under.command_flash),
            typing_sparks: self.typing_sparks.or(under.typing_sparks),
        }
    }

    /// The effects in use, with UnifyTerm's defaults for what no layer gave; none with `enabled = false`.
    #[must_use]
    pub fn resolved(&self) -> Effects {
        if self.enabled == Some(false) {
            return Effects::NONE;
        }
        Effects {
            background: self.background.unwrap_or_default(),
            cursor_glide: self.cursor_glide.unwrap_or(true),
            cursor_trail: self.cursor_trail.unwrap_or(false),
            cursor_vfx: self.cursor_vfx.unwrap_or_default(),
            cursor_glow: self.cursor_glow.unwrap_or(false),
            cursor_blink: self.cursor_blink.unwrap_or_default(),
            command_flash: self.command_flash.unwrap_or(true),
            typing_sparks: self.typing_sparks.unwrap_or(false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> EffectsConfig {
        toml::from_str(text).expect("an [effects] table")
    }

    #[test]
    fn the_defaults_move_little() {
        let effects = Effects::default();
        assert_eq!(effects.background, Background::None);
        assert!(effects.cursor_glide && effects.command_flash);
        assert_eq!(effects.cursor_blink, Blink::Fade);
        assert!(!effects.cursor_trail && !effects.cursor_glow && !effects.typing_sparks);
        assert_eq!(effects.cursor_vfx, Vfx::None);
        assert!(effects.any());
        assert!(!Effects::NONE.any());
    }

    #[test]
    fn the_settings_go_over_the_theme_and_enabled_false_stops_everything() {
        let theme = read("background = \"aurora\"\ncursor_trail = true\ncursor_vfx = \"ripple\"\ntyping_sparks = true");
        let settings = read("typing_sparks = false\ncursor_blink = \"off\"");
        let effects = settings.over(&theme).resolved();
        assert_eq!((effects.background, effects.cursor_vfx), (Background::Aurora, Vfx::Ripple), "the theme's");
        assert!(effects.cursor_trail, "the theme's");
        assert!(!effects.typing_sparks, "the settings' own");
        assert_eq!(effects.cursor_blink, Blink::Off, "the settings' own");
        assert!(effects.cursor_glide, "neither says: UnifyTerm's");
        let off = read("enabled = false").over(&theme).resolved();
        assert_eq!(off, Effects::NONE, "everything off, whatever the theme says");
        assert_eq!(read("enabled = true").over(&theme).resolved(), theme.resolved(), "true: as not set");
    }

    #[test]
    fn for_every_key_the_settings_go_over_the_theme_and_the_theme_over_the_defaults() {
        let theme = read(
            "background = \"aurora\"\ncursor_glide = false\ncursor_trail = true\ncursor_vfx = \"ripple\"\ncursor_glow = true\ncursor_blink = \"off\"\ncommand_flash = false\ntyping_sparks = true",
        );
        let settings = read(
            "background = \"ember\"\ncursor_glide = true\ncursor_trail = false\ncursor_vfx = \"torpedo\"\ncursor_glow = false\ncursor_blink = \"fade\"\ncommand_flash = true\ntyping_sparks = false",
        );
        assert_eq!(settings.clone().over(&theme), settings, "each of the settings' own");
        assert_eq!(EffectsConfig::default().over(&theme), theme, "each of the theme's, where the settings say nothing");
        let wanted = Effects {
            background: Background::Aurora,
            cursor_glide: false,
            cursor_trail: true,
            cursor_vfx: Vfx::Ripple,
            cursor_glow: true,
            cursor_blink: Blink::Off,
            command_flash: false,
            typing_sparks: true,
        };
        assert_eq!(theme.resolved(), wanted, "each of the theme's over UnifyTerm's defaults");
    }

    #[test]
    fn a_theme_does_not_turn_the_effects_off_and_a_wrong_value_is_an_error() {
        assert!(read("enabled = false").check(Layer::Theme).is_err());
        assert!(read("enabled = false").check(Layer::Settings).is_ok());
        assert!(read("background = \"ember\"").check(Layer::Theme).is_ok());
        assert!(toml::from_str::<EffectsConfig>("background = \"lava\"").is_err());
        assert!(toml::from_str::<EffectsConfig>("cursor_vfx = \"boom\"").is_err());
        assert!(toml::from_str::<EffectsConfig>("sparks = true").is_err(), "an unknown key in the settings file");
        let every: Vec<&str> = EffectsConfig::KEYS.to_vec();
        let written = toml::Value::try_from(read(
            "enabled = true\nbackground = \"space\"\ncursor_glide = true\ncursor_trail = true\ncursor_vfx = \"torpedo\"\ncursor_glow = true\ncursor_blink = \"fade\"\ncommand_flash = true\ntyping_sparks = true",
        ))
        .expect("TOML");
        let keys: Vec<&str> = written.as_table().expect("a table").keys().map(String::as_str).collect();
        let mut sorted = every.clone();
        sorted.sort_unstable();
        assert_eq!(keys, sorted, "KEYS names every key the table has");
    }
}
