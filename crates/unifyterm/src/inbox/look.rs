//! How an inbox is drawn: its colors and widths, a row of the list, a message as a bubble, a
//! button, the filters, the cards over it and the line at its foot. Each takes what it shows as
//! data and what a click does as a handler: the mail's view gives its own, and a plugin's is to.

use gpui::{App, ClickEvent, FontWeight, Hsla, SharedString, Window, div, img, prelude::*, px};

use crate::solid;
use crate::theme::{Rgb, Theme};

use super::body::{self, Body, Draw, Media, Open};
use super::keys::Mode;

/// The list: this share of the window, within these widths.
const LIST_SHARE: f32 = 0.26;
const LIST_NARROWEST: f32 = 240.;
const LIST_WIDEST: f32 = 340.;
/// A bubble grows to this share of the room beside a person's circle, and no wider than
/// `BUBBLE_WIDEST` (lines longer than that are hard to read); never narrower than `BUBBLE_NARROWEST`
/// unless the room itself is.
const BUBBLE_SHARE: f32 = 0.8;
const BUBBLE_WIDEST: f32 = 880.;
const BUBBLE_NARROWEST: f32 = 200.;
/// The list's border on the right, between it and the conversation.
const LIST_BORDER: f32 = 1.;
/// The widest a panel in place of the conversation (the form that adds a mailbox) is drawn.
const FORM_WIDEST: f32 = 640.;
/// The conversation's padding on each side, and a circle with the gap after it.
const STREAM_PADDING: f32 = 20.;
const CIRCLE_ROOM: f32 = 28. + 8.;
/// What a bubble takes from its width around its words: its padding and border.
pub(crate) const BUBBLE_INSIDE: f32 = 2. * 12. + 2.;
/// The size of a bubble's words, in pixels.
const BUBBLE_WORDS: f32 = 13.5;
/// A guess of a half-width character's width in a bubble's 13.5 px text, on the wide side of
/// every system's fonts: a line guessed to wrap is given the bubble's width, which is always safe;
/// one guessed not to, and wrapping after all, would be measured short.
const CELL_GUESS: f32 = 8.;
/// The colors a person's circle may have: red, green, yellow, blue, magenta, cyan of the theme.
const CIRCLES: [usize; 6] = [1, 2, 3, 4, 5, 6];
/// An overlay's share of the window, and the widest it is drawn: the keys, and the rest.
const CARD_SHARE: f32 = 0.92;
pub(crate) const HELP_WIDEST: f32 = 1100.;
pub(crate) const CARD_WIDEST: f32 = 720.;
/// A group of keys in the help: its width, a key's column and the gap after it.
const HELP_GROUP: f32 = 320.;
const HELP_KEY: f32 = 130.;
const HELP_GAP: f32 = 12.;
/// The longest a text file's preview reads.
const PREVIEW_CHARS: usize = 6000;

/// The widths that follow the window: the list, and the widest a bubble grows. Text that wraps
/// is given a definite width (GPUI measures text in a row on one line otherwise): this one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Widths {
    pub(crate) window: f32,
    pub(crate) list: f32,
    pub(crate) bubble: f32,
}

impl Widths {
    /// The widths before the window is first drawn: those of a window where the list is its widest.
    pub(crate) fn initial() -> Self {
        Self::of(LIST_WIDEST / LIST_SHARE)
    }

    pub(crate) fn of(window: f32) -> Self {
        let list = (window * LIST_SHARE).clamp(LIST_NARROWEST, LIST_WIDEST);
        let room = (window - list - 2. * STREAM_PADDING - CIRCLE_ROOM).max(BUBBLE_INSIDE * 2.);
        let bubble = (room * BUBBLE_SHARE).clamp(room.min(BUBBLE_NARROWEST), BUBBLE_WIDEST);
        Self { window, list, bubble }
    }

    /// The side's width: the list's, less the list's border on the right. Given as a number: one
    /// relative to the list (`w_full`) would be taken while the frame is measured, before the list
    /// has its width, and kept: narrow in one frame, wide in the next.
    pub(crate) fn side(self) -> f32 {
        self.list - LIST_BORDER
    }

    /// A panel's width in place of the conversation: the room beside the list (`beside`: its
    /// width, 0 when it is not there), less the padding, no wider than reads well.
    pub(crate) fn form(self, beside: f32) -> f32 {
        (self.window - beside - 2. * STREAM_PADDING).clamp(0., FORM_WIDEST)
    }

