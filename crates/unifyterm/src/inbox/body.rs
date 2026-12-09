//! A message's words as a bubble draws them: read once into blocks (`unifyterm-rich`), kept while
//! the message is the same, and drawn from their flat form, so that what is selected and copied is
//! what is shown.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{BuildHasher as _, RandomState};
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    App, ClickEvent, FontStyle, FontWeight, HighlightStyle, InteractiveText, SharedString, StrikethroughStyle,
    StyledText, UnderlineStyle, Window, div, img, prelude::*, px,
};
use unifyterm_config::markdown::Design;
use unifyterm_rich::{Doc, Flat, Level, Line, LineKind, Links, Marks};

use crate::pictures::Picture;
use crate::solid;
use crate::theme::Theme;

use super::look::Colors;
use super::page::{Look, Parts, TOP_EDGE};

/// How many bodies a view keeps; past it, it reads them again.
const MOST_KEPT: usize = 256;
/// The most an image is drawn tall, in pixels.
const IMAGE_TALLEST: f32 = 480.;
/// A list's indent for each list it is in, and a quote's.
const INDENT: f32 = 14.;
/// Code's size in a block, in pixels.
const CODE_SIZE: f32 = 12.5;
/// The mark before an article page's third heading, in pixels.
const MARK: f32 = 6.;

/// A message's words: its own part, and with what it quotes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Body {
    pub(crate) shut: Flat,
    /// Its words with the quoted part; `None` when it quotes nothing.
    pub(crate) whole: Option<Flat>,
    /// How many lines it quotes (0: none).
    pub(crate) quoted: usize,
}

impl Body {
    /// From blocks: its own, and those it quotes. The quoted lines counted are those with words,
    /// as a text mail's are (blocks are an empty line apart).
    pub(crate) fn of(own: Doc, quoted: Doc) -> Self {
        let lines = quoted.shown().lines().filter(|line| !line.trim().is_empty()).count();
        let shut = own.flat(Links::Host);
        let whole = (!quoted.is_empty()).then(|| {
            let mut blocks = own.blocks;
            blocks.extend(quoted.blocks);
            Doc { blocks }.flat(Links::Host)
        });
        Self { shut, whole, quoted: lines }
    }

    /// The words shown: with the quoted part when it is open.
    pub(crate) fn shown(&self, open: Open) -> &Flat {
        match (open, &self.whole) {
            (Open::Yes, Some(whole)) => whole,
            _ => &self.shut,
        }
    }

    /// The images shown, by address, with whether each is a one-pixel one: those quoted only
    /// when the quoted part is open.
    pub(crate) fn images(&self, open: Open) -> impl Iterator<Item = &unifyterm_rich::Image> {
        self.shown(open).lines.iter().filter_map(|line| match &line.kind {
            LineKind::Image(image) => Some(image),
            _ => None,
        })
    }
}

/// Whether a message's quoted part shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Open {
    Yes,
    No,
}

/// Bodies by one hash of what each is made from, each with a second hash of it.
type Kept = HashMap<u64, (u64, Rc<Body>)>;

/// The bodies a view has read, by what they were read from.
#[derive(Debug, Default)]
pub(crate) struct Bodies {
    /// By a hash of what each is made from, with a second hash of it checked when found: two
    /// hashes of 64 bits with keys of their own, random for each view, so that two messages are
    /// not taken for one by chance, and no sender can make them so (a copy of what each is made
    /// from would be checked as surely, at the cost of keeping up to 8 MiB of HTML a mail again).
    kept: RefCell<Kept>,
    keys: (RandomState, RandomState),
    /// The formats not known that were told of (in the log), each once.
    told: RefCell<std::collections::BTreeSet<String>>,
}

impl Bodies {
    /// Whether `word` (a format not known) is met for the first time; from now it is not.
    pub(crate) fn first_time(&self, word: &str) -> bool {
        self.told.borrow_mut().insert(word.to_owned())
    }

