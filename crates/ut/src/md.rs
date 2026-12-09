//! `ut md FILE`: markdown as styled text in the terminal, the way `glow`
//! and `mdcat` show it. Headings bold, emphasis and code in their styles,
//! lists and quotes indented, tables with ruled borders lined up by display
//! width (CJK takes two columns), links as terminal hyperlinks. Paragraphs
//! are wrapped to the width. Output that is no terminal gets no colors
//! (unless `--color=always`), but the same layout.
//!
//! With a Markdown theme (`markdown.theme`, or `--theme`) the headings, links,
//! code and quotes take its colors on the terminal's own background: those of
//! its member for a light or a dark terminal, as the terminal says (OSC 11).

use std::ffi::OsString;
use std::fmt::Write as _;
use std::io::{self, IsTerminal as _, Write as _};

use pulldown_cmark::{Alignment, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use unicode_width::UnicodeWidthStr as _;
use unifyterm_config::markdown::{Ground, MarkdownTheme, NAMES, Palette};

pub(crate) const USAGE: &str = "usage: ut md [--width COLUMNS] [--color=always|never|auto] [--theme NAME] [FILE]

  Shows markdown (FILE, or standard input) as styled text; a PDF's text as
  markdown (its pages as pictures: 'ut view FILE.pdf').
  --width   wrap at this many columns (default: the terminal's width, at most 100)
  --color   styles: always, never, or auto (only when the output is a terminal)
  --theme   the colors, this time: follow (the terminal's), book, book-dark, paper,
            paper-dark, github, newsprint, night, sepia, solarized-light,
            solarized-dark (default: the setting markdown.theme)";

const USAGE_ERROR: i32 = 2;
const TROUBLE: i32 = 1;
const DEFAULT_WIDTH: usize = 100;
/// The columns of a code block's board around its text: two on each side.
const CODE_MARGINS: usize = 4;

/// Whether styles are written, and in whose colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Color {
    /// In the terminal's colors (the theme follow).
    Styled,
    /// In a Markdown theme's colors, on the terminal's background.
    Inked(Inks),
    Plain,
}

/// The colors a Markdown theme gives the words, each `[red, green, blue]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Inks {
    /// Links, the first two headings, a quote's bar, a list's marks.
    accent: [u8; 3],
    /// A quote's words.
    muted: [u8; 3],
    /// A table's lines, the rule, a link's address.
    faint: [u8; 3],
    /// Behind code.
    code: [u8; 3],
}

impl Inks {
    pub(crate) fn of(palette: &Palette) -> Self {
        Self { accent: palette.link, muted: palette.muted, faint: palette.faint, code: palette.code_background }
    }
}

/// The SGR code of `color` for the words.
fn ink([red, green, blue]: [u8; 3]) -> String {
    format!("38;2;{red};{green};{blue}")
}

/// The SGR code of `color` behind the words.
fn behind([red, green, blue]: [u8; 3]) -> String {
    format!("48;2;{red};{green};{blue}")
}

/// `text` with the SGR `codes` on, and the styles reset after it.
fn sgr(codes: &str, text: &str) -> String {
    format!("\x1b[{codes}m{text}\x1b[0m")
}

/// A piece of inline text and the styles it has.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[expect(clippy::struct_excessive_bools, reason = "independent text styles, one SGR code each")]
struct Style {
    bold: bool,
    italic: bool,
    strike: bool,
    code: bool,
    underline: bool,
    /// In the accent: the first two headings, with a theme.
    accent: bool,
    /// In a quote: softer, with a theme.
    quote: bool,
    link: Option<String>,
}

impl Style {
    /// The SGR codes that turn this style on, with a theme's `inks` or in the terminal's colors.
    fn codes(&self, inks: Option<Inks>) -> String {
        let mut codes = Vec::new();
        if self.bold {
            codes.push("1".to_owned());
        }
        if self.italic {
            codes.push("3".to_owned());
        }
        if self.underline || self.link.is_some() {
            codes.push("4".to_owned());
        }
        if self.strike {
            codes.push("9".to_owned());
        }
        match inks {
            None if self.code => codes.push("36".to_owned()),
            None => {}
            Some(inks) => {
                if self.link.is_some() || self.accent {
                    codes.push(ink(inks.accent));
                } else if self.quote {
                    codes.push(ink(inks.muted));
                }
                if self.code {
                    codes.push(behind(inks.code));
                }
            }
        }
        if codes.is_empty() { String::new() } else { format!("\x1b[{}m", codes.join(";")) }
    }
}

/// What on the page is not words, drawn in a color of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    /// A table's lines, the rule, a link's address.
    Line,
    /// A quote's bar.
    Bar,
    /// A list's mark: a bullet, a number.
    Mark,
}

