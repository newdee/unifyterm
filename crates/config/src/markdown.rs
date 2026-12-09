//! The Markdown theme (`markdown.theme`): how Markdown is set in the window (a message, a row's
//! details) and by `ut md`.
//!
//! `follow` is the terminal theme's colors, as it always was. The ten others are smep's pages
//! (the same author's Markdown editor), their colors as smep has them: each a [`Palette`] in one
//! of two designs ([`Design`]). The window sets the words on the theme's own paper; `ut md` keeps
//! the terminal's background and takes the colors of the theme's member for it
//! ([`MarkdownTheme::on`]): a light theme's colors are made for light paper.

use serde::{Deserialize, Serialize};

/// The themes, as the settings name them.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum MarkdownTheme {
    /// The terminal theme's colors.
    #[default]
    Follow,
    Book,
    BookDark,
    Paper,
    PaperDark,
    Github,
    Newsprint,
    Night,
    Sepia,
    SolarizedLight,
    SolarizedDark,
}

/// Every theme's name, in the order a list shows them: what `markdown.theme` may be.
pub const NAMES: [&str; 11] = [
    "follow",
    "book",
    "book-dark",
    "paper",
    "paper-dark",
    "github",
    "newsprint",
    "night",
    "sepia",
    "solarized-light",
    "solarized-dark",
];

/// Every theme, in the order of [`NAMES`].
const ALL: [MarkdownTheme; 11] = [
    MarkdownTheme::Follow,
    MarkdownTheme::Book,
    MarkdownTheme::BookDark,
    MarkdownTheme::Paper,
    MarkdownTheme::PaperDark,
    MarkdownTheme::Github,
    MarkdownTheme::Newsprint,
    MarkdownTheme::Night,
    MarkdownTheme::Sepia,
    MarkdownTheme::SolarizedLight,
    MarkdownTheme::SolarizedDark,
];

/// Whether paper is light or dark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    Light,
    Dark,
}

/// How a theme sets the words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Design {
    /// A printed book's page: a serif a size up, wide leading, quiet headings, flat code.
    Book,
    /// An article page: a rule under the second heading, code on a framed board.
    Blog,
}

/// The kind of letters a theme's words are in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    /// Newsreader, which UnifyTerm brings; CJK in the system's Song face.
    Serif,
    /// The window's own font.
    Sans,
}

/// A theme's colors, each `[red, green, blue]`, and how it sets the words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    /// The paper.
    pub background: [u8; 3],
    /// The ink.
    pub foreground: [u8; 3],
    /// Softer ink: quotes, a code block's language.
    pub muted: [u8; 3],
    /// Faint ink: the line between parts, a table's lines in the terminal.
    pub faint: [u8; 3],
    /// The accent: links, the mark before the third heading, the edge of a dark code board.
    pub link: [u8; 3],
    /// Behind a quote.
    pub wash: [u8; 3],
    /// Behind code in a line of words.
    pub code_background: [u8; 3],
    /// A code block's board.
    pub code_surface: [u8; 3],
    /// The frame around a code block's board.
    pub code_frame: [u8; 3],
    /// Hairlines: a table's rows, a quote's edge, the rule under the second heading.
    pub border: [u8; 3],
    pub face: Face,
    pub ground: Ground,
    pub design: Design,
}

const fn hex(value: u32) -> [u8; 3] {
    let [_, red, green, blue] = value.to_be_bytes();
    [red, green, blue]
}