    /// The body read from `parts` (all that it is made from), made by `make` if not kept.
    pub(crate) fn get(&self, parts: &[&str], make: impl FnOnce() -> Body) -> Rc<Body> {
        let (key, check) = (self.keys.0.hash_one(parts), self.keys.1.hash_one(parts));
        if let Some((kept_check, body)) = self.kept.borrow().get(&key)
            && *kept_check == check
        {
            return Rc::clone(body);
        }
        let body = Rc::new(make());
        let mut kept = self.kept.borrow_mut();
        if kept.len() >= MOST_KEPT {
            kept.clear();
        }
        kept.insert(key, (check, Rc::clone(&body)));
        body
    }
}
/// What a click does.
pub(crate) type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// What a view gives for drawing bodies: the font for code, and its images.
pub(crate) struct Media<'a> {
    /// The terminal's font, for code.
    pub(crate) mono: SharedString,
    pub(crate) picture: &'a dyn Fn(&str) -> Picture,
    /// What a click on an image not shown does: fetch it.
    pub(crate) fetch: &'a dyn Fn(String) -> OnClick,
}

/// What drawing a body needs besides it.
pub(crate) struct Draw<'a> {
    pub(crate) theme: &'a Theme,
    pub(crate) media: &'a Media<'a>,
    /// What tells this bubble from the others, for the elements' ids.
    pub(crate) key: usize,
    /// The words selected in VISUAL: a range of the flat text.
    pub(crate) selected: Option<Range<usize>>,
    /// The width the blocks are drawn in, in pixels: an image is no wider.
    pub(crate) widest: f32,
    /// The window's size for the words, in pixels; a Markdown theme's design may set them larger.
    pub(crate) size: f32,
}

impl Draw<'_> {
    /// How the body is set: on the Markdown theme's page, or in the terminal theme's colors.
    pub(crate) fn look(&self) -> Look {
        Look::of(self.theme, self.size)
    }

    /// The id of part `part` of line `line`, unique in the window's conversation.
    fn id(&self, line: usize, part: usize) -> gpui::ElementId {
        gpui::ElementId::named_usize(format!("body-{}-{line}", self.key), part)
    }
}

/// Whether `flat` is plain words: one paragraph, nothing marked, in no list or quote.
pub(crate) fn plain(flat: &Flat) -> bool {
    match flat.lines.as_slice() {
        [] => true,
        [line] => line.kind == LineKind::Para && line.spans.is_empty() && line.quote == 0 && line.list == 0,
        _ => false,
    }
}

/// A body's words drawn: plain words as they always were; blocks one under another.
pub(crate) fn draw(flat: &Flat, how: &Draw<'_>) -> gpui::AnyElement {
    if plain(flat) {
        return words(how.theme, &flat.text, how.selected.clone());
    }
    let parts = how.look().parts(how.theme);
    let mut column = div().flex().flex_col().gap(px(6.));
    let mut at = 0;
    while at < flat.lines.len() {
        let line = &flat.lines[at];
        let drawn = if let LineKind::Row { table, .. } = line.kind {
            let rows: Vec<&Line> = flat.lines[at..]
                .iter()
                .take_while(|row| matches!(row.kind, LineKind::Row { table: other, .. } if other == table))
                .collect();
            let first = at;
            at += rows.len();
            self::table(flat, &rows, first, how, parts)
        } else {
            at += 1;
            self::line(flat, line, at - 1, how, parts)
        };
        column = column.child(placed(line, drawn, parts));
    }
    column.into_any_element()
}

/// A line put in its lists and quotes.
fn placed(line: &Line, drawn: gpui::AnyElement, parts: Parts) -> gpui::AnyElement {
    let mut placed = div().child(drawn);
    if line.list > 0 {
        let lists = u16::try_from(line.list).unwrap_or(u16::MAX);
        placed = div().pl(px(INDENT * f32::from(lists - 1))).child(placed);
    }
    for _ in 0..line.quote {
        // On a page, a quote on its wash, its words softer.
        placed = div()
            .border_l_2()
            .border_color(parts.rule)
            .pl(px(INDENT - 4.))
            .when_some(parts.wash, |quote, wash| quote.bg(wash).text_color(parts.muted).py(px(2.)).pr_2())
            .child(placed);
    }
    placed.into_any_element()
}