/// A word to lay out: its text, style, and whether a space comes before it.
#[derive(Debug, Clone)]
struct Word {
    text: String,
    style: Style,
    space_before: bool,
}

/// Which line of a block is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Line {
    First,
    Later,
}

/// How a block's lines begin: the first line's prefix, then the others'.
#[derive(Debug, Clone)]
struct Indent {
    first: String,
    rest: String,
}

/// The table being read: its alignments, rows of cells (each cell its text), the cell open.
#[derive(Debug, Default)]
struct Table {
    alignments: Vec<Alignment>,
    rows: Vec<Vec<String>>,
    head_rows: usize,
    cell: String,
}

/// Turns markdown events into text.
struct Writer {
    width: usize,
    color: Color,
    out: String,
    words: Vec<Word>,
    /// The style stack: one entry a style opened.
    styles: Vec<Style>,
    /// Prefixes of the blocks open (list items, quotes), outermost first.
    indents: Vec<Indent>,
    /// The list numbers open: `None` for a bulleted list.
    lists: Vec<Option<u64>>,
    heading: Option<HeadingLevel>,
    code_block: Option<String>,
    table: Option<Table>,
    /// A space is owed before the next word (text ended with one, or a soft break).
    space: bool,
}

/// How many columns `text` takes on screen. Its escape sequences (styles, links) take none: a
/// prefix and a word may be written with them.
fn width(text: &str) -> usize {
    let mut columns = 0;
    let mut rest = text;
    while let Some(at) = rest.find('\x1b') {
        columns += rest[..at].width();
        rest = after_escape(&rest[at..]);
    }
    columns + rest.width()
}

/// What follows the escape sequence `text` begins with: a CSI's ends at its final byte, an
/// OSC's at ST or BEL; a lone ESC is one byte.
fn after_escape(text: &str) -> &str {
    let bytes = text.as_bytes();
    let end = match bytes.get(1) {
        Some(b'[') => bytes.iter().skip(2).position(|byte| (0x40..=0x7e).contains(byte)).map(|at| at + 3),
        Some(b']') => (2..bytes.len()).find_map(|at| match bytes[at] {
            0x07 => Some(at + 1),
            0x1b if bytes.get(at + 1) == Some(&b'\\') => Some(at + 2),
            _ => None,
        }),
        _ => Some(1),
    };
    text.get(end.unwrap_or(bytes.len())..).unwrap_or_default()
}

impl Writer {
    fn style(&self) -> Style {
        self.styles.last().cloned().unwrap_or_default()
    }

    fn push_style(&mut self, change: impl FnOnce(&mut Style)) {
        let mut style = self.style();
        change(&mut style);
        self.styles.push(style);
    }

    /// A blank line between blocks (not at the top, not twice).
    fn gap(&mut self) {
        if !self.out.is_empty() && !self.out.ends_with("\n\n") {
            self.out.push('\n');
        }
    }

    /// The prefix of the next line: the first line of a block, or a later one.
    fn prefix(&mut self, which: Line) -> String {
        let mut prefix = String::new();
        let last = self.indents.len().saturating_sub(1);
        for (index, indent) in self.indents.iter_mut().enumerate() {
            if which == Line::First && index == last {
                prefix.push_str(&indent.first);
                // A bullet is written once: later lines line up under the text.
                indent.first.clone_from(&indent.rest);
            } else {
                prefix.push_str(&indent.rest);
            }
        }
        prefix
    }

    fn text(&mut self, text: &str) {
        if let Some(table) = self.table.as_mut() {
            table.cell.push_str(text);
            return;
        }
        if let Some(block) = self.code_block.as_mut() {
            block.push_str(text);
            return;
        }
        let style = self.style();
        let mut first = true;
        for piece in text.split(' ') {
            if !first {
                self.space = true;
            }
            first = false;
            if piece.is_empty() {
                continue;
            }
            self.words.push(Word { text: piece.to_owned(), style: style.clone(), space_before: self.space });
            self.space = false;
        }
    }

