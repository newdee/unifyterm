//! HTML to blocks, keeping only the safe part.
//!
//! Kept: `p h1–h6 ul ol li blockquote pre code table thead tbody tfoot tr th td hr br img a strong b
//! em i del s strike` (and `kbd samp tt` as code). Containers (`div section article …`) and inline
//! tags not listed (`span font u small …`) keep only what is in them. [`DROPPED`] goes with what is
//! in it. Attributes read: `href` of `a`; `src alt width height` of `img`; `start` of `ol`;
//! `class="language-…"` of `code`; `type checked` of a checkbox (a task list's); and, to find a
//! mail's quoted part, `class`, `id` and `type` of the elements [`quote_mark`] names. No style,
//! no script, no fetch.

use ego_tree::NodeRef;
use scraper::{Html, Node};
use url::Url;

use crate::{Block, CUT_NOTE, Doc, Image, Inline, Level, MOST_BLOCKS, MOST_NESTED, Quotes, Read, Row};

/// Left out with everything in them.
const DROPPED: &[&str] = &[
    "script", "style", "iframe", "frame", "frameset", "object", "embed", "applet", "form", "input", "button", "select",
    "option", "textarea", "noscript", "svg", "math", "video", "audio", "canvas", "link", "meta", "template", "title",
    "head", "base", "map", "dialog",
];

/// Containers: what is in them is kept, laid out where they are.
const PASSED: &[&str] = &[
    "html",
    "body",
    "div",
    "section",
    "article",
    "aside",
    "nav",
    "main",
    "header",
    "footer",
    "figure",
    "figcaption",
    "center",
    "details",
    "summary",
    "address",
    "dl",
    "dt",
    "dd",
    "li",
    "td",
    "th",
    "tr",
    "thead",
    "tbody",
    "tfoot",
    "caption",
    "hgroup",
    "fieldset",
    "legend",
];

/// Inside a table's cells, these make it a table for layout, not for data.
const LAYOUT_SIGNS: &[&str] =
    &["table", "p", "div", "h1", "h2", "h3", "h4", "h5", "h6", "ul", "ol", "img", "blockquote", "pre"];

/// Elements inside one another beyond this are read as their text only (no stack runs out).
const MOST_DEEP: usize = 256;

/// The link schemes kept.
const LINK_SCHEMES: &[&str] = &["http", "https", "mailto"];

pub(crate) fn read(html: &str, base: Option<&str>, quotes: Quotes) -> Read {
    let page = Html::parse_document(html);
    let base = base.and_then(|base| Url::parse(base).ok()).filter(|base| matches!(base.scheme(), "http" | "https"));
    let mut walk = Walk { base, quotes, dropped: Vec::new(), blocks: 0, full: false, split: None };
    let mut out = Vec::new();
    walk.blocks_of(page.tree.root(), &mut out, 0, 0);
    if walk.full {
        walk.note("what came after the most kept");
        out.push(Block::Para(vec![Inline::Text(CUT_NOTE.to_owned())]));
    }
    let split = match quotes {
        Quotes::Fold => walk.split.or_else(|| trailing_quote(&out)),
        Quotes::Keep => None,
    };
    let mut folded = Vec::new();
    if let Some(at) = split.filter(|&at| at > 0 && at < out.len()) {
        folded = out.split_off(at);
        while matches!(out.last(), Some(Block::Rule)) {
            out.pop();
        }
    }
    Read { doc: Doc { blocks: out }, quoted: Doc { blocks: folded }, dropped: walk.dropped }
}

/// Where a mail's quote begins when nothing marks it: a quote it ends with, and the line before
/// it that introduces it ("On Monday, Lin wrote:").
fn trailing_quote(blocks: &[Block]) -> Option<usize> {
    let last = blocks.len().checked_sub(1)?;
    if !matches!(blocks[last], Block::Quote(_)) {
        return None;
    }
    let says = last.checked_sub(1).and_then(|at| match &blocks[at] {
        Block::Para(inlines) => {
            let words = words_of(inlines);
            let words = words.trim_end();
            (words.ends_with(':') || words.ends_with('：')).then_some(at)
        }
        _ => None,
    });
    Some(says.unwrap_or(last))
}

struct Walk {
    base: Option<Url>,
    quotes: Quotes,
    dropped: Vec<String>,
    /// Blocks kept so far, and whether that is [`MOST_BLOCKS`].
    blocks: usize,
    full: bool,
    /// Where in the top blocks a mail's quoted part begins, once found.
    split: Option<usize>,
}

