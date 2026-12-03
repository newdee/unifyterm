//! A doc as the words shown: one string, with its lines and marked spans as ranges of it.
//!
//! Blocks are one empty line apart; a list's items and a table's rows are on lines one after the
//! other. An item begins with "• " or its number; a row's cells are " | " apart; a link is
//! followed by its host in brackets (unless its words name it); an image is "[image: words]".

use std::fmt::Write as _;
use std::ops::Range;

use url::Url;

use crate::{Block, Doc, Image, Inline, Level};

/// How links and images are written out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Links {
    /// A link's host after it, as shown to the person.
    Host,
    /// A link's whole address after it, and an image's: for an agent.
    Full,
}

/// How a span of words is marked; several at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Marks(u8);

impl Marks {
    pub const STRONG: Self = Self(1);
    pub const EM: Self = Self(1 << 1);
    pub const STRIKE: Self = Self(1 << 2);
    pub const CODE: Self = Self(1 << 3);
    pub const LINK: Self = Self(1 << 4);
    /// Said quietly: the host written after a link.
    pub const QUIET: Self = Self(1 << 5);

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// Words marked, or a link: a range of [`Flat::text`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub range: Range<usize>,
    pub marks: Marks,
    /// Which of [`Flat::links`] it opens.
    pub link: Option<usize>,
}

/// One line as drawn: a paragraph, a heading, an item, a code block, a row and so on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub kind: LineKind,
    /// How many quotes and lists it is in.
    pub quote: usize,
    pub list: usize,
    /// Its words: a range of [`Flat::text`].
    pub range: Range<usize>,
    pub spans: Vec<Span>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LineKind {
    Para,
    Heading(Level),
    /// An item's first line; `marker` is its "• " or number.
    Item {
        marker: Range<usize>,
    },
    Code {
        lang: String,
    },
    Rule,
    Image(Image),
    /// A table's row; rows of one table share `table`. `cells` are ranges of [`Flat::text`].
    Row {
        table: usize,
        head: bool,
        cells: Vec<Range<usize>>,
    },
}

/// A doc's words, lines and links.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Flat {
    pub text: String,
    pub lines: Vec<Line>,
    pub links: Vec<String>,
}

impl Flat {
    /// The spans of `line` inside `range`, as ranges of that part of the text.
    pub fn spans_in(line: &Line, range: &Range<usize>) -> Vec<Span> {
        line.spans
            .iter()
            .filter(|span| span.range.start < range.end && range.start < span.range.end)
            .map(|span| Span {
                range: span.range.start.max(range.start) - range.start..span.range.end.min(range.end) - range.start,
                marks: span.marks,
                link: span.link,
            })
            .collect()
    }
}

/// What comes before a line: a new line, or an empty one too.
#[derive(Debug, Clone, Copy)]
enum Gap {
    Line,
    Block,
}

impl Doc {
    /// The doc as words and lines, links written as `links` says.
    pub fn flat(&self, links: Links) -> Flat {
        let mut writer = Writer { flat: Flat::default(), links, tables: 0, quote: 0, list: 0 };
        writer.blocks(&self.blocks, Gap::Block);
        writer.flat
    }
}

struct Writer {
    flat: Flat,
    links: Links,
    tables: usize,
    quote: usize,
    list: usize,
}

impl Writer {
    /// Where a new line's words begin, after its gap.
    fn begin(&mut self, gap: Gap) -> usize {
        if !self.flat.lines.is_empty() {
            self.flat.text.push_str(match gap {
                Gap::Line => "\n",
                Gap::Block => "\n\n",
            });
        }
        self.flat.text.len()
    }

    fn end(&mut self, kind: LineKind, start: usize, spans: Vec<Span>) {
        let range = start..self.flat.text.len();
        self.flat.lines.push(Line { kind, quote: self.quote, list: self.list, range, spans });
    }

    fn blocks(&mut self, blocks: &[Block], first: Gap) {
        for (at, block) in blocks.iter().enumerate() {
            self.block(block, if at == 0 { first } else { Gap::Block });
        }
    }