    /// Writes the words collected as wrapped lines, in this block's indent.
    fn flush(&mut self) {
        if self.words.is_empty() {
            return;
        }
        let words = std::mem::take(&mut self.words);
        let heading_style = self.heading.map(|level| Style {
            bold: true,
            underline: level == HeadingLevel::H1,
            accent: matches!(level, HeadingLevel::H1 | HeadingLevel::H2),
            ..Style::default()
        });
        let mut line = String::new();
        let mut used = 0;
        let mut prefix = self.prefix(Line::First);
        let total = self.width;
        let room = |prefix: &str| total.saturating_sub(width(prefix)).max(10);
        for word in words {
            let style = match &heading_style {
                Some(heading) => {
                    Style { bold: true, underline: heading.underline, accent: heading.accent, ..word.style.clone() }
                }
                None => word.style.clone(),
            };
            let gap = usize::from(word.space_before && used > 0);
            if used > 0 && used + gap + width(&word.text) > room(&prefix) {
                let _ = writeln!(self.out, "{prefix}{line}");
                line.clear();
                used = 0;
                prefix = self.prefix(Line::Later);
            }
            if used > 0 && word.space_before {
                line.push(' ');
                used += 1;
            }
            line.push_str(&self.styled(&word.text, &style));
            used += width(&word.text);
        }
        let _ = writeln!(self.out, "{prefix}{line}");
        self.space = false;
    }

    /// `text` in `style`, with the styles reset after it; a link as a terminal hyperlink.
    fn styled(&self, text: &str, style: &Style) -> String {
        let codes = match self.color {
            Color::Plain => return text.to_owned(),
            Color::Styled => style.codes(None),
            Color::Inked(inks) => style.codes(Some(inks)),
        };
        let body = if codes.is_empty() { text.to_owned() } else { format!("{codes}{text}\x1b[0m") };
        match &style.link {
            Some(url) => format!("\x1b]8;;{url}\x1b\\{body}\x1b]8;;\x1b\\"),
            None => body,
        }
    }

    /// `text` drawn as the part `part` of the page: dim in the terminal's colors (a mark as it is),
    /// in the accent or faint with a theme.
    fn part(&self, text: &str, part: Part) -> String {
        match (self.color, part) {
            (Color::Plain, _) | (Color::Styled, Part::Mark) => text.to_owned(),
            (Color::Styled, Part::Line | Part::Bar) => sgr("2", text),
            (Color::Inked(inks), Part::Line) => sgr(&ink(inks.faint), text),
            (Color::Inked(inks), Part::Bar | Part::Mark) => sgr(&ink(inks.accent), text),
        }
    }

    fn dim(&self, text: &str) -> String {
        self.part(text, Part::Line)
    }

