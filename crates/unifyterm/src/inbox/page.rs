//! A Markdown theme's page in the window (`markdown.theme`, [`unifyterm_config::markdown`]): the
//! paper a body is set on, its type, and the colors of its parts. Follow is the terminal theme's
//! colors on what is behind the words, as before; the parts' colors are then those the window
//! always drew them in.

use std::borrow::Cow;

use gpui::{App, Div, Font, FontFallbacks, FontFeatures, FontStyle, FontWeight, Hsla, Styled, px, relative};
use unifyterm_config::markdown::{Design, Face, Ground, Palette};
use unifyterm_rich::Level;

use crate::solid;
use crate::theme::{Rgb, Theme};

/// The serif a theme with [`Face::Serif`] sets its words in, built in (`third-party/newsreader`).
const SERIF: &str = "Newsreader";
const SERIF_FONTS: [&[u8]; 5] = [
    include_bytes!("../../../../third-party/newsreader/Newsreader-Regular.ttf"),
    include_bytes!("../../../../third-party/newsreader/Newsreader-Italic.ttf"),
    include_bytes!("../../../../third-party/newsreader/Newsreader-SemiBold.ttf"),
    include_bytes!("../../../../third-party/newsreader/Newsreader-Bold.ttf"),
    include_bytes!("../../../../third-party/newsreader/Newsreader-BoldItalic.ttf"),
];
/// Where the serif finds the letters Newsreader lacks (CJK above all): each system's Song faces,
/// best first; a name not installed is passed over, and past them the system's own fallback.
const SERIF_FALLBACKS: [&str; 7] = [
    "Noto Serif SC",
    "Noto Serif CJK SC",
    "Source Han Serif SC",
    "Source Han Serif CN",
    "Songti SC",
    "STSong",
    "SimSun",
];

/// Book's words a size up from the window's, its leading, and its headings as factors of its
/// words: closer steps than an article's, as a book sets them.
const BOOK_SCALE: f32 = 1.125;
const BOOK_LEADING: f32 = 1.78;
const BOOK_HEADINGS: [f32; 3] = [1.75, 1.32, 1.1];
/// An article's leading and headings.
const BLOG_LEADING: f32 = 1.85;
const BLOG_HEADINGS: [f32; 3] = [1.62, 1.46, 1.2];
/// The headings when the theme follows the terminal's, in pixels, as they always were.
const FOLLOW_HEADINGS: [f32; 3] = [19., 17., 15.];
/// A code board's frame on light paper and on dark, in pixels, and the accent's edge along a dark
/// board's top.
const FRAME_LIGHT: f32 = 4.;
const FRAME_DARK: f32 = 1.;
pub(crate) const TOP_EDGE: f32 = 2.;
/// A sheet's corners, and the paper beside and above the words, in pixels.
const SHEET_ROUNDING: f32 = 8.;
const SHEET_MARGIN: (f32, f32) = (14., 10.);
/// The least contrast with the paper a color of the terminal's (a diff's, JSON's) is given on a
/// page: WCAG AA for words.
const READABLE: f64 = 4.5;
/// How far each step moves such a color toward the ink.
const READABLE_STEP: f32 = 0.1;

/// Gives the window the serif, once, as it starts. Fonts that do not load are told in the log:
/// the serif's words are then in the system's fallback.
pub(crate) fn install(cx: &App) {
    let fonts = SERIF_FONTS.iter().map(|font| Cow::Borrowed(*font)).collect();
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        log::warn!("the Markdown themes' serif: {error:#}");
    }
}

/// How a body is set: on a theme's page, or as the terminal theme's colors (follow).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Look {
    /// The theme's page; `None`: follow.
    pub(crate) palette: Option<Palette>,
    /// The window's size for the words, in pixels, before a design's scale.
    pub(crate) size: f32,
}