    fn block(&mut self, block: &Block, gap: Gap) {
        match block {
            Block::Para(inlines) => self.words_line(LineKind::Para, inlines, gap),
            Block::Heading(level, inlines) => self.words_line(LineKind::Heading(*level), inlines, gap),
            Block::List { start, items } => self.list(*start, items, gap),
            Block::Quote(inner) => {
                self.quote += 1;
                self.blocks(inner, gap);
                self.quote -= 1;
            }
            Block::Code { lang, text } => {
                let start = self.begin(gap);
                self.flat.text.push_str(text);
                self.end(LineKind::Code { lang: lang.clone() }, start, Vec::new());
            }
            Block::Rule => {
                let start = self.begin(gap);
                self.flat.text.push_str("---");
                self.end(LineKind::Rule, start, Vec::new());
            }
            Block::Image(image) => {
                let start = self.begin(gap);
                let words = match (image.alt.is_empty(), image.pixel) {
                    (_, true) => "[tracking image".to_owned(),
                    (true, false) => "[image".to_owned(),
                    (false, false) => format!("[image: {}", image.alt),
                };
                self.flat.text.push_str(&words);
                if self.links == Links::Full {
                    let _ = write!(self.flat.text, " <{}>", image.src);
                }
                self.flat.text.push(']');
                self.end(LineKind::Image(image.clone()), start, Vec::new());
            }
            Block::Table(rows) => {
                let table = self.tables;
                self.tables += 1;
                for (at, row) in rows.iter().enumerate() {
                    let start = self.begin(if at == 0 { gap } else { Gap::Line });
                    let mut spans = Vec::new();
                    let mut cells = Vec::new();
                    for (column, cell) in row.cells.iter().enumerate() {
                        if column > 0 {
                            self.flat.text.push_str(" | ");
                        }
                        let from = self.flat.text.len();
                        self.inlines(cell, Marks::default(), None, &mut spans);
                        cells.push(from..self.flat.text.len());
                    }
                    self.end(LineKind::Row { table, head: row.head, cells }, start, spans);
                }
            }
        }
    }

    fn words_line(&mut self, kind: LineKind, inlines: &[Inline], gap: Gap) {
        let start = self.begin(gap);
        let mut spans = Vec::new();
        self.inlines(inlines, Marks::default(), None, &mut spans);
        self.end(kind, start, spans);
    }

    fn list(&mut self, start: Option<u64>, items: &[Vec<Block>], gap: Gap) {
        self.list += 1;
        for (at, item) in items.iter().enumerate() {
            let marker = match start {
                Some(first) => format!("{}. ", first.saturating_add(u64::try_from(at).unwrap_or(u64::MAX))),
                None => "• ".to_owned(),
            };
            let begun = self.begin(if at == 0 { gap } else { Gap::Line });
            self.flat.text.push_str(&marker);
            let marker = begun..self.flat.text.len();
            let mut spans = Vec::new();
            let rest = match item.split_first() {
                Some((Block::Para(inlines) | Block::Heading(_, inlines), rest)) => {
                    self.inlines(inlines, Marks::default(), None, &mut spans);
                    rest
                }
                _ => item.as_slice(),
            };
            self.end(LineKind::Item { marker }, begun, spans);
            for block in rest {
                self.block(block, Gap::Line);
            }
        }
        self.list -= 1;
    }

    fn inlines(&mut self, inlines: &[Inline], marks: Marks, link: Option<usize>, spans: &mut Vec<Span>) {
        for inline in inlines {
            match inline {
                Inline::Text(text) => self.words(text, marks, link, spans),
                Inline::Strong(inner) => self.inlines(inner, marks.with(Marks::STRONG), link, spans),
                Inline::Em(inner) => self.inlines(inner, marks.with(Marks::EM), link, spans),
                Inline::Strike(inner) => self.inlines(inner, marks.with(Marks::STRIKE), link, spans),
                Inline::Code(text) => self.words(text, marks.with(Marks::CODE), link, spans),
                Inline::Link { href, inlines } => {
                    let id = self.flat.links.len();
                    self.flat.links.push(href.clone());
                    let start = self.flat.text.len();
                    self.inlines(inlines, marks.with(Marks::LINK), Some(id), spans);
                    let words = &self.flat.text[start..];
                    let after = match self.links {
                        Links::Host => {
                            let host = host_of(href);
                            (!host.is_empty() && !words.contains(&host)).then(|| format!(" ({host})"))
                        }
                        Links::Full => (words != href.as_str()).then(|| format!(" <{href}>")),
                    };
                    if let Some(after) = after {
                        self.words(&after, marks.with(Marks::QUIET), Some(id), spans);
                    }
                }
                Inline::Break => self.flat.text.push('\n'),
            }
        }
    }

    fn words(&mut self, words: &str, marks: Marks, link: Option<usize>, spans: &mut Vec<Span>) {
        let start = self.flat.text.len();
        self.flat.text.push_str(words);
        if marks != Marks::default() || link.is_some() {
            spans.push(Span { range: start..self.flat.text.len(), marks, link });
        }
    }
}

/// What a link is said to go to: its host, or a mail address.
fn host_of(href: &str) -> String {
    match Url::parse(href) {
        Ok(url) if url.scheme() == "mailto" => url.path().to_owned(),
        Ok(url) => url.host_str().unwrap_or_default().to_owned(),
        Err(_) => String::new(),
    }
}