    fn start(&mut self, tag: Tag<'_>) {
        match tag {
            Tag::Paragraph => self.gap(),
            Tag::Heading { level, .. } => {
                self.gap();
                self.heading = Some(level);
                let marks = "#".repeat(match level {
                    HeadingLevel::H1 => 1,
                    HeadingLevel::H2 => 2,
                    HeadingLevel::H3 => 3,
                    HeadingLevel::H4 => 4,
                    HeadingLevel::H5 => 5,
                    HeadingLevel::H6 => 6,
                });
                // Plain output keeps the heading's level visible.
                if self.color == Color::Plain {
                    self.words.push(Word { text: marks, style: Style::default(), space_before: false });
                    self.space = true;
                }
            }
            Tag::BlockQuote(_) => {
                self.gap();
                let bar = format!("{} ", self.part("│", Part::Bar));
                self.indents.push(Indent { first: bar.clone(), rest: bar });
                self.push_style(|style| style.quote = true);
            }
            Tag::CodeBlock(_) => {
                self.gap();
                self.code_block = Some(String::new());
            }
            Tag::List(start) => {
                if self.lists.is_empty() {
                    self.gap();
                }
                self.lists.push(start);
            }
            Tag::Item => {
                self.flush();
                let depth = self.lists.len();
                let marker = match self.lists.last_mut() {
                    Some(Some(number)) => {
                        let marker = format!("{number}.");
                        *number += 1;
                        marker
                    }
                    _ => if depth % 2 == 1 { "•" } else { "◦" }.to_owned(),
                };
                let pad = " ".repeat(width(&marker) + 1);
                self.indents.push(Indent { first: format!("{} ", self.part(&marker, Part::Mark)), rest: pad });
            }
            Tag::Emphasis => self.push_style(|style| style.italic = true),
            Tag::Strong => self.push_style(|style| style.bold = true),
            Tag::Strikethrough => self.push_style(|style| style.strike = true),
            Tag::Link { dest_url, .. } => {
                let url = dest_url.to_string();
                self.push_style(|style| style.link = Some(url));
            }
            Tag::Image { .. } => {
                self.push_style(|_| {});
                self.text("[image:");
                self.space = true;
            }
            Tag::Table(alignments) => {
                self.gap();
                self.table = Some(Table { alignments, ..Table::default() });
            }
            Tag::TableHead | Tag::TableRow => {
                if let Some(table) = self.table.as_mut() {
                    table.rows.push(Vec::new());
                }
            }
            Tag::TableCell => {
                if let Some(table) = self.table.as_mut() {
                    table.cell.clear();
                }
            }
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph => self.flush(),
            TagEnd::Heading(_) => {
                self.flush();
                self.heading = None;
            }
            TagEnd::BlockQuote(_) => {
                self.flush();
                self.indents.pop();
                self.styles.pop();
            }
            TagEnd::Item => {
                self.flush();
                self.indents.pop();
            }
            TagEnd::CodeBlock => {
                let block = self.code_block.take().unwrap_or_default();
                let lines: Vec<&str> = block.trim_end_matches('\n').lines().collect();
                // With a theme, a block on the theme's code color: its lines as wide as the widest,
                // but not past the width (a longer line is left as it is, not the others padded to it).
                let widest = lines.iter().map(|line| width(line)).max().unwrap_or(0);
                for line in lines {
                    let prefix = self.prefix(Line::Later);
                    let board = widest.min(self.width.saturating_sub(width(&prefix) + CODE_MARGINS));
                    let shown = match self.color {
                        Color::Inked(inks) => {
                            let padded = format!("  {line}{}  ", " ".repeat(board.saturating_sub(width(line))));
                            sgr(&behind(inks.code), &padded)
                        }
                        Color::Styled | Color::Plain => format!("  {}", self.dim(line)),
                    };
                    let _ = writeln!(self.out, "{prefix}{shown}");
                }
            }
            TagEnd::List(_) => {
                self.flush();
                self.lists.pop();
            }

            TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough => {
                self.styles.pop();
            }
            TagEnd::Link => {
                if let Some(url) = self.styles.pop().and_then(|style| style.link) {
                    // The address after the text too: not every terminal makes links clickable.
                    let shown = self.dim(&format!("({url})"));
                    self.words.push(Word { text: shown, style: Style::default(), space_before: true });
                }
            }
            TagEnd::Image => {
                self.styles.pop();
                self.text("]");
                if let Some(last) = self.words.last_mut() {
                    last.space_before = false;
                }
            }
            TagEnd::TableCell => {
                if let Some(table) = self.table.as_mut() {
                    let cell = std::mem::take(&mut table.cell).trim().to_owned();
                    if let Some(row) = table.rows.last_mut() {
                        row.push(cell);
                    }
                }
            }
            TagEnd::TableHead => {
                if let Some(table) = self.table.as_mut() {
                    table.head_rows = table.rows.len();
                }
            }
            TagEnd::Table => {
                if let Some(table) = self.table.take() {
                    self.write_table(&table);
                }
            }
            _ => {}
        }
    }