    /// Whether `text` wraps in a bubble this wide: by the guess, which errs on the side of wrapping.
    pub(crate) fn wraps(self, text: &str) -> bool {
        let inside = self.bubble - BUBBLE_INSIDE;
        text.lines().any(|line| {
            let cells = unicode_width::UnicodeWidthStr::width(line);
            f32::from(u16::try_from(cells).unwrap_or(u16::MAX)) * CELL_GUESS > inside
        })
    }
}

/// An overlay's width in a window `window` wide.
pub(crate) fn card_width(window: f32, widest: f32) -> f32 {
    (window * CARD_SHARE).min(widest).max(0.)
}

/// The inbox's colors, from the theme.
#[derive(Clone, Copy)]
pub(crate) struct Colors {
    pub(crate) ink: Hsla,
    pub(crate) muted: Hsla,
    pub(crate) rule: Hsla,
    pub(crate) edge: Hsla,
    pub(crate) panel: Hsla,
    pub(crate) well: Hsla,
    pub(crate) accent: Hsla,
    pub(crate) back: Hsla,
    pub(crate) blue: Hsla,
    pub(crate) blue_edge: Hsla,
    pub(crate) draft: Hsla,
    pub(crate) draft_back: Hsla,
    pub(crate) wrong: Hsla,
    pub(crate) waiting: Hsla,
    pub(crate) fine: Hsla,
}

impl Colors {
    pub(crate) fn of(theme: &Theme) -> Self {
        Self {
            ink: solid(theme.foreground),
            muted: solid(theme.muted()),
            rule: solid(theme.rule()),
            edge: solid(theme.edge()),
            panel: solid(theme.panel()),
            well: solid(theme.well()),
            accent: solid(theme.accent()),
            back: solid(theme.background),
            blue: solid(theme.background.toward(theme.ansi[4], 0.22)),
            blue_edge: solid(theme.rule().toward(theme.ansi[4], 0.45)),
            draft: solid(theme.ansi[5]),
            draft_back: solid(theme.background.toward(theme.ansi[5], 0.1)),
            wrong: solid(theme.ansi[1]),
            waiting: solid(theme.ansi[3]),
            fine: solid(theme.ansi[2]),
        }
    }
}

/// A time as the inbox shows it: the time of day for today, else the day too.
pub(crate) fn when(ms: i64) -> String {
    use chrono::{Datelike as _, Local, TimeZone as _};
    let Some(at) = Local.timestamp_millis_opt(ms).single() else { return String::new() };
    let now = Local::now();
    if at.date_naive() == now.date_naive() {
        at.format("%H:%M").to_string()
    } else if at.year() == now.year() {
        at.format("%m-%d %H:%M").to_string()
    } else {
        at.format("%Y-%m-%d").to_string()
    }
}

/// A person's circle color: the same person, the same color.
pub(crate) fn circle(theme: &Theme, who: &str) -> Rgb {
    let sum = who.bytes().fold(0usize, |sum, byte| sum.wrapping_mul(31).wrapping_add(usize::from(byte)));
    theme.ansi[CIRCLES[sum % CIRCLES.len()]]
}

/// The first letter of a name, for its circle.
pub(crate) fn initial(who: &str) -> SharedString {
    who.chars().find(|c| c.is_alphanumeric()).map_or_default(|c| c.to_uppercase().collect::<String>()).into()
}

/// A person's circle: the first letter of the name, in the name's color.
pub(crate) fn circle_of(theme: &Theme, who: &str, size: f32) -> gpui::Div {
    let color = circle(theme, who);
    div()
        .flex_none()
        .size(px(size))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(solid(theme.background.toward(color, 0.28)))
        .text_color(solid(color))
        .text_size(px(size * 0.42))
        .font_weight(FontWeight::SEMIBOLD)
        .child(initial(who))
}

/// A button that is the main thing to press, or one of the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Weight {
    Strong,
    Plain,
}