/// A paragraph being gathered: its inlines, and the images met in it (they follow it).
#[derive(Default)]
struct Gathering {
    inlines: Vec<Inline>,
    images: Vec<Image>,
}

impl Walk {
    fn note(&mut self, what: &str) {
        if !self.dropped.iter().any(|seen| seen == what) {
            self.dropped.push(what.to_owned());
        }
    }

    fn push(&mut self, out: &mut Vec<Block>, block: Block) {
        if self.full {
            return;
        }
        self.blocks += 1;
        out.push(block);
        if self.blocks >= MOST_BLOCKS {
            self.full = true;
        }
    }

    /// The paragraph gathered so far, if it has words, and the images met in it.
    fn flush(&mut self, out: &mut Vec<Block>, gathering: &mut Gathering) {
        let Gathering { mut inlines, images } = std::mem::take(gathering);
        tidy(&mut inlines);
        if !inlines.is_empty() {
            self.push(out, Block::Para(inlines));
        }
        for image in images {
            self.push(out, Block::Image(image));
        }
    }

    /// The blocks in `node`, added to `out`. `nested`: lists and quotes around; `deep`: elements.
    fn blocks_of(&mut self, node: NodeRef<'_, Node>, out: &mut Vec<Block>, nested: usize, deep: usize) {
        let mut gathering = Gathering::default();
        for child in node.children() {
            if self.full {
                break;
            }
            match child.value() {
                Node::Text(text) => push_text(&mut gathering.inlines, text),
                Node::Element(element) => {
                    if deep >= MOST_DEEP {
                        self.note("elements nested too deep (their text kept)");
                        push_text(&mut gathering.inlines, &text_of(child));
                        continue;
                    }
                    let name = element.name();
                    if self.quotes == Quotes::Fold && nested == 0 && self.split.is_none() && quote_mark(child) {
                        self.flush(out, &mut gathering);
                        self.split = Some(out.len());
                    }
                    self.block(child, name, out, &mut gathering, nested, deep + 1);
                }
                _ => {}
            }
        }
        self.flush(out, &mut gathering);
    }

    fn block(
        &mut self,
        node: NodeRef<'_, Node>,
        name: &str,
        out: &mut Vec<Block>,
        gathering: &mut Gathering,
        nested: usize,
        deep: usize,
    ) {
        match name {
            "input" => checkbox(node, &mut gathering.inlines),
            _ if DROPPED.contains(&name) => self.note(&format!("<{name}>")),
            "p" => {
                self.flush(out, gathering);
                self.inlines_of(node, gathering, deep);
                self.flush(out, gathering);
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.flush(out, gathering);
                let level = match name {
                    "h1" => Level::One,
                    "h2" => Level::Two,
                    _ => Level::Three,
                };
                let mut heading = Gathering::default();
                self.inlines_of(node, &mut heading, deep);
                tidy(&mut heading.inlines);
                if !heading.inlines.is_empty() {
                    self.push(out, Block::Heading(level, heading.inlines));
                }
                for image in heading.images {
                    self.push(out, Block::Image(image));
                }
            }
            "ul" | "ol" => {
                self.flush(out, gathering);
                let start = (name == "ol")
                    .then(|| attr(node, "start").and_then(|start| start.trim().parse().ok()).unwrap_or(1));
                self.list(node, start, out, nested, deep);
            }
            "blockquote" => {
                self.flush(out, gathering);
                if nested >= MOST_NESTED {
                    self.blocks_of(node, out, nested, deep);
                } else {
                    let mut inner = Vec::new();
                    self.blocks_of(node, &mut inner, nested + 1, deep);
                    if !inner.is_empty() {
                        self.push(out, Block::Quote(inner));
                    }
                }
            }
            "pre" => {
                self.flush(out, gathering);
                let text = text_of(node);
                let text = text.strip_suffix('\n').unwrap_or(&text).to_owned();
                if !text.trim().is_empty() {
                    self.push(out, Block::Code { lang: language(node), text });
                }
            }
            "hr" => {
                self.flush(out, gathering);
                self.push(out, Block::Rule);
            }
            "table" => {
                self.flush(out, gathering);
                self.table(node, out, nested, deep);
            }
            _ if PASSED.contains(&name) => {
                self.flush(out, gathering);
                self.blocks_of(node, out, nested, deep);
                self.flush(out, gathering);
            }
            _ => self.inline(node, name, gathering, deep),
        }
    }