    /// A table with ruled borders, its columns as wide as their widest cell.
    fn write_table(&mut self, table: &Table) {
        let columns = table.rows.iter().map(Vec::len).max().unwrap_or(0);
        let widths: Vec<usize> = (0..columns)
            .map(|column| {
                table.rows.iter().filter_map(|row| row.get(column)).map(|cell| width(cell)).max().unwrap_or(0)
            })
            .collect();
        let rule = |left: &str, middle: &str, right: &str| {
            let parts: Vec<String> = widths.iter().map(|width| "─".repeat(width + 2)).collect();
            format!("{left}{}{right}", parts.join(middle))
        };
        let prefix = self.prefix(Line::Later);
        let _ = writeln!(self.out, "{prefix}{}", self.dim(&rule("┌", "┬", "┐")));
        for (index, row) in table.rows.iter().enumerate() {
            let mut line = self.dim("│");
            for (column, wide) in widths.iter().enumerate() {
                let cell = row.get(column).map_or("", String::as_str);
                let pad = wide - width(cell);
                let (before, after) = match table.alignments.get(column) {
                    Some(Alignment::Right) => (pad, 0),
                    Some(Alignment::Center) => (pad / 2, pad - pad / 2),
                    _ => (0, pad),
                };
                let text = if index < table.head_rows {
                    self.styled(cell, &Style { bold: true, ..Style::default() })
                } else {
                    cell.to_owned()
                };
                let _ = write!(line, " {}{text}{} {}", " ".repeat(before), " ".repeat(after), self.dim("│"));
            }
            let _ = writeln!(self.out, "{prefix}{line}");
            if index + 1 == table.head_rows {
                let _ = writeln!(self.out, "{prefix}{}", self.dim(&rule("├", "┼", "┤")));
            }
        }
        let _ = writeln!(self.out, "{prefix}{}", self.dim(&rule("└", "┴", "┘")));
    }
}

/// Whether an inline HTML tag is `<br>` (`<br/>`, `<BR />` ...).
fn is_line_break(tag: &str) -> bool {
    let name = tag.trim_start_matches('<').trim_end_matches('>').trim_end_matches('/').trim();
    name.eq_ignore_ascii_case("br")
}

/// `markdown` as text `columns` wide.
pub(crate) fn render(markdown: &str, columns: usize, color: Color) -> String {
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut writer = Writer {
        width: columns,
        color,
        out: String::new(),
        words: Vec::new(),
        styles: Vec::new(),
        indents: Vec::new(),
        lists: Vec::new(),
        heading: None,
        code_block: None,
        table: None,
        space: false,
    };
    for event in Parser::new_ext(markdown, options) {
        match event {
            Event::Start(tag) => writer.start(tag),
            Event::End(tag) => writer.end(tag),
            Event::Text(text) => writer.text(&text),
            Event::Code(code) => {
                let style = Style { code: true, ..writer.style() };
                if let Some(table) = writer.table.as_mut() {
                    table.cell.push_str(&code);
                } else {
                    writer.words.push(Word { text: code.to_string(), style, space_before: writer.space });
                    writer.space = false;
                }
            }
            Event::SoftBreak => writer.space = true,
            Event::HardBreak => writer.flush(),
            Event::Rule => {
                writer.flush();
                writer.gap();
                let rule = writer.dim(&"─".repeat(columns.min(60)));
                let _ = writeln!(writer.out, "{rule}");
            }
            Event::TaskListMarker(done) => {
                // The bullet becomes a box.
                if let Some(indent) = writer.indents.last_mut() {
                    if done { "☑ " } else { "☐ " }.clone_into(&mut indent.first);
                    "  ".clone_into(&mut indent.rest);
                }
            }
            Event::Html(html) => writer.text(html.trim()),
            // An inline tag is markup, not words: the words between `<sup>` and `</sup>` (as a
            // PDF's markdown writes footnote marks) are written, the tags are not (the arm
            // below); `<br>` breaks the line.
            Event::InlineHtml(tag) if is_line_break(&tag) => writer.flush(),
            _ => {}
        }
    }
    writer.flush();
    writer.out
}