impl MarkdownTheme {
    /// The theme called `name`.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        NAMES.iter().position(|named| *named == name).map(|at| ALL[at])
    }

    /// Its member for the other ground: book and book-dark, paper and paper-dark, github and
    /// night, the two solarized. Newsprint and sepia have none; nor has follow.
    #[must_use]
    fn other(self) -> Option<Self> {
        match self {
            Self::Book => Some(Self::BookDark),
            Self::BookDark => Some(Self::Book),
            Self::Paper => Some(Self::PaperDark),
            Self::PaperDark => Some(Self::Paper),
            Self::Github => Some(Self::Night),
            Self::Night => Some(Self::Github),
            Self::SolarizedLight => Some(Self::SolarizedDark),
            Self::SolarizedDark => Some(Self::SolarizedLight),
            Self::Follow | Self::Newsprint | Self::Sepia => None,
        }
    }

    /// The palette of the member of this theme made for `ground`: itself, or [`Self::other`];
    /// `None` for follow, and when the theme has no member for it (newsprint and sepia on dark).
    #[must_use]
    pub fn on(self, ground: Ground) -> Option<Palette> {
        let palette = self.palette()?;
        if palette.ground == ground {
            return Some(palette);
        }
        self.other().and_then(Self::palette)
    }

    /// Its colors and design; `None` for follow.
    #[must_use]
    #[expect(clippy::unreadable_literal, reason = "a color is read as #rrggbb, the way smep and theme files write it")]
    pub fn palette(self) -> Option<Palette> {
        let book = |ground, colors: [u32; 10]| page(colors, Face::Serif, ground, Design::Book);
        let blog = |face, ground, colors: [u32; 10]| page(colors, face, ground, Design::Blog);
        // In the order of the palette's fields: background, foreground, muted, faint, link, wash,
        // code background, code surface, code frame, border.
        Some(match self {
            Self::Follow => return None,
            Self::Book => book(
                Ground::Light,
                [0xf8f7f3, 0x26241f, 0x57534b, 0x8a867d, 0xc3423f, 0xf1eee8, 0xefece5, 0xf1eee8, 0xf1eee8, 0xe4e1da],
            ),
            Self::BookDark => book(
                Ground::Dark,
                [0x1e1c19, 0xe3ddd2, 0xb3ab9e, 0x8c8579, 0xdd625e, 0x26231f, 0x2a2722, 0x26231f, 0x26231f, 0x36322b],
            ),
            Self::Paper => blog(
                Face::Sans,
                Ground::Light,
                [0xf8f7f3, 0x1a1a18, 0x5d5b55, 0x97948c, 0xc3423f, 0xf1efeb, 0xf4f2ee, 0xfdfdfb, 0xcfccc4, 0xe4e1da],
            ),
            Self::PaperDark => blog(
                Face::Sans,
                Ground::Dark,
                [0x121212, 0xc1bfba, 0xa5a29a, 0x87837b, 0xdd625e, 0x171716, 0x191918, 0x171716, 0x2b2a28, 0x2b2a28],
            ),
            Self::Github => blog(
                Face::Sans,
                Ground::Light,
                [0xffffff, 0x1f2328, 0x59636e, 0x818b98, 0x0969da, 0xf6f8fa, 0xf6f8fa, 0xf6f8fa, 0xd1d9e0, 0xd1d9e0],
            ),
            Self::Newsprint => blog(
                Face::Serif,
                Ground::Light,
                [0xf3f2ee, 0x1f0909, 0x6a6560, 0x9a958f, 0x8b3a10, 0xebeae5, 0xe7e6e1, 0xf9f8f5, 0xc9c8c3, 0xc9c8c3],
            ),
            Self::Night => blog(
                Face::Sans,
                Ground::Dark,
                [0x363b40, 0xd9d9d9, 0x9aa0a6, 0x7d848b, 0x7fb2f0, 0x30353a, 0x2b2f33, 0x2e3236, 0x4b5259, 0x4b5259],
            ),
            Self::Sepia => blog(
                Face::Serif,
                Ground::Light,
                [0xf4ecd8, 0x5b4636, 0x8b7355, 0xa8916f, 0x9c5a1e, 0xede3cb, 0xeadfc3, 0xfaf4e6, 0xd0bf98, 0xd9c9a3],
            ),
            Self::SolarizedLight => blog(
                Face::Sans,
                Ground::Light,
                [0xfdf6e3, 0x586e75, 0x93a1a1, 0xa3aea9, 0x268bd2, 0xf5eedb, 0xeee8d5, 0xfffbf0, 0xd6cfb8, 0xd6cfb8],
            ),
            Self::SolarizedDark => blog(
                Face::Sans,
                Ground::Dark,
                [0x002b36, 0x93a1a1, 0x657b83, 0x586e75, 0x268bd2, 0x03313d, 0x073642, 0x01303b, 0x0f4a5a, 0x0f4a5a],
            ),
        })
    }
}