    fn list(&mut self, node: NodeRef<'_, Node>, start: Option<u64>, out: &mut Vec<Block>, nested: usize, deep: usize) {
        let items: Vec<_> = node.children().filter(|child| element_name(*child) == Some("li")).collect();
        if nested >= MOST_NESTED {
            for item in items {
                self.blocks_of(item, out, nested, deep);
            }
            return;
        }
        let mut kept = Vec::new();
        for item in items {
            let mut inner = Vec::new();
            self.blocks_of(item, &mut inner, nested + 1, deep);
            kept.push(inner);
            if self.full {
                break;
            }
        }
        if !kept.is_empty() {
            self.push(out, Block::List { start, items: kept });
        }
    }

    /// A table of data stays a table; one used for layout (mail does this) gives its cells' blocks.
    fn table(&mut self, node: NodeRef<'_, Node>, out: &mut Vec<Block>, nested: usize, deep: usize) {
        let rows = rows_of(node);
        let layout = rows.len() < 2
            || rows.iter().flat_map(ego_tree::NodeRef::children).any(|cell| has_any(cell, LAYOUT_SIGNS, deep));
        if layout {
            if !rows.is_empty() {
                self.note("a table for layout (only what is in it kept)");
            }
            for row in rows {
                for cell in row.children().filter(|cell| matches!(element_name(*cell), Some("td" | "th"))) {
                    self.blocks_of(cell, out, nested, deep);
                }
            }
            return;
        }
        let mut kept = Vec::new();
        for row in rows {
            let cells: Vec<_> =
                row.children().filter(|cell| matches!(element_name(*cell), Some("td" | "th"))).collect();
            if cells.is_empty() {
                continue;
            }
            let head = cells.iter().all(|cell| element_name(*cell) == Some("th"));
            let cells = cells
                .into_iter()
                .map(|cell| {
                    let mut gathering = Gathering::default();
                    self.inlines_of(cell, &mut gathering, deep);
                    tidy(&mut gathering.inlines);
                    gathering.inlines
                })
                .collect();
            kept.push(Row { head, cells });
        }
        if !kept.is_empty() {
            self.push(out, Block::Table(kept));
        }
    }

    /// The inlines in `node`, added to what is gathered.
    fn inlines_of(&mut self, node: NodeRef<'_, Node>, gathering: &mut Gathering, deep: usize) {
        for child in node.children() {
            match child.value() {
                Node::Text(text) => push_text(&mut gathering.inlines, text),
                Node::Element(element) => {
                    if deep >= MOST_DEEP {
                        self.note("elements nested too deep (their text kept)");
                        push_text(&mut gathering.inlines, &text_of(child));
                    } else if element.name() == "input" {
                        checkbox(child, &mut gathering.inlines);
                    } else if DROPPED.contains(&element.name()) {
                        self.note(&format!("<{}>", element.name()));
                    } else {
                        self.inline(child, element.name(), gathering, deep + 1);
                    }
                }
                _ => {}
            }
        }
    }

    fn inline(&mut self, node: NodeRef<'_, Node>, name: &str, gathering: &mut Gathering, deep: usize) {
        let wrapped = |walk: &mut Self, gathering: &mut Gathering| {
            let mut inner = Gathering::default();
            walk.inlines_of(node, &mut inner, deep);
            gathering.images.append(&mut inner.images);
            inner.inlines
        };
        match name {
            // A rule inside words breaks the line.
            "br" | "hr" => gathering.inlines.push(Inline::Break),
            "strong" | "b" => {
                let inner = wrapped(self, gathering);
                gathering.inlines.push(Inline::Strong(inner));
            }
            "em" | "i" => {
                let inner = wrapped(self, gathering);
                gathering.inlines.push(Inline::Em(inner));
            }
            "del" | "s" | "strike" => {
                let inner = wrapped(self, gathering);
                gathering.inlines.push(Inline::Strike(inner));
            }
            "code" | "kbd" | "samp" | "tt" => {
                let text = collapse(&text_of(node));
                if !text.trim().is_empty() {
                    gathering.inlines.push(Inline::Code(text.trim().to_owned()));
                }
            }
            "a" => {
                let inner = wrapped(self, gathering);
                match attr(node, "href").and_then(|href| self.link(href)) {
                    Some(href) if !inner.is_empty() => gathering.inlines.push(Inline::Link { href, inlines: inner }),
                    _ => gathering.inlines.extend(inner),
                }
            }
            "img" => {
                if let Some(image) = self.image(node) {
                    gathering.images.push(image);
                }
            }
            _ => self.inlines_of(node, gathering, deep),
        }
    }