/// The colors of a body's parts.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Parts {
    /// Softer words: a code block's language, a quote's words on a page.
    pub(crate) muted: Hsla,
    /// The line between parts.
    pub(crate) faint: Hsla,
    /// Hairlines: a table's, a quote's edge, the rule under the second heading.
    pub(crate) rule: Hsla,
    /// A code block's board, and a table's head.
    pub(crate) board: Hsla,
    /// The board's frame and how thick, on a page in the article design.
    pub(crate) frame: Option<(Hsla, f32)>,
    /// The accent along a dark board's top, on a page in the article design.
    pub(crate) edge: Option<Hsla>,
    /// Links, and the mark before the third heading.
    pub(crate) link: Hsla,
    /// Code in a line of words: its color and what is behind it.
    pub(crate) code: (Hsla, Hsla),
    /// Behind a quote, on a page.
    pub(crate) wash: Option<Hsla>,
}

impl Look {
    pub(crate) fn of(theme: &Theme, size: f32) -> Self {
        Self { palette: theme.markdown, size }
    }

    /// The design of the page; `None`: follow.
    pub(crate) fn design(&self) -> Option<Design> {
        self.palette.map(|palette| palette.design)
    }

    /// The words' size: Book's a size up.
    pub(crate) fn words(&self) -> f32 {
        match self.design() {
            Some(Design::Book) => self.size * BOOK_SCALE,
            Some(Design::Blog) | None => self.size,
        }
    }

    /// A heading's size, in pixels, and its weight: Book's quieter.
    pub(crate) fn heading(&self, level: Level) -> (f32, FontWeight) {
        let at = match level {
            Level::One => 0,
            Level::Two => 1,
            Level::Three => 2,
        };
        match self.design() {
            None => (FOLLOW_HEADINGS[at], FontWeight::BOLD),
            Some(Design::Book) => (self.words() * BOOK_HEADINGS[at], FontWeight::SEMIBOLD),
            Some(Design::Blog) => (self.words() * BLOG_HEADINGS[at], FontWeight::BOLD),
        }
    }

    /// `element` made the page: the paper behind it, the ink, the type and its leading. Follow
    /// leaves it as it is.
    pub(crate) fn paper<E: Styled>(&self, element: E) -> E {
        let Some(palette) = self.palette else { return element };
        let element = element
            .bg(solid(rgb(palette.background)))
            .text_color(solid(rgb(palette.foreground)))
            .text_size(px(self.words()))
            .line_height(relative(match palette.design {
                Design::Book => BOOK_LEADING,
                Design::Blog => BLOG_LEADING,
            }));
        match palette.face {
            Face::Serif => element.font(Font {
                family: SERIF.into(),
                features: FontFeatures::default(),
                fallbacks: Some(FontFallbacks::from_fonts(SERIF_FALLBACKS.map(str::to_owned).to_vec())),
                weight: FontWeight::NORMAL,
                style: FontStyle::Normal,
            }),
            Face::Sans => element,
        }
    }

    /// `element` as a sheet of the page: [`Self::paper`] with round corners and the paper's
    /// margin around the words. Follow leaves it as it is.
    pub(crate) fn sheet(&self, element: Div) -> Div {
        if self.palette.is_none() {
            return element;
        }
        self.paper(element).rounded(px(SHEET_ROUNDING)).px(px(SHEET_MARGIN.0)).py(px(SHEET_MARGIN.1))
    }

    /// How much narrower the words are on a sheet than the room it is given, in pixels.
    pub(crate) fn sheet_margins(&self) -> f32 {
        if self.palette.is_some() { 2. * SHEET_MARGIN.0 } else { 0. }
    }