fn line(flat: &Flat, line: &Line, number: usize, how: &Draw<'_>, parts: Parts) -> gpui::AnyElement {
    match &line.kind {
        LineKind::Para | LineKind::Item { .. } | LineKind::Row { .. } => {
            text(flat, line, line.range.clone(), how.id(number, 0), how)
        }
        LineKind::Heading(level) => {
            let look = how.look();
            let (size, weight) = look.heading(*level);
            let words = text(flat, line, line.range.clone(), how.id(number, 0), how);
            let heading = div().text_size(px(size)).font_weight(weight);
            // An article's page: a rule under the second heading, a mark in the accent before the third.
            match (look.design(), level) {
                (Some(Design::Blog), Level::Two) => {
                    heading.pb(px(4.)).border_b_1().border_color(parts.rule).child(words)
                }
                (Some(Design::Blog), Level::Three) => heading
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().flex_none().size(px(MARK)).bg(parts.link))
                    .child(words),
                _ => heading.child(words),
            }
            .into_any_element()
        }
        LineKind::Code { lang } if unifyterm_rich::is_diff(lang) => diff(flat, line, number, how, parts),
        LineKind::Code { lang } if unifyterm_rich::is_json(lang) => json(flat, line, number, how, parts),
        LineKind::Code { lang } => board(
            parts,
            div()
                .flex()
                .flex_col()
                .when(!lang.is_empty(), |code| {
                    code.child(div().text_size(px(11.)).text_color(parts.muted).child(SharedString::from(lang.clone())))
                })
                .child(div().font_family(how.media.mono.clone()).text_size(px(CODE_SIZE)).child(text(
                    flat,
                    line,
                    line.range.clone(),
                    how.id(number, 0),
                    how,
                ))),
        )
        .into_any_element(),
        LineKind::Rule => div().my_1().h(px(1.)).bg(parts.faint).into_any_element(),
        LineKind::Image(image) => picture(image, line, number, how, parts),
    }
}

/// A code block's board around `inside`: on a page in the article design, framed, and on dark
/// paper with the accent along its top.
fn board(parts: Parts, inside: gpui::Div) -> gpui::Div {
    let board = div().flex().flex_col().rounded(px(6.)).overflow_hidden().bg(parts.board);
    let board = match parts.frame {
        Some((color, width)) => board.border(px(width)).border_color(color),
        None => board,
    };
    board.when_some(parts.edge, |board, edge| board.child(div().h(px(TOP_EDGE)).bg(edge))).child(inside.px_2().py_1())
}

/// A diff (0.25): the old and new line numbers in a column at its left, added lines green, removed
/// ones red, hunk headers blue, file headers bold; its lines not wrapped, the block scrolled
/// sideways. Its words are the diff as it came, so what is copied is the diff.
fn diff(flat: &Flat, line: &Line, number: usize, how: &Draw<'_>, parts: Parts) -> gpui::AnyElement {
    let words = &flat.text[line.range.clone()];
    let lines = unifyterm_rich::diff_lines(words);
    let marks = diff_marks(words, &lines, how.theme, how.look());
    let widest = lines.iter().flat_map(|line| [line.old, line.new]).flatten().max();
    let gutter = widest.map(|widest| {
        let width = widest.to_string().len();
        let number = |at: Option<u64>| at.map_or_else(|| " ".repeat(width), |at| format!("{at:>width$}"));
        let column: Vec<String> =
            lines.iter().map(|line| format!("{} {}", number(line.old), number(line.new))).collect();
        div()
            .flex_none()
            .pr_2()
            .mr_2()
            .border_r_1()
            .border_color(parts.rule)
            .text_color(parts.muted)
            .child(SharedString::from(column.join("\n")))
    });
    let body = div().child(text_marked(flat, line, line.range.clone(), how.id(number, 0), how, marks));
    board(
        parts,
        div().flex().flex_col().child(div().text_size(px(11.)).text_color(parts.muted).child("diff")).child(
            div()
                .id(how.id(number, 1))
                .overflow_x_scroll()
                .flex()
                .whitespace_nowrap()
                .font_family(how.media.mono.clone())
                .text_size(px(CODE_SIZE))
                .children(gutter)
                .child(body),
        ),
    )
    .into_any_element()
}

