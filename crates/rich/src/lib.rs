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
    /// A unified diff (0.25), drawn as a code block in the language `diff`.
    Diff,
    /// JSON (0.38), laid out with its keys indented (when it can be read) and drawn as a code
    /// block in the language `json`, its keys, strings, numbers and words in colors.
    Json,
}

impl Format {
    /// The format a protocol word names; `None` for one this version does not know.
    pub fn of(word: &str) -> Option<Self> {
        match word {
            "text" => Some(Self::Text),
            "markdown" => Some(Self::Markdown),
            "html" => Some(Self::Html),
            "diff" => Some(Self::Diff),
            "json" => Some(Self::Json),
            _ => None,
        }
    }
}

/// Whether a code block's language names a diff: then it is drawn as one (see [`diff_lines`]).
pub fn is_diff(lang: &str) -> bool {
    lang.eq_ignore_ascii_case("diff") || lang.eq_ignore_ascii_case("patch")
}

/// Whether a code block's language is JSON (0.38): its words are drawn in colors ([`json_marks`]).
pub fn is_json(lang: &str) -> bool {
    lang.eq_ignore_ascii_case("json")
}

/// JSON that reads, laid out two spaces an indent, a key or an item a line, its keys in their order
/// and its numbers as written (what `serde_json` would lay out sorts the keys and rewrites numbers).
/// `None` when laid out it would be longer than [`MOST_BYTES`]: the indents of JSON nested deep grow
/// as the square of its depth, so such JSON is shown as it came.
fn laid_out(json: &str) -> Option<String> {
    let mut out = String::with_capacity(json.len() + json.len() / 2);
    let mut depth = 0_usize;
    let mut chars = json.chars().peekable();
    let newline = |out: &mut String, depth: usize| {
        out.push('\n');
        out.extend(std::iter::repeat_n("  ", depth));
    };
    while let Some(c) = chars.next() {
        if out.len() > MOST_BYTES {
            return None;
        }
        match c {
            '"' => {
                out.push(c);
                while let Some(inside) = chars.next() {
                    out.push(inside);
                    match inside {
                        '\\' => out.extend(chars.next()),
                        '"' => break,
                        _ => {}
                    }
                }
            }
            '{' | '[' => {
                out.push(c);
                // An empty one stays on its line: {} and [].
                while chars.peek().is_some_and(|next| next.is_whitespace()) {
                    chars.next();
                }
                if chars.peek().is_some_and(|next| matches!(next, '}' | ']')) {
                    out.extend(chars.next());
                } else {
                    depth += 1;
                    newline(&mut out, depth);
                }
            }
            '}' | ']' => {
                depth = depth.saturating_sub(1);
                newline(&mut out, depth);
                out.push(c);
            }
            ',' => {
                out.push(c);
                newline(&mut out, depth);
            }
            ':' => out.push_str(": "),
            blank if blank.is_whitespace() => {}
            other => out.push(other),
        }
    }
    (out.len() <= MOST_BYTES).then_some(out)
}

/// What a part of a JSON text is, for its color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JsonKind {
    /// A string before a `:`.
    Key,
    /// Any other string.
    Text,
    Number,
    /// `true`, `false`, `null`.
    Word,
}

/// The parts of a JSON text that are drawn in colors, as byte ranges of it, in order. It reads
/// what it can: text that is no JSON (cut, or broken) gets its strings, numbers and words marked
/// where they look so, and nothing else; nothing in it is an error.
pub fn json_marks(text: &str) -> Vec<(std::ops::Range<usize>, JsonKind)> {
    let bytes = text.as_bytes();
    let mut marks = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let start = at;
        match bytes[at] {
            b'"' => {
                at += 1;
                while at < bytes.len() && bytes[at] != b'"' {
                    at += if bytes[at] == b'\\' { 2 } else { 1 };
                }
                at = (at + 1).min(bytes.len());
                let next = bytes[at..].iter().find(|byte| !byte.is_ascii_whitespace());
                let kind = if next == Some(&b':') { JsonKind::Key } else { JsonKind::Text };
                marks.push((start..at, kind));
            }
            b'-' | b'0'..=b'9' => {
                at += 1;
                while at < bytes.len() && matches!(bytes[at], b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-') {
                    at += 1;
                }
                marks.push((start..at, JsonKind::Number));
            }
            b'a'..=b'z' => {
                while at < bytes.len() && bytes[at].is_ascii_lowercase() {
                    at += 1;
                }
                if matches!(&text[start..at], "true" | "false" | "null") {
                    marks.push((start..at, JsonKind::Word));
                }
            }
            _ => at += 1,
        }
    }
    marks
}

/// What a line of a unified diff is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffKind {
    /// `diff --git`, `index`, `---`, `+++` and the like: which file.
    File,
    /// `@@ -a,b +c,d @@`: where the lines after it are.
    Hunk,
    Added,
    Removed,
    /// A line in both, or one that is none of the above.
    Same,
}

