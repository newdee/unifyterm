//! Messages written in Markdown or HTML, as the blocks UnifyTerm draws.
//!
//! Every format comes to one [`Doc`]. Markdown is made HTML by pulldown-cmark, and HTML is read by
//! html5ever and kept only in the part `html.rs` lists: paragraphs, headings, lists, quotes, code,
//! tables, rules, images, and inside them text, bold, italic, struck, code, links and breaks.
//! Nothing in a message is run, styled or fetched here; images are only named (the window fetches
//! them, when the person lets it).
//!
//! A [`Doc`] is drawn from its [`Flat`] form: the words as shown, one string, with every line and
//! marked span a range of it. Selecting, copying and measuring all use that one string, so what is
//! drawn and what is copied cannot differ.

mod flat;
mod html;

pub use flat::{Flat, Line, LineKind, Links, Marks, Span};

/// The most of a message read, in bytes: the rest is left out, and the doc says so.
pub const MOST_BYTES: usize = 1 << 20;
/// The most blocks kept from one message.
pub const MOST_BLOCKS: usize = 4000;
/// The most lists and quotes inside one another: deeper ones are laid flat at this depth.
pub const MOST_NESTED: usize = 16;

/// What the doc ends with when a message was too long to keep whole.
pub const CUT_NOTE: &str = "(The rest is not shown: the message is too long.)";

/// How a message's text is to be read: the protocol's `format`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Format {
    /// Plain text, shown as it is.
    #[default]
    Text,
    Markdown,
    Html,
}

impl Format {
    /// The format a protocol word names; `None` for one this version does not know.
    pub fn of(word: &str) -> Option<Self> {
        match word {
            "text" => Some(Self::Text),
            "markdown" => Some(Self::Markdown),
            "html" => Some(Self::Html),
            _ => None,
        }
    }
}

/// What to do with the part of a mail that quotes the one before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quotes {
    /// Keep it where it is (an article's quotes are part of it).
    Keep,
    /// Take it apart into [`Read::quoted`], to be folded away.
    Fold,
}

/// A message as blocks.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Doc {
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Para(Vec<Inline>),
    Heading(Level, Vec<Inline>),
    /// Items, each its own blocks; `start` is the first number of a numbered list.
    List {
        start: Option<u64>,
        items: Vec<Vec<Block>>,
    },
    Quote(Vec<Block>),
    /// Code as written, with the language it names (empty when none).
    Code {
        lang: String,
        text: String,
    },
    Table(Vec<Row>),
    Rule,
    Image(Image),
}

/// A heading's size: HTML's h3 to h6 are all the third.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    One,
    Two,
    Three,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// Every cell of it is a heading cell.
    pub head: bool,
    pub cells: Vec<Vec<Inline>>,
}

/// An image the message names. `src` is always an `http` or `https` address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub src: String,
    pub alt: String,
    /// One or two pixels each way: there to learn when the message is opened, not to be seen.
    pub pixel: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Inline {
    Text(String),
    Strong(Vec<Inline>),
    Em(Vec<Inline>),
    Strike(Vec<Inline>),
    Code(String),
    /// `href` is always an `http`, `https` or `mailto` address.
    Link {
        href: String,
        inlines: Vec<Inline>,
    },
    Break,
}

/// What reading a message gives.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Read {
    pub doc: Doc,
    /// The quoted part, with [`Quotes::Fold`]; empty otherwise.
    pub quoted: Doc,
    /// What was left out, each kind once ("<script>", "the link javascript:…"): for tests and logs.
    pub dropped: Vec<String>,
}

/// A message's text read as `format` says. `base` (an `http` or `https` address) completes
/// relative links and images; without it they keep only their words.
pub fn read(format: Format, text: &str, base: Option<&str>, quotes: Quotes) -> Read {
    let html_of = |text: &str| match format {
        Format::Markdown => {
            let options = pulldown_cmark::Options::ENABLE_TABLES
                | pulldown_cmark::Options::ENABLE_STRIKETHROUGH
                | pulldown_cmark::Options::ENABLE_TASKLISTS;
            let mut made = String::with_capacity(text.len() + text.len() / 4);
            pulldown_cmark::html::push_html(&mut made, pulldown_cmark::Parser::new_ext(text, options));
            html::read(&made, base, quotes)
        }
        Format::Text | Format::Html => html::read(text, base, quotes),
    };
    match (format, cut(text)) {
        (Format::Text, _) => Read { doc: Doc::text(text), ..Read::default() },
        (_, Ok(whole)) => html_of(whole),
        (_, Err(kept)) => said_cut(html_of(kept)),
    }
}

/// A doc read from a text that was cut, ending with [`CUT_NOTE`] (once).
fn said_cut(mut read: Read) -> Read {
    let note = Block::Para(vec![Inline::Text(CUT_NOTE.to_owned())]);
    let part = if read.quoted.is_empty() { &mut read.doc } else { &mut read.quoted };
    if part.blocks.last() != Some(&note) {
        part.blocks.push(note);
        read.dropped.push("what came after the most kept".to_owned());
    }
    read
}

/// The whole text when it is no longer than [`MOST_BYTES`]; else what is kept of it, ended at a
/// character.
fn cut(text: &str) -> Result<&str, &str> {
    if text.len() <= MOST_BYTES {
        return Ok(text);
    }
    let mut end = MOST_BYTES;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    Err(&text[..end])
}
impl Doc {
    /// Plain text as one paragraph, its lines as they are.
    pub fn text(text: &str) -> Self {
        if text.is_empty() {
            return Self::default();
        }
        Self { blocks: vec![Block::Para(vec![Inline::Text(text.to_owned())])] }
    }

    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    /// The words as shown: what is selected, copied and measured.
    pub fn shown(&self) -> String {
        self.flat(Links::Host).text
    }

    /// The words for an agent: links and images with their whole addresses.
    pub fn for_agents(&self) -> String {
        self.flat(Links::Full).text
    }
}

#[cfg(test)]
mod tests;