/// How each line of a diff is marked, as ranges of its words.
fn diff_marks(
    words: &str,
    lines: &[unifyterm_rich::DiffLine],
    theme: &Theme,
    look: Look,
) -> Vec<(Range<usize>, HighlightStyle)> {
    use unifyterm_rich::DiffKind;
    let ansi = |index: usize| solid(look.readable(theme.ansi[index]));
    let tinted = |color: gpui::Hsla| HighlightStyle {
        color: Some(color),
        background_color: Some(color.opacity(0.12)),
        ..HighlightStyle::default()
    };
    let mut marks = Vec::new();
    let mut start = 0;
    for (text, line) in words.split('\n').zip(lines) {
        let range = start..start + text.len();
        start = range.end + 1;
        let style = match line.kind {
            DiffKind::Added => tinted(ansi(2)),
            DiffKind::Removed => tinted(ansi(1)),
            DiffKind::Hunk => HighlightStyle { color: Some(ansi(4)), ..HighlightStyle::default() },
            DiffKind::File => HighlightStyle { font_weight: Some(FontWeight::BOLD), ..HighlightStyle::default() },
            DiffKind::Same => continue,
        };
        if !range.is_empty() {
            marks.push((range, style));
        }
    }
    marks
}

/// JSON (0.38): keys blue, strings green, numbers yellow, `true` `false` `null` magenta, as `jq`
/// colors them; its lines not wrapped, the block scrolled sideways. Its words are the JSON as
/// shown, so what is copied is JSON.
fn json(flat: &Flat, line: &Line, number: usize, how: &Draw<'_>, parts: Parts) -> gpui::AnyElement {
    let marks = json_marks(&flat.text[line.range.clone()], how.theme, how.look());
    board(
        parts,
        div().flex().flex_col().child(div().text_size(px(11.)).text_color(parts.muted).child("json")).child(
            div()
                .id(how.id(number, 1))
                .overflow_x_scroll()
                .whitespace_nowrap()
                .font_family(how.media.mono.clone())
                .text_size(px(CODE_SIZE))
                .child(text_marked(flat, line, line.range.clone(), how.id(number, 0), how, marks)),
        ),
    )
    .into_any_element()
}

/// The colors of a JSON text's parts, as ranges of its words.
fn json_marks(words: &str, theme: &Theme, look: Look) -> Vec<(Range<usize>, HighlightStyle)> {
    use unifyterm_rich::JsonKind;
    unifyterm_rich::json_marks(words)
        .into_iter()
        .map(|(range, kind)| {
            let ansi = match kind {
                JsonKind::Key => 4,
                JsonKind::Text => 2,
                JsonKind::Number => 3,
                JsonKind::Word => 5,
            };
            (range, HighlightStyle { color: Some(solid(look.readable(theme.ansi[ansi]))), ..HighlightStyle::default() })
        })
        .collect()
}