/// A button: `label`, doing `click`.
pub(crate) fn button(
    theme: &Theme,
    id: &'static str,
    label: &'static str,
    weight: Weight,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> gpui::Stateful<gpui::Div> {
    let strong = weight == Weight::Strong;
    let colors = Colors::of(theme);
    div()
        .id(id)
        .flex_none()
        .px_3()
        .py_1()
        .rounded(px(theme.button_rounding()))
        .border_1()
        .border_color(if strong { colors.accent } else { colors.rule })
        .bg(if strong { colors.accent } else { colors.panel })
        .text_color(if strong { colors.back } else { colors.ink })
        .text_size(px(12.))
        .font_weight(if strong { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
        .cursor_pointer()
        .hover(move |button| button.border_color(colors.edge))
        .on_click(click)
        .child(label)
}

/// One filter: its name, how many it keeps (none shown for the first, which keeps all), whether
/// it is the one in use.
#[derive(Debug, Clone)]
pub(crate) struct Filter {
    pub(crate) label: SharedString,
    pub(crate) count: Option<usize>,
    pub(crate) on: bool,
}

/// The filters in a row as wide as the list (a width of its own would follow how the frame was
/// measured: narrow in one, wide in the next), each doing `click` with its place when pressed.
pub(crate) fn filters(
    theme: &Theme,
    filters: &[Filter],
    click: impl Fn(usize) -> Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>,
) -> gpui::Div {
    let colors = Colors::of(theme);
    div().flex_none().w_full().flex().gap(px(2.)).px_2().py(px(5.)).border_b_1().border_color(colors.rule).children(
        filters.iter().enumerate().map(|(at, filter)| {
            let on = filter.on;
            div()
                .id(("shown", at))
                .flex_1()
                .flex()
                .justify_center()
                .gap(px(3.))
                .py(px(3.))
                .rounded(px(theme.button_rounding()))
                .when(on, |pill| pill.bg(colors.well))
                .text_size(px(11.5))
                .text_color(if on { colors.ink } else { colors.muted })
                .when(on, |pill| pill.font_weight(FontWeight::SEMIBOLD))
                .cursor_pointer()
                .on_click(click(at))
                .child(filter.label.clone())
                .children(filter.count.map(|count| {
                    div().text_size(px(10.)).text_color(colors.accent).child(SharedString::from(count.to_string()))
                }))
        }),
    )
}

/// Words in the middle of an empty conversation, muted: long ones wrap inside its edges. The words
/// are a block as wide as the conversation, centered in it: as an item of a row they would be
/// sized to their narrowest, a letter a line.
pub(crate) fn centered(colors: &Colors, words: impl Into<SharedString>) -> gpui::Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .justify_center()
        .px_4()
        .text_color(colors.muted)
        .child(div().w_full().text_center().child(words.into()))
}

/// The filters as joined chips in a strip, each as wide as its name and its count: a narrow
/// window wraps them onto another line and never cuts one. Each does `click` with its place.
pub(crate) fn filter_chips(
    theme: &Theme,
    filters: &[Filter],
    click: impl Fn(usize) -> Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>,
) -> gpui::Div {
    let colors = Colors::of(theme);
    div()
        .flex()
        .flex_wrap()
        .min_w_0()
        .gap(px(2.))
        .p(px(2.))
        .rounded(px(theme.button_rounding() + 2.))
        .border_1()
        .border_color(colors.rule)
        .children(filters.iter().enumerate().map(|(at, filter)| {
            let on = filter.on;
            div()
                .id(("chip", at))
                .flex()
                .flex_none()
                .items_baseline()
                .gap(px(4.))
                .px_2()
                .py(px(1.))
                .whitespace_nowrap()
                .rounded(px(theme.button_rounding()))
                .when(on, |chip| chip.bg(colors.well).font_weight(FontWeight::SEMIBOLD))
                .text_size(px(11.5))
                .text_color(if on { colors.ink } else { colors.muted })
                .cursor_pointer()
                .on_click(click(at))
                .child(filter.label.clone())
                .children(filter.count.map(|count| {
                    div().text_size(px(10.5)).text_color(colors.accent).child(SharedString::from(count.to_string()))
                }))
        }))
}

/// A row of the list: who or what, words in a color before the second line (the mailbox of a
/// mail when all are shown, a plugin's tags), the second line, a line under it in a color
/// (waiting, a draft).
#[derive(Debug, Clone)]
pub(crate) struct Row {
    /// What tells it from the others, for the element's id.
    pub(crate) key: usize,
    pub(crate) title: String,
    pub(crate) unread: bool,
    pub(crate) at_ms: i64,
    pub(crate) badges: Vec<(String, Hsla)>,
    pub(crate) line: String,
    pub(crate) tag: Option<(String, Hsla)>,
    /// It is the one shown in the conversation.
    pub(crate) chosen: bool,
}

/// A row of the list, doing `click` when pressed.
pub(crate) fn row(
    theme: &Theme,
    row: &Row,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> gpui::Stateful<gpui::Div> {
    let colors = Colors::of(theme);
    let chosen = row.chosen;
    let badges = row.badges.iter().map(|(text, color)| {
        div()
            .flex_none()
            .px(px(5.))
            .rounded(px(3.))
            .text_size(px(10.5))
            .text_color(*color)
            .bg(color.opacity(0.16))
            .child(SharedString::from(text.clone()))
    });
    div()
        .id(("thread", row.key))
        .flex()
        .gap_3()
        .px_2()
        .py_2()
        .rounded(px(theme.rounding))
        .when(chosen, |line| line.bg(solid(theme.selection)))
        .when(!chosen, |line| line.hover(move |line| line.bg(colors.well)))
        .cursor_pointer()
        .on_click(click)
        .child(circle_of(theme, &row.title, 32.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(row_head(theme, row))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .text_size(px(12.))
                        .text_color(colors.muted)
                        .children(badges)
                        .child(div().min_w_0().truncate().child(SharedString::from(row.line.clone()))),
                )
                .children(row.tag.as_ref().map(|(text, color)| {
                    div().text_size(px(11.)).text_color(*color).child(SharedString::from(text.clone()))
                })),
        )
}

/// A row's first line: who, a dot when unread, when.
fn row_head(theme: &Theme, row: &Row) -> gpui::Div {
    let colors = Colors::of(theme);
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .font_weight(if row.unread { FontWeight::BOLD } else { FontWeight::SEMIBOLD })
                .child(SharedString::from(row.title.clone())),
        )
        .when(row.unread, |line| line.child(div().size(px(7.)).rounded_full().bg(colors.accent)))
        .child(div().text_size(px(11.)).text_color(colors.muted).child(SharedString::from(when(row.at_ms))))
}

/// A message as a bubble: theirs on the left, the person's own on the right.
#[derive(Debug, Clone)]
pub(crate) struct Bubble {
    /// What tells it from the others, for the elements' ids.
    pub(crate) key: usize,
    pub(crate) mine: bool,
    /// Who wrote it, as the circle and the head show it.
    pub(crate) author: String,
    pub(crate) at_ms: i64,
    /// Its words, with what it quotes (and how many lines that is).
    pub(crate) body: std::rc::Rc<Body>,
    /// Whether the quoted part shows.
    pub(crate) open: bool,
    /// Its files: name and size in bytes.
    pub(crate) files: Vec<(String, u64)>,
}

/// How a bubble is marked: the keys of [3] are on it; words of it selected in VISUAL.
#[derive(Debug, Clone, Default)]
pub(crate) struct Marks {
    pub(crate) cursor: bool,
    pub(crate) selected: Option<std::ops::Range<usize>>,
}

/// A message as a bubble, `toggle` showing or hiding its quoted lines; `media` gives its images.
pub(crate) fn bubble(
    theme: &Theme,
    widths: Widths,
    message: &Bubble,
    marks: &Marks,
    toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    media: &Media<'_>,
) -> gpui::AnyElement {
    let colors = Colors::of(theme);
    let page = super::page::Look::of(theme, BUBBLE_WORDS);
    let widest = widths.bubble;
    let flat = message.body.shown(if message.open { Open::Yes } else { Open::No });
    // Blocks (a table, code, an image) take the bubble's width; plain words only when they wrap.
    let wraps = !body::plain(flat) || widths.wraps(&flat.text);
    let mut bubble =
        div()
            .max_w(px(widest))
            .when(wraps, |bubble| bubble.w(px(widest)))
            .px_3()
            .py_2()
            .rounded(px(theme.panel_rounding() + 4.))
            .border_1()
            .border_color(if marks.cursor {
                colors.accent
            } else if message.mine {
                colors.blue_edge
            } else {
                colors.rule
            })
            .bg(if message.mine { colors.blue } else { colors.panel })
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .flex()
                    .gap_2()
                    .text_size(px(11.5))
                    .text_color(colors.muted)
                    .when(message.mine, gpui::Styled::justify_end)
                    .child(div().font_weight(FontWeight::SEMIBOLD).text_color(colors.ink).child(SharedString::from(
                        if message.mine { "You".to_owned() } else { message.author.clone() },
                    )))
                    .child(SharedString::from(when(message.at_ms))),
            )
            .child(
                div()
                    .text_size(px(BUBBLE_WORDS))
                    // Words that wrap are given the width they wrap at: measured and drawn alike.
                    .when(wraps, |text| text.w(px(widest - BUBBLE_INSIDE)))
                    // With a Markdown theme, on a sheet of its page.
                    .child(page.sheet(div()).child(body::draw(
                        flat,
                        &Draw {
                            theme,
                            media,
                            key: message.key,
                            selected: marks.selected.clone(),
                            widest: widest - BUBBLE_INSIDE - page.sheet_margins(),
                            size: BUBBLE_WORDS,
                        },
                    ))),
            );
    if message.body.quoted > 0 {
        let label = if message.open {
            "hide the quoted mail".to_owned()
        } else {
            format!("show the {} quoted lines", message.body.quoted)
        };
        bubble = bubble.child(
            div()
                .id(("quote", message.key))
                .text_size(px(11.5))
                .text_color(colors.muted)
                .underline()
                .cursor_pointer()
                .on_click(toggle)
                .child(SharedString::from(label)),
        );
    }
    if !message.files.is_empty() {
        bubble = bubble.child(div().flex().flex_wrap().gap_1().children(message.files.iter().map(|(name, bytes)| {
            div()
                .px_2()
                .py(px(2.))
                .rounded(px(theme.button_rounding()))
                .border_1()
                .border_color(colors.rule)
                .bg(colors.back)
                .text_size(px(11.5))
                .child(SharedString::from(format!("📎 {name} · {} KB", bytes.div_ceil(1024))))
        })));
    }
    let who = if message.mine { "you" } else { message.author.as_str() };
    div()
        .flex()
        .gap_2()
        .when(message.mine, gpui::Styled::flex_row_reverse)
        .child(circle_of(theme, who, 28.))
        .child(bubble)
        .into_any_element()
}

/// A group of keys in the help: its title, and each key with what it does.
pub(crate) type Group = (SharedString, Vec<(SharedString, SharedString)>);

/// What a card over the inbox shows.
pub(crate) enum Card<'a> {
    /// The keys, in groups: a title, and each key with what it does.
    Help(&'a [Group]),
    Confirm(&'a str),
    /// The files of a message (name, size in bytes), the one the keys are on, and a word on them.
    Files {
        files: &'a [(String, u64)],
        cursor: usize,
        said: &'a str,
    },
    Preview {
        name: &'a str,
        path: &'a std::path::Path,
        /// A picture's size in pixels, when it is one whose size is read.
        size: Option<(u32, u32)>,
    },
}

/// How far a line of the keys' card scrolls.
const CARD_LINE: f32 = 40.;

/// The card scrolled by `lines` (down, more than 0), within its top and its end.
pub(crate) fn scroll_card(scroll: &gpui::ScrollHandle, lines: i32) {
    let offset = scroll.offset();
    let most = scroll.max_offset().height;
    #[expect(clippy::cast_precision_loss, clippy::as_conversions, reason = "a line or two")]
    let by = px(CARD_LINE * lines as f32);
    // Offsets go below nought as the card scrolls down.
    let y = (offset.y - by).clamp(-most, px(0.));
    scroll.set_offset(gpui::point(offset.x, y));
}

/// A card over the inbox, the inbox dimmed under it; `scroll` keeps the file chosen in sight.
pub(crate) fn card(theme: &Theme, window: f32, shown: &Card<'_>, scroll: &gpui::ScrollHandle) -> gpui::AnyElement {
    let colors = Colors::of(theme);
    // A definite width (GPUI measures words that wrap on one line otherwise): the window's share, up
    // to a width that reads well; the keys take more.
    let widest = if matches!(shown, Card::Help(_)) { HELP_WIDEST } else { CARD_WIDEST };
    let card = div()
        .id("overlay-card")
        .w(px(card_width(window, widest)))
        .max_h(gpui::relative(0.88))
        .overflow_y_scroll()
        .track_scroll(scroll)
        .p_4()
        .rounded(px(theme.panel_rounding() + 2.))
        .border_1()
        .border_color(colors.edge)
        .bg(colors.panel)
        .flex()
        .flex_col()
        .gap_2();
    let card = match shown {
        Card::Help(groups) => {
            card.child(div().font_weight(FontWeight::SEMIBOLD).child("All keys")).child(help(theme, groups))
        }
        Card::Confirm(text) => card
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Sure?"))
            .child(div().child(SharedString::from((*text).to_owned())))
            .child(div().text_size(px(12.)).text_color(colors.muted).child("y: yes · any other key: no")),
        Card::Files { files, cursor, said } => card
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Files"))
            .children(files.iter().enumerate().map(|(at, (name, bytes))| {
                div()
                    .flex()
                    .justify_between()
                    .gap_6()
                    .px_2()
                    .py(px(3.))
                    .rounded(px(theme.button_rounding()))
                    .when(at == *cursor, |row| row.bg(solid(theme.selection)))
                    .child(SharedString::from(name.clone()))
                    .child(
                        div()
                            .text_color(colors.muted)
                            .child(SharedString::from(format!("{} KB", bytes.div_ceil(1024)))),
                    )
            }))
            .child(div().text_size(px(12.)).text_color(colors.muted).child(SharedString::from((*said).to_owned()))),
        Card::Preview { name, path, size } => card
            .child(div().font_weight(FontWeight::SEMIBOLD).child(SharedString::from((*name).to_owned())))
            .child(preview(path, *size, colors.ink)),
    };
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .occlude()
        .flex()
        .items_center()
        .justify_center()
        .bg(gpui::black().opacity(0.45))
        .child(card)
        .into_any_element()
}

/// The keys, in groups side by side.
fn help(theme: &Theme, groups: &[Group]) -> gpui::Div {
    let colors = Colors::of(theme);
    let cyan = solid(theme.ansi[6]);
    div().flex().flex_wrap().gap_x_8().gap_y_3().text_size(px(12.5)).children(groups.iter().map(|(title, keys)| {
        div()
            .flex()
            .flex_col()
            .w(px(HELP_GROUP))
            .child(div().text_color(colors.accent).font_weight(FontWeight::SEMIBOLD).child(title.clone()))
            .children(keys.iter().map(|(key, what)| {
                div()
                    .flex()
                    .gap(px(HELP_GAP))
                    .child(div().w(px(HELP_KEY)).flex_none().text_color(cyan).child(key.clone()))
                    .child(div().w(px(HELP_GROUP - HELP_KEY - HELP_GAP)).text_color(colors.ink).child(what.clone()))
            }))
    }))
}

/// The widest and tallest a picture in a file's preview is drawn.
const PREVIEW_WIDEST: f32 = 760.;
const PREVIEW_TALLEST: f32 = 460.;

/// A file shown in the window: a picture as it is, text as text, anything else said.
fn preview(path: &std::path::Path, size: Option<(u32, u32)>, ink: Hsla) -> gpui::AnyElement {
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
    if matches!(extension.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg") {
        // Both sides given: `max_h` alone does not hold an image's height (see `pictures::fitted`).
        // A picture whose size is not read (an SVG, one that is broken) is left to GPUI.
        return match size {
            Some((width, height)) => {
                let (width, height) = crate::pictures::fitted(width, height, PREVIEW_WIDEST, PREVIEW_TALLEST);
                img(path.to_path_buf()).w(px(width)).h(px(height)).into_any_element()
            }
            None => img(path.to_path_buf()).max_w(px(PREVIEW_WIDEST)).max_h(px(PREVIEW_TALLEST)).into_any_element(),
        };
    }
    match std::fs::read(path) {
        Ok(bytes) if !bytes.contains(&0) => {
            let text: String = String::from_utf8_lossy(&bytes).chars().take(PREVIEW_CHARS).collect();
            div()
                .id("preview-text")
                .max_h(px(460.))
                .overflow_y_scroll()
                .text_size(px(12.5))
                .text_color(ink)
                .child(SharedString::from(text))
                .into_any_element()
        }
        Ok(_) => {
            div().child("This file cannot be shown here: Enter opens it with the system's program.").into_any_element()
        }
        Err(error) => div().child(SharedString::from(format!("{error}"))).into_any_element(),
    }
}

/// Where text is typed: told to the view (`keep`) as it is laid out, so an input method shows its
/// list there, and the view takes what is typed while it is drawn. Laid over the field it is in.
pub(crate) fn input_spot<V: gpui::EntityInputHandler>(
    view: gpui::Entity<V>,
    focus: gpui::FocusHandle,
    keep: fn(&mut V, gpui::Bounds<gpui::Pixels>),
) -> impl IntoElement {
    let painted = view.clone();
    gpui::canvas(
        move |bounds, _, cx| view.update(cx, |view, _| keep(view, bounds)),
        move |bounds, (), window, cx| {
            window.handle_input(&focus, gpui::ElementInputHandler::new(bounds, painted), cx);
        },
    )
    .absolute()
    .size_full()
}

/// The search at the foot, while it is typed (`typing`: what an input method composes) and while
/// it keeps the list to what it found; a caret while it is typed.
pub(crate) fn search_field(colors: &Colors, searching: Option<&str>, typing: Option<&str>) -> Option<gpui::Div> {
    let text = searching.filter(|text| typing.is_some() || !text.is_empty())?;
    let shown = SharedString::from(format!("/ {text}{}", typing.unwrap_or_default()));
    let field = div().relative().min_w(px(120.)).text_color(colors.ink);
    Some(if typing.is_some() { field.child(with_caret(shown, Some(colors.accent))) } else { field.child(shown) })
}

/// How many lines a field of what is written takes: one (To, a subject), or as many as the words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lines {
    One,
    Many,
}

/// One field of what is written: its label, the people in it as chips, the words, and while it is
/// typed (`typing`: what an input method composes) a caret; with no words, the hint.
pub(crate) struct Field<'a> {
    pub(crate) label: &'a str,
    pub(crate) chips: &'a [String],
    pub(crate) text: &'a str,
    pub(crate) hint: &'a str,
    pub(crate) typing: Option<&'a str>,
    pub(crate) lines: Lines,
}