pub(crate) fn main(args: &[OsString]) -> i32 {
    let mut words = args.iter().map(|arg| arg.to_string_lossy().into_owned());
    let (mut columns, mut color, mut file, mut theme) = (None, None, None, None);
    while let Some(word) = words.next() {
        match word.as_str() {
            "--help" | "-h" => {
                let _ = writeln!(io::stdout(), "{USAGE}");
                return 0;
            }
            "--width" => {
                match words.next().and_then(|value| value.parse::<usize>().ok()).filter(|value| *value >= 20) {
                    Some(width) => columns = Some(width),
                    None => return usage("--width is a number of columns, at least 20"),
                }
            }
            "--color=always" => color = Some(Color::Styled),
            "--color=never" => color = Some(Color::Plain),
            "--color=auto" => color = None,
            "--theme" => match words.next().as_deref().and_then(MarkdownTheme::parse) {
                Some(named) => theme = Some(named),
                None => return usage(&format!("--theme is one of: {}", NAMES.join(", "))),
            },
            other if other.starts_with("--") => return usage(&format!("unknown option '{other}'")),
            _ if file.is_none() => file = Some(word),
            _ => return usage(&format!("unexpected argument '{word}'")),
        }
    }
    let (name, read) = match &file {
        Some(file) if file != "-" => (file.as_str(), std::fs::read(file)),
        _ => {
            let mut bytes = Vec::new();
            ("standard input", io::Read::read_to_end(&mut io::stdin(), &mut bytes).map(|_| bytes))
        }
    };
    // A PDF's text comes as markdown (`src/pdf.rs`); anything else is markdown already.
    let text = read.map_err(|error| format!("{name}: {error}")).and_then(|bytes| {
        if crate::pdf::is_pdf(&bytes) {
            crate::pdf::markdown(&bytes).map_err(|problem| format!("{name}: {problem}"))
        } else {
            String::from_utf8(bytes).map_err(|_| format!("{name}: stream did not contain valid UTF-8"))
        }
    });
    let text = match text {
        Ok(text) => text,
        Err(problem) => {
            let _ = writeln!(io::stderr(), "ut md: {problem}");
            return TROUBLE;
        }
    };
    let terminal = io::stdout().is_terminal();
    let styles = color.unwrap_or(if terminal { Color::Styled } else { Color::Plain });
    let color = color_of(styles, || theme.unwrap_or_else(theme_set), ground);
    let columns = columns.unwrap_or_else(|| {
        let width = if terminal {
            terminal_size::terminal_size().map(|(terminal_size::Width(w), _)| usize::from(w))
        } else {
            None
        };
        width.unwrap_or(80).min(DEFAULT_WIDTH)
    });
    match io::stdout().lock().write_all(render(&text, columns, color).as_bytes()) {
        Err(error) if error.kind() != io::ErrorKind::BrokenPipe => {
            let _ = writeln!(io::stderr(), "ut md: {error}");
            TROUBLE
        }
        _ => 0,
    }
}

/// The Markdown theme the settings ask for (`markdown.theme`); follow when they cannot be read,
/// and that is said: the words are shown all the same.
fn theme_set() -> MarkdownTheme {
    let read = crate::setting::file_path(None).and_then(|file| unifyterm_config::Config::load(&file));
    match read {
        Ok(config) => config.markdown.theme,
        Err(error) => {
            let _ = writeln!(io::stderr(), "ut md: the settings: {error:#}; shown in the terminal's colors");
            MarkdownTheme::Follow
        }
    }
}

/// How the words are written, `styles` being whether they are styled (`--color`, or whether the
/// output is a terminal): styled, in the colors of the Markdown `theme`'s member for the
/// terminal's `ground`, each found only when needed (the settings read, the terminal asked);
/// the terminal's own colors for follow, and for a theme with no member for that ground.
fn color_of(styles: Color, theme: impl FnOnce() -> MarkdownTheme, ground: impl FnOnce() -> Ground) -> Color {
    match styles {
        Color::Styled => match theme() {
            MarkdownTheme::Follow => Color::Styled,
            theme => theme.on(ground()).map_or(Color::Styled, |palette| Color::Inked(Inks::of(&palette))),
        },
        other => other,
    }
}

/// Whether the terminal is light or dark, as it answers OSC 11 (UnifyTerm does, and most
/// terminals); dark when it does not answer, as most terminals are.
fn ground() -> Ground {
    match terminal_colorsaurus::theme_mode(terminal_colorsaurus::QueryOptions::default()) {
        Ok(terminal_colorsaurus::ThemeMode::Light) => Ground::Light,
        Ok(terminal_colorsaurus::ThemeMode::Dark) | Err(_) => Ground::Dark,
    }
}