/// A table: its rows, each cell an equal share of the width.
fn table(flat: &Flat, rows: &[&Line], number: usize, how: &Draw<'_>, parts: Parts) -> gpui::AnyElement {
    let mut grid = div().flex().flex_col().border_1().border_color(parts.rule).rounded(px(4.));
    for (row_at, row) in rows.iter().enumerate() {
        let LineKind::Row { head, cells, .. } = &row.kind else { continue };
        let mut drawn = div().flex().when(row_at > 0, |drawn| drawn.border_t_1().border_color(parts.rule));
        if *head {
            drawn = drawn.bg(parts.board).font_weight(FontWeight::SEMIBOLD);
        }
        for (cell_at, cell) in cells.iter().enumerate() {
            let words = &flat.text[cell.clone()];
            let number_like =
                words.trim().chars().next().is_some_and(|first| first.is_ascii_digit() || "$€¥£-+".contains(first))
                    && words.trim().chars().any(|c| c.is_ascii_digit());
            drawn = drawn.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .px_2()
                    .py(px(2.))
                    .when(cell_at > 0, |drawn| drawn.border_l_1().border_color(parts.rule))
                    .when(number_like && !*head, |drawn| drawn.flex().justify_end())
                    .child(text(flat, row, cell.clone(), how.id(number + row_at, cell_at), how)),
            );
        }
        grid = grid.child(drawn);
    }
    grid.into_any_element()
}

/// An image: shown when it is had, else a line saying what it is, clicked to fetch it.
fn picture(
    image: &unifyterm_rich::Image,
    line: &Line,
    number: usize,
    how: &Draw<'_>,
    parts: Parts,
) -> gpui::AnyElement {
    let host = url::Url::parse(&image.src).ok().and_then(|url| url.host_str().map(str::to_owned)).unwrap_or_default();
    let what = match (image.pixel, image.alt.is_empty()) {
        (true, _) => "tracking image".to_owned(),
        (false, true) => "image".to_owned(),
        (false, false) => format!("image: {}", image.alt),
    };
    let (said, clicks) = match (how.media.picture)(&image.src) {
        Picture::Ready(got) => {
            // The width left beside the lists' and quotes' indents (see `placed`).
            let indents = u16::try_from(line.list.saturating_sub(1) + line.quote).unwrap_or(u16::MAX);
            let widest = how.widest - INDENT * f32::from(indents);
            let (width, height) = crate::pictures::fitted(got.width, got.height, widest, IMAGE_TALLEST);
            return img(got.image).w(px(width)).h(px(height)).into_any_element();
        }
        Picture::Wait => (format!("{what} · {host} · click to load"), true),
        Picture::Loading => (format!("{what} · {host} · loading…"), false),
        Picture::Failed(why) => (format!("{what} · {host} · not loaded: {why} · click to try again"), true),
    };
    let line = div()
        .id(how.id(number, 0))
        .px_2()
        .py_1()
        .rounded(px(6.))
        .border_1()
        .border_dashed()
        .border_color(parts.rule)
        .text_size(px(12.))
        .text_color(if image.pixel { Colors::of(how.theme).wrong } else { parts.muted })
        .child(SharedString::from(said));
    if clicks {
        line.cursor_pointer().on_click((how.media.fetch)(image.src.clone())).into_any_element()
    } else {
        line.into_any_element()
    }
}

/// The words of `range`, marked as their spans say, the selected part marked too; links open in
/// the system's browser.
fn text(flat: &Flat, line: &Line, range: Range<usize>, id: gpui::ElementId, how: &Draw<'_>) -> gpui::AnyElement {
    text_marked(flat, line, range, id, how, Vec::new())
}

/// As [`text`], with `more` marks besides the spans' (ranges of the words of `range`).
fn text_marked(
    flat: &Flat,
    line: &Line,
    range: Range<usize>,
    id: gpui::ElementId,
    how: &Draw<'_>,
    more: Vec<(Range<usize>, HighlightStyle)>,
) -> gpui::AnyElement {
    let words = SharedString::from(flat.text[range.clone()].to_owned());
    let spans = Flat::spans_in(line, &range);
    let parts = how.look().parts(how.theme);
    let mut marked: Vec<(Range<usize>, HighlightStyle)> =
        spans.iter().map(|span| (span.range.clone(), style(parts, span.marks))).collect();
    if !more.is_empty() {
        marked = gpui::combine_highlights(marked, more).collect();
    }
    let selected: Vec<(Range<usize>, HighlightStyle)> = how
        .selected
        .as_ref()
        .filter(|selected| selected.start < range.end && range.start < selected.end)
        .map_or_default(|selected| {
            let part = selected.start.max(range.start) - range.start..selected.end.min(range.end) - range.start;
            vec![(part, selection(how.theme))]
        });
    let styled = StyledText::new(words).with_highlights(gpui::combine_highlights(marked, selected).collect::<Vec<_>>());
    let links: Vec<(Range<usize>, String)> = spans
        .iter()
        .filter_map(|span| {
            span.link.and_then(|link| flat.links.get(link)).map(|href| (span.range.clone(), href.clone()))
        })
        .collect();
    if links.is_empty() {
        return styled.into_any_element();
    }
    let (ranges, hrefs): (Vec<_>, Vec<_>) = links.into_iter().unzip();
    InteractiveText::new(id, styled)
        .on_click(ranges, move |at, _, cx| {
            if let Some(href) = hrefs.get(at) {
                cx.open_url(href);
            }
        })
        .into_any_element()
}