/// A line of a diff: what it is, and its numbers in the old file and in the new.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: DiffKind,
    pub old: Option<u64>,
    pub new: Option<u64>,
}

/// The lines of `text` (split at `\n`) read as a unified diff: each line's kind and numbers, the
/// numbers counted from the hunk headers. Lines before any hunk, and lines a hunk does not count,
/// have no numbers; `+++` and `---` are a file's only outside a hunk's counted lines.
pub fn diff_lines(text: &str) -> Vec<DiffLine> {
    let (mut old, mut new) = (None::<u64>, None::<u64>);
    // The lines of the hunk still to come, in the old file and in the new.
    let (mut old_left, mut new_left) = (0_u64, 0_u64);
    text.split('\n')
        .map(|line| {
            let in_hunk = old_left > 0 || new_left > 0;
            let first = line.chars().next();
            if !in_hunk {
                if let Some((from, to)) = line.strip_prefix("@@ ").and_then(hunk_of) {
                    (old, new) = (Some(from.0), Some(to.0));
                    (old_left, new_left) = (from.1, to.1);
                    return DiffLine { kind: DiffKind::Hunk, old: None, new: None };
                }
                let file = ["diff ", "index ", "--- ", "+++ ", "new file", "deleted file", "similarity ", "rename "]
                    .iter()
                    .any(|start| line.starts_with(start));
                let kind = if file { DiffKind::File } else { DiffKind::Same };
                return DiffLine { kind, old: None, new: None };
            }
            // Which files the line is in: an added line the new only, a removed one the old only.
            let (kind, in_old, in_new) = match first {
                Some('+') => (DiffKind::Added, Side::Out, Side::In),
                Some('-') => (DiffKind::Removed, Side::In, Side::Out),
                // `\ No newline at end of file` counts nowhere.
                Some('\\') => return DiffLine { kind: DiffKind::Same, old: None, new: None },
                _ => (DiffKind::Same, Side::In, Side::In),
            };
            let (at_old, at_new) = (old.filter(|_| in_old == Side::In), new.filter(|_| in_new == Side::In));
            // The hunk's lines are counted by kind; past the largest number a line has none.
            if in_old == Side::In {
                old = old.and_then(|at| at.checked_add(1));
                old_left = old_left.saturating_sub(1);
            }
            if in_new == Side::In {
                new = new.and_then(|at| at.checked_add(1));
                new_left = new_left.saturating_sub(1);
            }
            DiffLine { kind, old: at_old, new: at_new }
        })
        .collect()
}

/// Whether a line of a hunk is in one of the two files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    In,
    Out,
}

/// A hunk header's two ranges, after its `@@ `: `-a,b +c,d @@` (a count left out is one).
fn hunk_of(rest: &str) -> Option<((u64, u64), (u64, u64))> {
    let (ranges, _) = rest.split_once(" @@")?;
    let (old, new) = ranges.split_once(' ')?;
    let range = |text: &str| -> Option<(u64, u64)> {
        let (start, count) = text.split_once(',').unwrap_or((text, "1"));
        Some((start.parse().ok()?, count.parse().ok()?))
    };
    Some((range(old.strip_prefix('-')?)?, range(new.strip_prefix('+')?)?))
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
        Format::Text | Format::Html | Format::Diff | Format::Json => html::read(text, base, quotes),
    };
    match (format, cut(text)) {
        (Format::Text, _) => Read { doc: Doc::text(text), ..Read::default() },
        (Format::Diff, kept) => {
            let code = |text: &str| Read { doc: Doc::diff(text), ..Read::default() };
            match kept {
                Ok(whole) => code(whole),
                Err(kept) => said_cut(code(kept)),
            }
        }
        (Format::Json, kept) => {
            let code = |text: &str| Read { doc: Doc::json(text), ..Read::default() };
            match kept {
                Ok(whole) => code(whole),
                // Cut, it is no JSON to lay out: as it came, as far as it is kept.
                Err(kept) => said_cut(code(kept)),
            }
        }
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

    /// A diff as one code block in the language `diff`, its last line break left out.
    pub fn diff(text: &str) -> Self {
        let text = text.strip_suffix('\n').unwrap_or(text);
        if text.is_empty() {
            return Self::default();
        }
        Self { blocks: vec![Block::Code { lang: "diff".to_owned(), text: text.to_owned() }] }
    }

    /// A JSON text (0.38) as a code block in the language `json`: laid out with its keys indented
    /// when it can be read, else as it came.
    pub fn json(text: &str) -> Self {
        let laid = serde_json::from_str::<serde::de::IgnoredAny>(text).ok().and_then(|_| laid_out(text));
        let text = laid.as_deref().unwrap_or(text).trim_end_matches('\n');
        if text.trim().is_empty() {
            return Self::default();
        }
        Self { blocks: vec![Block::Code { lang: "json".to_owned(), text: text.to_owned() }] }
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