    /// The colors of the parts: the page's, or those the window always drew them in.
    pub(crate) fn parts(&self, theme: &Theme) -> Parts {
        let Some(palette) = self.palette else {
            let (well, rule) = (solid(theme.well()), solid(theme.rule()));
            return Parts {
                muted: solid(theme.muted()),
                faint: rule,
                rule,
                board: well,
                frame: None,
                edge: None,
                link: solid(theme.ansi[4]),
                code: (solid(theme.ansi[6]), well),
                wash: None,
            };
        };
        let color = |value| solid(rgb(value));
        let article = palette.design == Design::Blog;
        let frame = match palette.ground {
            Ground::Light => FRAME_LIGHT,
            Ground::Dark => FRAME_DARK,
        };
        Parts {
            muted: color(palette.muted),
            faint: color(palette.faint),
            rule: color(palette.border),
            board: color(palette.code_surface),
            frame: article.then(|| (color(palette.code_frame), frame)),
            edge: (article && palette.ground == Ground::Dark).then(|| color(palette.link)),
            link: color(palette.link),
            code: (color(palette.foreground), color(palette.code_background)),
            wash: Some(color(palette.wash)),
        }
    }

    /// One of the terminal theme's colors (a diff's, JSON's), as it reads on the page: moved
    /// toward the ink until it stands out from the paper as words should. Follow: as it is.
    pub(crate) fn readable(&self, color: Rgb) -> Rgb {
        let Some(palette) = self.palette else { return color };
        let (paper, ink) = (rgb(palette.background), rgb(palette.foreground));
        let mut moved = color;
        let mut amount = 0.;
        while moved.contrast(paper) < READABLE && amount < 1. {
            amount += READABLE_STEP;
            moved = color.toward(ink, amount.min(1.));
        }
        moved
    }
}

fn rgb([red, green, blue]: [u8; 3]) -> Rgb {
    Rgb(red, green, blue)
}

#[cfg(test)]
mod tests {
    use unifyterm_config::markdown::MarkdownTheme;

    use super::*;

    fn look(theme: MarkdownTheme) -> Look {
        Look { palette: theme.palette(), size: 12. }
    }

    #[test]
    fn follow_is_as_before_and_a_page_is_set_as_its_design() {
        let theme = Theme::default();
        let follow = look(MarkdownTheme::Follow);
        assert_eq!(follow.heading(Level::One), (19., FontWeight::BOLD), "as the window always set them");
        assert_eq!(follow.words(), 12.);
        let parts = follow.parts(&theme);
        assert_eq!((parts.board, parts.link, parts.wash), (solid(theme.well()), solid(theme.ansi[4]), None));
        assert_eq!(follow.readable(theme.ansi[2]), theme.ansi[2], "follow: the terminal's colors as they are");
        let book = look(MarkdownTheme::Book);
        assert_eq!(book.words(), 13.5, "a size up");
        assert_eq!(book.heading(Level::Two), (13.5 * 1.32, FontWeight::SEMIBOLD));
        assert!(book.parts(&theme).frame.is_none(), "Book's code is flat");
        let night = look(MarkdownTheme::Night).parts(&theme);
        assert_eq!(night.frame.map(|frame| frame.1), Some(FRAME_DARK));
        assert!(night.edge.is_some(), "a dark board's accent edge");
        assert_eq!(look(MarkdownTheme::Github).parts(&theme).frame.map(|frame| frame.1), Some(FRAME_LIGHT));
        assert!(look(MarkdownTheme::Github).parts(&theme).edge.is_none());
    }

    #[test]
    fn the_terminal_s_colors_are_made_readable_on_a_page() {
        // The default terminal theme's colors are made for its dark background.
        let theme = Theme::default();
        for page in [MarkdownTheme::Book, MarkdownTheme::Github, MarkdownTheme::Sepia, MarkdownTheme::SolarizedDark] {
            let look = look(page);
            let paper = look.palette.map(|palette| rgb(palette.background)).expect("a page");
            for color in theme.ansi {
                let moved = look.readable(color);
                assert!(moved.contrast(paper) >= READABLE, "{page:?}: {color:?} became {moved:?}");
                if color.contrast(paper) >= READABLE {
                    assert_eq!(moved, color, "{page:?}: one that reads already is kept");
                }
            }
        }
    }
}