    /// An address completed by the base; `None` for a scheme not kept or one it cannot read.
    fn resolve(&self, address: &str) -> Option<Url> {
        let address = address.trim();
        match &self.base {
            Some(base) => base.join(address).ok(),
            None => Url::parse(address).ok(),
        }
    }

    fn link(&mut self, href: &str) -> Option<String> {
        match self.resolve(href) {
            Some(url) if LINK_SCHEMES.contains(&url.scheme()) => Some(url.into()),
            Some(url) => {
                self.note(&format!("a {}: link", url.scheme()));
                None
            }
            None => {
                self.note("a link it cannot complete");
                None
            }
        }
    }

    fn image(&mut self, node: NodeRef<'_, Node>) -> Option<Image> {
        let src = attr(node, "src")?;
        let url = match self.resolve(src) {
            Some(url) if matches!(url.scheme(), "http" | "https") => url,
            Some(url) => {
                self.note(&format!("a {}: image", url.scheme()));
                return None;
            }
            None => {
                self.note("an image it cannot complete");
                return None;
            }
        };
        let size = |name| attr(node, name).and_then(pixels);
        let pixel = matches!((size("width"), size("height")), (Some(width), Some(height)) if width <= 2 && height <= 2);
        Some(Image { src: url.into(), alt: collapse(attr(node, "alt").unwrap_or_default()).trim().to_owned(), pixel })
    }
}

fn element_name(node: NodeRef<'_, Node>) -> Option<&str> {
    match node.value() {
        Node::Element(element) => Some(element.name()),
        _ => None,
    }
}

fn attr<'a>(node: NodeRef<'a, Node>, name: &str) -> Option<&'a str> {
    match node.value() {
        Node::Element(element) => element.attr(name),
        _ => None,
    }
}

/// A size attribute's pixels: "1", "1px".
fn pixels(size: &str) -> Option<u32> {
    let digits: String = size.trim().chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// Whether `node` begins a mail's quoted part: Gmail's, Thunderbird's, Yahoo's, Proton's and
/// Apple Mail's marks, and Outlook's reply header.
fn quote_mark(node: NodeRef<'_, Node>) -> bool {
    const CLASSES: &[&str] = &["gmail_quote", "moz-cite-prefix", "yahoo_quoted", "protonmail_quote"];
    const IDS: &[&str] = &["divRplyFwdMsg", "appendonsend"];
    let Node::Element(element) = node.value() else { return false };
    element.classes().any(|class| CLASSES.contains(&class))
        || element.id().is_some_and(|id| IDS.contains(&id))
        || (element.name() == "blockquote"
            && element.attr("type").is_some_and(|kind| kind.eq_ignore_ascii_case("cite")))
}

/// A task list's box, as a mark before the item's words.
fn checkbox(node: NodeRef<'_, Node>, inlines: &mut Vec<Inline>) {
    if attr(node, "type").is_some_and(|kind| kind.eq_ignore_ascii_case("checkbox")) {
        // ☒, not ☑: GPUI draws ☑ from an emoji font (asking for its text glyph with U+FE0E or not),
        // unlike ☐; neither ☐ nor ☒ is an emoji.
        let mark = if attr(node, "checked").is_some() { "☒ " } else { "☐ " };
        push_text(inlines, mark);
    }
}

/// The language a `pre` names on its `code`: `language-rust`, `lang-rust`.
fn language(node: NodeRef<'_, Node>) -> String {
    let named = |node: NodeRef<'_, Node>| {
        attr(node, "class").and_then(|class| {
            class.split_whitespace().find_map(|word| {
                word.strip_prefix("language-").or_else(|| word.strip_prefix("lang-")).map(str::to_owned)
            })
        })
    };
    named(node)
        .or_else(|| node.children().find(|child| element_name(*child) == Some("code")).and_then(named))
        .unwrap_or_default()
}