fn usage(problem: &str) -> i32 {
    let _ = writeln!(io::stderr(), "ut md: {problem}\n{USAGE}");
    USAGE_ERROR
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_tags_are_markup_not_words() {
        let shown = render("Gal<sup>∗</sup>, H<sub>2</sub>O and <kbd>q</kbd>.\n", 60, Color::Plain);
        assert_eq!(shown, "Gal∗, H2O and q.\n");
        let broken = render("one<br>two<BR />three\n", 60, Color::Plain);
        assert_eq!(broken, "one\ntwo\nthree\n");
        for tag in ["<br>", "<br/>", "<BR />", "< br >"] {
            assert!(is_line_break(tag), "{tag}");
        }
        assert!(!is_line_break("<b>") && !is_line_break("<brx>"));
    }

    #[test]
    fn plain_output_keeps_the_layout() {
        let markdown = "# Title\n\nSome *words* and **more** with `code`, wrapped when the line is long enough to wrap.\n\n- one\n- two\n  - deeper\n\n1. first\n2. second\n\n> quoted\n\n```\nlet x = 1;\n```\n\n- [ ] todo\n- [x] done\n";
        let out = render(markdown, 30, Color::Plain);
        let expected = "# Title\n\nSome words and more with code,\nwrapped when the line is long\nenough to wrap.\n\n• one\n• two\n  ◦ deeper\n\n1. first\n2. second\n\n│ quoted\n\n  let x = 1;\n\n☐ todo\n☑ done\n";
        assert_eq!(out, expected, "\n{out}");
        assert!(out.lines().all(|line| width(line) <= 30));
    }

    #[test]
    fn tables_line_up_by_display_width() {
        let markdown = "| name | 数量 |\n|:-----|-----:|\n| 中文 | 3 |\n| ab | 12 |\n";
        let out = render(markdown, 80, Color::Plain);
        assert_eq!(
            out,
            "┌──────┬──────┐\n│ name │ 数量 │\n├──────┼──────┤\n│ 中文 │    3 │\n│ ab   │   12 │\n└──────┴──────┘\n",
            "\n{out}"
        );
        let widths: Vec<usize> = out.lines().map(width).collect();
        assert!(widths.iter().all(|w| *w == widths[0]), "every line as wide: {widths:?}");
    }

    #[test]
    fn styles_links_and_images() {
        let out = render("A [link](https://x.org) and **bold** ![logo](a.png)", 80, Color::Styled);
        assert!(out.contains("\x1b]8;;https://x.org\x1b\\\x1b[4mlink\x1b[0m\x1b]8;;\x1b\\"), "{out:?}");
        assert!(out.contains("(https://x.org)"));
        assert!(out.contains("\x1b[1mbold\x1b[0m"));
        assert!(out.contains("[image: logo]"), "{out:?}");
        let heading = render("# Big", 80, Color::Styled);
        assert_eq!(heading, "\x1b[1;4mBig\x1b[0m\n");
        assert_eq!(render("", 80, Color::Plain), "");
        assert_eq!(render("---", 20, Color::Plain), "────────────────────\n");
    }

    /// `text` without its escape sequences: what is seen.
    fn seen(text: &str) -> String {
        let mut shown = String::new();
        let mut rest = text;
        while let Some(at) = rest.find('\x1b') {
            shown.push_str(&rest[..at]);
            rest = after_escape(&rest[at..]);
        }
        shown.push_str(rest);
        shown
    }

    #[test]
    fn escape_sequences_take_no_columns() {
        assert_eq!(width("\x1b[2mab\x1b[0m"), 2, "a style");
        assert_eq!(width("\x1b[38;2;221;98;94m中文\x1b[0m"), 4, "a color of its own, around wide letters");
        assert_eq!(width("\x1b]8;;https://x.org\x1b\\link\x1b]8;;\x1b\\"), 4, "a link ended by ST");
        assert_eq!(width("\x1b]8;;https://x.org\x07link"), 4, "ended by BEL");
        assert_eq!((width("a\x1b"), width("a\x1b[12"), width("\x1b]8;;open")), (1, 1, 0), "cut short: to the end");
        assert_eq!(width("plain 中文"), 10, "no escape: as before");
        // A link's address is a word written dim: it wraps as it is seen, as in plain output.
        let long = "Read [the notes](https://example.org/a/long/address) before the next release of it.";
        let (plain, styled) = (render(long, 40, Color::Plain), render(long, 40, Color::Styled));
        assert_eq!(seen(&styled), plain, "styles change no line");
    }

    #[test]
    fn a_theme_colors_the_words_and_keeps_the_layout() {
        let inks = Inks::of(&MarkdownTheme::BookDark.palette().expect("a palette"));
        let markdown = "# Title\n\n## Part\n\n### Small\n\nSome `code` and a [link](https://x.org).\n\n- one\n- two\n\n> quoted words\n\n```\nfn main() {}\nlet x = 1;\n```\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n---\n";
        let inked = render(markdown, 40, Color::Inked(inks));
        assert_eq!(seen(&inked).lines().map(str::trim_end).collect::<Vec<_>>(), {
            let plain = render(markdown, 40, Color::Plain).replace("# Title", "Title");
            let plain = plain.replace("## Part", "Part").replace("### Small", "Small");
            plain.lines().map(str::trim_end).map(str::to_owned).collect::<Vec<_>>()
        });
        let accent = "38;2;221;98;94";
        assert!(inked.contains(&format!("\x1b[1;4;{accent}mTitle\x1b[0m")), "the first heading in the accent");
        assert!(inked.contains(&format!("\x1b[1;{accent}mPart\x1b[0m")), "the second too");
        assert!(inked.contains("\x1b[1mSmall\x1b[0m"), "the third only bold");
        assert!(inked.contains("\x1b[48;2;42;39;34mcode\x1b[0m"), "code on the theme's code color: {inked:?}");
        assert!(inked.contains(&format!("\x1b[4;{accent}mlink\x1b[0m")), "a link in the accent");
        assert!(inked.contains("\x1b[38;2;140;133;121m(https://x.org)\x1b[0m"), "its address faint");
        assert!(inked.contains(&format!("\x1b[{accent}m•\x1b[0m one")), "a list's marks in the accent");
        assert!(
            inked.contains(&format!("\x1b[{accent}m│\x1b[0m \x1b[38;2;179;171;158mquoted")),
            "a quote: bar, softer words"
        );
        assert!(inked.contains("\x1b[48;2;42;39;34m  fn main() {}  \x1b[0m"), "a block, its lines as wide");
        assert!(inked.contains("\x1b[48;2;42;39;34m  let x = 1;    \x1b[0m"));
        // A line wider than the width: the others are padded to the width, not to it.
        let long = render(&format!("```\n{}\nb\n```\n", "x".repeat(60)), 30, Color::Inked(inks));
        assert!(long.contains(&format!("\x1b[48;2;42;39;34m  b{}  \x1b[0m", " ".repeat(25))), "{long:?}");
        assert!(long.contains(&format!("\x1b[48;2;42;39;34m  {}  \x1b[0m", "x".repeat(60))), "left as it is");
        assert!(inked.contains("\x1b[38;2;140;133;121m┌───┬───┐\x1b[0m"), "a table's lines faint");
        // The colors chosen: the theme read and the terminal asked only when they matter.
        let book_dark = Color::Inked(inks);
        let never = || -> MarkdownTheme { panic!("not read") };
        let unasked = || -> Ground { panic!("not asked") };
        assert_eq!(color_of(Color::Plain, never, unasked), Color::Plain, "plain: nothing read, nothing asked");
        assert_eq!(color_of(Color::Styled, || MarkdownTheme::Follow, unasked), Color::Styled, "follow: not asked");
        assert_eq!(color_of(Color::Styled, || MarkdownTheme::Book, || Ground::Dark), book_dark, "book on dark");
        assert_eq!(color_of(Color::Styled, || MarkdownTheme::BookDark, || Ground::Dark), book_dark);
        let book = Inks::of(&MarkdownTheme::Book.palette().expect("a palette"));
        assert_eq!(color_of(Color::Styled, || MarkdownTheme::BookDark, || Ground::Light), Color::Inked(book));
        assert_eq!(color_of(Color::Styled, || MarkdownTheme::Sepia, || Ground::Dark), Color::Styled, "no dark sepia");
        // Follow is what ut md always wrote.
        let follow = render("Some `code`.\n\n> q\n\n- a\n", 40, Color::Styled);
        assert_eq!(follow, "Some \x1b[36mcode\x1b[0m.\n\n\x1b[2m│\x1b[0m q\n\n• a\n");
    }
}