/// A palette of `colors`, in the order of its fields.
const fn page(colors: [u32; 10], face: Face, ground: Ground, design: Design) -> Palette {
    let [background, foreground, muted, faint, link, wash, code_background, code_surface, code_frame, border] = colors;
    Palette {
        background: hex(background),
        foreground: hex(foreground),
        muted: hex(muted),
        faint: hex(faint),
        link: hex(link),
        wash: hex(wash),
        code_background: hex(code_background),
        code_surface: hex(code_surface),
        code_frame: hex(code_frame),
        border: hex(border),
        face,
        ground,
        design,
    }
}

/// `[markdown]`.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(default, deny_unknown_fields)]
pub struct MarkdownConfig {
    pub theme: MarkdownTheme,
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Ground {
        /// The ground of a background `color`: dark when light words on it stand out more than
        /// dark ones (each theme's ground is checked against its paper with it).
        fn of(color: [u8; 3]) -> Self {
            let (white, black) = ([0xff; 3], [0; 3]);
            if crate::themes::contrast_of(color, white) > crate::themes::contrast_of(color, black) {
                Self::Dark
            } else {
                Self::Light
            }
        }
    }

    #[test]
    #[expect(clippy::unreadable_literal, reason = "a color is read as #rrggbb")]
    fn every_theme_has_its_name_and_a_palette_true_to_its_ground() {
        for (theme, name) in ALL.into_iter().zip(NAMES) {
            assert_eq!(MarkdownTheme::parse(name), Some(theme));
            let written = toml::to_string(&MarkdownConfig { theme }).expect("written");
            assert_eq!(written.trim(), format!("theme = \"{name}\""), "the settings' name is the serde name");
            let Some(palette) = theme.palette() else {
                assert_eq!(theme, MarkdownTheme::Follow, "only follow has no palette");
                continue;
            };
            assert_eq!(Ground::of(palette.background), palette.ground, "{name}: its ground is its paper's");
            // Every theme's words clear WCAG AA on its paper (4.5); its links at least 3, the
            // least for large text, as Solarized's own blue is.
            let reads = |ink| crate::themes::contrast_of(ink, palette.background);
            assert!(reads(palette.foreground) >= 4.5, "{name}: words {}", reads(palette.foreground));
            assert!(reads(palette.link) >= 3.0, "{name}: links {}", reads(palette.link));
        }
        assert_eq!(MarkdownTheme::parse("Book"), None, "names are as written");
        assert_eq!(MarkdownConfig::default().theme, MarkdownTheme::Follow, "nothing set: as before");
        assert_eq!(hex(0x0969da), [0x09, 0x69, 0xda]);
    }

    #[test]
    fn a_theme_on_a_ground_is_its_member_for_it() {
        let on = |theme: MarkdownTheme, ground| theme.on(ground).map(|palette| palette.background);
        let paper = |theme: MarkdownTheme| theme.palette().map(|palette| palette.background);
        assert_eq!(on(MarkdownTheme::Book, Ground::Dark), paper(MarkdownTheme::BookDark));
        assert_eq!(on(MarkdownTheme::Book, Ground::Light), paper(MarkdownTheme::Book));
        assert_eq!(on(MarkdownTheme::Night, Ground::Light), paper(MarkdownTheme::Github));
        assert_eq!(on(MarkdownTheme::SolarizedDark, Ground::Dark), paper(MarkdownTheme::SolarizedDark));
        assert_eq!(on(MarkdownTheme::Sepia, Ground::Dark), None, "no dark sepia: as follow");
        assert_eq!(on(MarkdownTheme::Newsprint, Ground::Light), paper(MarkdownTheme::Newsprint));
        assert_eq!(on(MarkdownTheme::Follow, Ground::Light), None);
        for theme in ALL {
            if let Some(other) = theme.other() {
                assert_eq!(other.other(), Some(theme), "{theme:?}: a pair both ways");
                let grounds = [theme, other].map(|one| one.palette().map(|palette| palette.ground));
                assert_ne!(grounds[0], grounds[1], "{theme:?}: one light, one dark");
            }
        }
        assert_eq!((Ground::of([0x17, 0x17, 0x16]), Ground::of([0xff; 3])), (Ground::Dark, Ground::Light));
    }
}