/// How words marked so are drawn.
fn style(parts: Parts, marks: Marks) -> HighlightStyle {
    let mut style = HighlightStyle::default();
    if marks.contains(Marks::STRONG) {
        style.font_weight = Some(FontWeight::BOLD);
    }
    if marks.contains(Marks::EM) {
        style.font_style = Some(FontStyle::Italic);
    }
    if marks.contains(Marks::STRIKE) {
        style.strikethrough = Some(StrikethroughStyle { thickness: px(1.), color: None });
    }
    if marks.contains(Marks::CODE) {
        style.color = Some(parts.code.0);
        style.background_color = Some(parts.code.1);
    }
    if marks.contains(Marks::LINK) {
        style.color = Some(parts.link);
        style.underline = Some(UnderlineStyle { thickness: px(1.), color: None, wavy: false });
    }
    if marks.contains(Marks::QUIET) {
        style.color = Some(parts.muted);
        style.underline = None;
    }
    style
}

fn selection(theme: &Theme) -> HighlightStyle {
    HighlightStyle { background_color: Some(solid(theme.ansi[3]).opacity(0.45)), ..HighlightStyle::default() }
}

/// Plain words: the part selected in VISUAL, when there is one, marked.
pub(crate) fn words(theme: &Theme, words: &str, selected: Option<Range<usize>>) -> gpui::AnyElement {
    let text = SharedString::from(words.to_owned());
    match selected {
        Some(range) => StyledText::new(text).with_highlights(vec![(range, selection(theme))]).into_any_element(),
        None => text.into_any_element(),
    }
}

#[cfg(test)]
mod tests {
    use unifyterm_rich::{Format, Quotes, read};

    use super::*;

    #[test]
    fn a_diff_s_lines_are_marked_by_kind_as_ranges_of_its_words() {
        let theme = Theme::default();
        let words = "--- a/x\n+++ b/x\n@@ -1,2 +1,2 @@\n same\n-old\n+new\n\n+";
        let lines = unifyterm_rich::diff_lines(words);
        let follow = Look::of(&theme, 13.);
        let marks = diff_marks(words, &lines, &theme, follow);
        let marked: Vec<&str> = marks.iter().map(|(range, _)| &words[range.clone()]).collect();
        assert_eq!(
            marked,
            ["--- a/x", "+++ b/x", "@@ -1,2 +1,2 @@", "-old", "+new"],
            "same lines and empty ones unmarked"
        );
        assert_eq!(marks[3].1.color, Some(solid(theme.ansi[1])), "removed: red");
        assert_eq!(marks[4].1.color, Some(solid(theme.ansi[2])), "added: green");
        assert_eq!(marks[0].1.font_weight, Some(FontWeight::BOLD), "a file's header: bold");
        assert!(marks.windows(2).all(|pair| pair[0].0.end <= pair[1].0.start), "in order, none over another");
        // A diff from Markdown and one sent as a diff are drawn alike: a code block in the language diff.
        let sent = read(Format::Diff, words, None, Quotes::Keep).doc.flat(Links::Host);
        let fenced =
            read(Format::Markdown, &format!("```patch\n{words}\n```"), None, Quotes::Keep).doc.flat(Links::Host);
        for flat in [&sent, &fenced] {
            assert!(
                matches!(&flat.lines[0].kind, LineKind::Code { lang } if unifyterm_rich::is_diff(lang)),
                "{flat:?}"
            );
            assert_eq!(flat.text, words, "copied as it came");
        }
        assert_eq!(diff_marks("", &unifyterm_rich::diff_lines(""), &theme, follow), []);
    }