/// A field of what is written, drawn; the one typed in has the accent's edge.
pub(crate) fn field(theme: &Theme, field: &Field<'_>) -> gpui::Div {
    let colors = Colors::of(theme);
    let composing = field.typing.unwrap_or_default();
    let empty = field.text.is_empty() && composing.is_empty();
    let shown: SharedString =
        if empty { field.hint.to_owned().into() } else { format!("{}{composing}", field.text).into() };
    let many = field.lines == Lines::Many;
    div()
        .relative()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_1()
        .px_2()
        .py(px(4.))
        .when(many, |row| row.min_h(px(52.)).max_h(px(180.)).items_start())
        .rounded(px(theme.panel_rounding() + 2.))
        .border_1()
        .border_color(if field.typing.is_some() { colors.accent } else { colors.edge })
        .bg(colors.panel)
        .text_size(px(13.5))
        .when(!field.label.is_empty(), |row| {
            row.child(
                div().w(px(56.)).flex_none().text_size(px(11.5)).text_color(colors.muted).child(field.label.to_owned()),
            )
        })
        .children(field.chips.iter().map(|chip| {
            div()
                .px_2()
                .rounded_full()
                .border_1()
                .border_color(colors.rule)
                .bg(colors.well)
                .text_size(px(12.))
                .child(SharedString::from(chip.clone()))
        }))
        .child(
            div()
                .when(many, gpui::Styled::w_full)
                .text_color(if empty { colors.muted } else { colors.ink })
                .child(with_caret(shown, field.typing.map(|_| colors.accent))),
        )
}