/// A table's rows: its own, and those of its head, body and foot.
fn rows_of(table: NodeRef<'_, Node>) -> Vec<NodeRef<'_, Node>> {
    let mut rows = Vec::new();
    for child in table.children() {
        match element_name(child) {
            Some("tr") => rows.push(child),
            Some("thead" | "tbody" | "tfoot") => {
                rows.extend(child.children().filter(|row| element_name(*row) == Some("tr")));
            }
            _ => {}
        }
    }
    rows
}

/// Whether `node` holds one of `names`, looked for no deeper than [`MOST_DEEP`] in all.
fn has_any(node: NodeRef<'_, Node>, names: &[&str], deep: usize) -> bool {
    let mut stack = vec![(node, deep)];
    while let Some((node, deep)) = stack.pop() {
        if deep >= MOST_DEEP {
            continue;
        }
        for child in node.children() {
            if let Some(name) = element_name(child) {
                if names.contains(&name) {
                    return true;
                }
                stack.push((child, deep + 1));
            }
        }
    }
    false
}

/// The text in `node`, as written, leaving out what [`DROPPED`] names; without recursion.
fn text_of(node: NodeRef<'_, Node>) -> String {
    let mut text = String::new();
    let mut stack: Vec<NodeRef<'_, Node>> = node.children().collect();
    stack.reverse();
    while let Some(node) = stack.pop() {
        match node.value() {
            Node::Text(words) => text.push_str(words),
            Node::Element(element) if element.name() == "br" => text.push('\n'),
            Node::Element(element) if !DROPPED.contains(&element.name()) => {
                let at = stack.len();
                stack.extend(node.children());
                stack[at..].reverse();
            }
            _ => {}
        }
    }
    text
}

/// Runs of white space as one space, as HTML shows text.
fn collapse(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = false;
    for c in text.chars() {
        if c.is_whitespace() {
            if !space {
                out.push(' ');
            }
            space = true;
        } else {
            out.push(c);
            space = false;
        }
    }
    out
}

fn push_text(inlines: &mut Vec<Inline>, text: &str) {
    let text = collapse(text);
    if text.is_empty() {
        return;
    }
    if let Some(Inline::Text(last)) = inlines.last_mut() {
        let text = if last.ends_with(' ') { text.trim_start_matches(' ') } else { &text };
        last.push_str(text);
    } else {
        inlines.push(Inline::Text(text));
    }
}

/// A paragraph's spaces as HTML shows them: none at its ends or after a break, never two together,
/// and nothing left that holds no words.
fn tidy(inlines: &mut Vec<Inline>) {
    let mut space = true;
    trim_start(inlines, &mut space);
    while matches!(inlines.first(), Some(Inline::Break)) {
        inlines.remove(0);
    }
    trim_end(inlines);
}

fn trim_start(inlines: &mut Vec<Inline>, space: &mut bool) {
    for inline in inlines.iter_mut() {
        match inline {
            Inline::Text(text) => {
                if *space && text.starts_with(' ') {
                    text.remove(0);
                }
                if !text.is_empty() {
                    *space = text.ends_with(' ');
                }
            }
            Inline::Strong(inner) | Inline::Em(inner) | Inline::Strike(inner) | Inline::Link { inlines: inner, .. } => {
                trim_start(inner, space);
            }
            Inline::Code(_) => *space = false,
            Inline::Break => *space = true,
        }
    }
    inlines.retain(|inline| !empty(inline));
}

/// Removes the spaces and breaks at the end; whether words are left.
fn trim_end(inlines: &mut Vec<Inline>) -> bool {
    while let Some(last) = inlines.last_mut() {
        let settled = match last {
            Inline::Text(text) => {
                let kept = text.trim_end_matches(' ').len();
                text.truncate(kept);
                !text.is_empty()
            }
            Inline::Code(_) => true,
            Inline::Strong(inner) | Inline::Em(inner) | Inline::Strike(inner) | Inline::Link { inlines: inner, .. } => {
                trim_end(inner)
            }
            Inline::Break => false,
        };
        if settled {
            return true;
        }
        inlines.pop();
    }
    false
}
fn empty(inline: &Inline) -> bool {
    match inline {
        Inline::Text(text) | Inline::Code(text) => text.is_empty(),
        Inline::Strong(inner) | Inline::Em(inner) | Inline::Strike(inner) | Inline::Link { inlines: inner, .. } => {
            inner.iter().all(empty)
        }
        Inline::Break => false,
    }
}

/// The words of inlines, as one string.
pub(crate) fn words_of(inlines: &[Inline]) -> String {
    let mut words = String::new();
    for inline in inlines {
        match inline {
            Inline::Text(text) | Inline::Code(text) => words.push_str(text),
            Inline::Strong(inner) | Inline::Em(inner) | Inline::Strike(inner) | Inline::Link { inlines: inner, .. } => {
                words.push_str(&words_of(inner));
            }
            Inline::Break => words.push('\n'),
        }
    }
    words
}