    #[test]
    fn plain_words_are_told_from_blocks() {
        assert!(plain(&Doc::text("one\n\ntwo").flat(Links::Host)), "plain text");
        assert!(plain(&Doc::default().flat(Links::Host)), "nothing");
        let html = |text| read(Format::Html, text, None, Quotes::Keep).doc.flat(Links::Host);
        assert!(plain(&html("<p>just words</p>")), "one paragraph of plain words");
        assert!(!plain(&html("<p><b>bold</b></p>")), "marked");
        assert!(!plain(&html("<p>a</p><p>b</p>")), "two");
        assert!(!plain(&html("<blockquote>q</blockquote>")), "in a quote");
    }

    #[test]
    fn a_body_shows_its_quoted_part_only_when_open() {
        let body = Body::of(Doc::text("mine"), Doc::text("theirs\nmore"));
        assert_eq!(body.shown(Open::No).text, "mine");
        assert_eq!(body.shown(Open::Yes).text, "mine\n\ntheirs\nmore", "as plain words were shown before");
        assert_eq!(body.quoted, 2);
        let alone = Body::of(Doc::text("mine"), Doc::default());
        assert_eq!(alone.shown(Open::Yes).text, "mine", "nothing quoted: the same either way");
        assert_eq!(alone.quoted, 0);
        let gaps = Body::of(Doc::text("mine"), Doc::text("one\n\ntwo"));
        assert_eq!(gaps.quoted, 2, "the lines with words");
    }

    #[test]
    fn a_quoted_image_is_shown_only_when_the_quote_is_open() {
        let html = |text| read(Format::Html, text, None, Quotes::Keep).doc;
        let body = Body::of(
            html(r#"<img src="https://e.com/mine.png" alt="mine">"#),
            html(r#"<img src="https://e.com/theirs.png" alt="theirs">"#),
        );
        let srcs = |open| body.images(open).map(|image| image.src.clone()).collect::<Vec<_>>();
        assert_eq!(srcs(Open::No), ["https://e.com/mine.png"]);
        assert_eq!(srcs(Open::Yes), ["https://e.com/mine.png", "https://e.com/theirs.png"]);
    }

    #[test]
    fn a_body_is_read_once_while_what_it_is_made_from_is_the_same() {
        let bodies = Bodies::default();
        let reads = std::cell::Cell::new(0);
        let make = || {
            reads.set(reads.get() + 1);
            Body::of(Doc::text("x"), Doc::default())
        };
        let first = bodies.get(&["1", "x"], make);
        let again = bodies.get(&["1", "x"], make);
        assert!(Rc::ptr_eq(&first, &again), "kept");
        bodies.get(&["1", "y"], make);
        assert_eq!(reads.get(), 2, "read again when it changed, not when it did not");
        for at in 0..MOST_KEPT {
            bodies.get(&[&at.to_string()], make);
        }
        assert!(bodies.kept.borrow().len() <= MOST_KEPT, "no more than the most kept");
        // Two that share the first hash (made so here) are told apart by the second.
        let key = bodies.keys.0.hash_one(["mine"].as_slice());
        let another = Rc::new(Body::of(Doc::text("another"), Doc::default()));
        bodies.kept.borrow_mut().insert(key, (bodies.keys.1.hash_one(["another"].as_slice()), another));
        let mine = bodies.get(&["mine"], || Body::of(Doc::text("mine"), Doc::default()));
        assert_eq!(mine.shut.text, "mine", "not the body that has the same first hash");
        assert!(Rc::ptr_eq(&bodies.kept.borrow()[&key].1, &mine), "put in its place");
    }
}