/// A draft waiting in the conversation, not sent: a dashed box with its words, who wrote it when
/// that is known, and the buttons for it under them.
pub(crate) fn draft(
    theme: &Theme,
    widths: Widths,
    by: Option<&str>,
    text: &str,
    buttons: Option<gpui::Div>,
) -> gpui::Div {
    let colors = Colors::of(theme);
    let said = by.map_or_else(|| "✎ draft".to_owned(), |by| format!("✎ draft by {by}"));
    div().flex().justify_end().child(
        div()
            // As wide as it grows: its words wrap, and the buttons go under them.
            .w(px(widths.bubble))
            .px_3()
            .py_2()
            .rounded(px(theme.panel_rounding() + 4.))
            .border_2()
            .border_dashed()
            .border_color(colors.draft)
            .bg(colors.draft_back)
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .gap_3()
                    .text_size(px(11.5))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors.draft)
                            .child(SharedString::from(said)),
                    )
                    .child(div().text_color(colors.muted).child("not sent")),
            )
            .child(div().text_size(px(13.5)).child(SharedString::from(text.to_owned())))
            .children(buttons),
    )
}

/// Text with a caret after it, in `caret`'s color; none, the text as it is. The caret is in the line
/// of the text: one apart would wrap to a line of its own after text that fills its row.
fn with_caret(text: SharedString, caret: Option<Hsla>) -> gpui::AnyElement {
    let Some(color) = caret else {
        return text.into_any_element();
    };
    let shown = format!("{text}\u{258f}");
    let caret = text.len()..shown.len();
    let marked = gpui::HighlightStyle { color: Some(color), ..gpui::HighlightStyle::default() };
    gpui::StyledText::new(shown).with_highlights(vec![(caret, marked)]).into_any_element()
}

/// The line at the foot: the mode, where the keys go, the search (`search`, when there is one),
/// and the keys there.
pub(crate) fn foot_line(
    theme: &Theme,
    mode: Mode,
    place: String,
    search: Option<gpui::Div>,
    hints: &[(SharedString, SharedString)],
) -> gpui::Div {
    let colors = Colors::of(theme);
    let (word, back) = match mode {
        Mode::Normal => ("NORMAL", solid(theme.ansi[4])),
        Mode::Insert => ("INSERT", solid(theme.ansi[2])),
        Mode::Visual => ("VISUAL", solid(theme.ansi[3])),
    };
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap_3()
        .px_3()
        .py(px(3.))
        .border_t_1()
        .border_color(colors.rule)
        .bg(crate::seen_through(theme.bar(), theme.opacity))
        .text_size(px(12.))
        .child(
            div()
                .px_2()
                .rounded(px(3.))
                .bg(back)
                .text_color(colors.back)
                .font_weight(FontWeight::BOLD)
                .text_size(px(11.))
                .child(word),
        )
        .child(div().text_color(colors.muted).child(SharedString::from(place)))
        .children(search)
        .child(div().flex().gap_3().overflow_hidden().children(hints.iter().map(|(key, what)| {
            div()
                .flex()
                .gap_1()
                .child(div().text_color(solid(theme.ansi[6])).font_weight(FontWeight::SEMIBOLD).child(key.clone()))
                .child(div().text_color(colors.muted).child(what.clone()))
        })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_widths_follow_the_window_within_their_bounds() {
        let full = Widths::of(1920.);
        assert!((full.list - LIST_WIDEST).abs() < 0.5, "a wide window: the widest list, {}", full.list);
        assert!((full.bubble - BUBBLE_WIDEST).abs() < 0.5, "and bubbles as wide as is readable, {}", full.bubble);
        let usual = Widths::of(1100.);
        assert!(usual.list > LIST_NARROWEST && usual.list < LIST_WIDEST);
        assert!(usual.bubble > 560., "more than the old fixed width when there is room: {}", usual.bubble);
        let narrow = Widths::of(640.);
        assert!((narrow.list - LIST_NARROWEST).abs() < 0.5);
        let room = 640. - narrow.list - 2. * STREAM_PADDING - CIRCLE_ROOM;
        assert!(narrow.bubble <= room, "a bubble never wider than its room: {} of {room}", narrow.bubble);
        let tiny = Widths::of(300.);
        assert!(tiny.bubble >= BUBBLE_INSIDE, "something to draw in: {}", tiny.bubble);
        // The form beside the list, or alone: full screen it stops at the widest that reads well.
        assert!((full.form(full.list) - FORM_WIDEST).abs() < 0.5);
        let small = Widths::of(800.);
        let beside = small.form(small.list);
        assert!((beside - (800. - small.list - 2. * STREAM_PADDING)).abs() < 0.5, "the room beside the list: {beside}");
        assert!(small.form(0.) > beside, "no list: more room");
        assert!((usual.form(usual.list) - FORM_WIDEST).abs() < 0.5, "no wider than reads well");
        assert!(tiny.form(tiny.list) >= 0., "never less than nothing");
        assert_eq!(
            Widths::initial(),
            Widths::of(LIST_WIDEST / LIST_SHARE),
            "before the first draw: the widest list's window"
        );
    }

    #[test]
    fn a_line_is_guessed_to_wrap_by_the_bubbles_width_and_errs_on_wrapping() {
        let usual = Widths::of(1100.);
        assert!(!usual.wraps("好，周四 10 点。"), "a short line fits");
        assert!(usual.wraps(&"可以接受，公告里写一句就行。".repeat(6)), "a long one wraps");
        let narrow = Widths::of(640.);
        let line = "0.8 的发布原来定在周五。市场那边希望周四上午就能发公告。";
        assert!(narrow.wraps(line) && !Widths::of(1920.).wraps(line), "the same line wraps when the window is narrow");
        assert_eq!(usual.wraps("short\nshort"), usual.wraps("short"), "each line on its own");
    }
    #[test]
    fn an_overlay_is_as_wide_as_the_window_allows_up_to_what_reads_well() {
        assert!((card_width(2560., CARD_WIDEST) - CARD_WIDEST).abs() < 0.01);
        assert!((card_width(2560., HELP_WIDEST) - HELP_WIDEST).abs() < 0.01, "the keys take more");
        assert!((card_width(600., CARD_WIDEST) - 600. * CARD_SHARE).abs() < 0.01, "a narrow window: its share");
        assert!(card_width(0., CARD_WIDEST) >= 0.);
        const { assert!(HELP_GROUP - HELP_KEY - HELP_GAP > 0., "room for what a key does") };
    }
}
