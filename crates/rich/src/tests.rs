use super::*;

fn html(text: &str) -> Read {
    read(Format::Html, text, None, Quotes::Keep)
}

fn md(text: &str) -> Read {
    read(Format::Markdown, text, None, Quotes::Keep)
}

/// Every range in a flat doc is inside the text, the lines in order, the spans inside their line.
fn assert_ranges(flat: &Flat) {
    let mut end = 0;
    for line in &flat.lines {
        assert!(line.range.start >= end && line.range.end <= flat.text.len(), "{line:?} in order, inside");
        assert!(flat.text.is_char_boundary(line.range.start) && flat.text.is_char_boundary(line.range.end), "{line:?}");
        end = line.range.end;
        for span in &line.spans {
            assert!(span.range.start >= line.range.start && span.range.end <= line.range.end, "{span:?} in {line:?}");
            assert!(span.link.is_none_or(|link| link < flat.links.len()), "{span:?} names a link there is");
        }
        if let LineKind::Row { cells, .. } = &line.kind {
            for cell in cells {
                assert!(cell.start >= line.range.start && cell.end <= line.range.end, "{cell:?} in {line:?}");
            }
        }
        if let LineKind::Item { marker } = &line.kind {
            assert!(marker.start == line.range.start && marker.end <= line.range.end, "{marker:?} begins {line:?}");
        }
    }
}

const ARTICLE: &str = r#"<h2>Zero-copy parsing</h2>
<p style="color:red" class="lead">We cut <strong>41%</strong> of allocations. See the <a href="/posts/arena">arena post</a> and the <a href="javascript:alert(1)">benchmark</a>.</p>
<figure><img src="/img/flame.png" alt="Flame graph" width="640" height="300"><figcaption>Flame graph</figcaption></figure>
<ol><li>Tokens hold <code>&amp;str</code> slices.</li><li>Errors carry an offset:<ul><li>no copy</li><li>printed on demand</li></ul></li></ol>
<pre><code class="language-rust">fn token() {}
</code></pre>
<table><tr><th>Case</th><th>Before</th></tr><tr><td>Small</td><td>1.8 ms</td></tr></table>
<blockquote><p>Borrow first.</p></blockquote>
<iframe src="https://video.example.com/42"></iframe>
<script>track('read')</script>
<button onclick="subscribe()">Subscribe</button>"#;

#[test]
fn an_article_keeps_its_shape_and_loses_what_runs() {
    let article = read(Format::Html, ARTICLE, Some("https://blog.example.com/posts/zero-copy"), Quotes::Keep);
    let blocks = &article.doc.blocks;
    assert!(matches!(&blocks[0], Block::Heading(Level::Two, _)), "{:?}", blocks[0]);
    let Block::Para(inlines) = &blocks[1] else { panic!("a paragraph: {:?}", blocks[1]) };
    assert!(
        inlines.contains(&Inline::Link {
            href: "https://blog.example.com/posts/arena".to_owned(),
            inlines: vec![Inline::Text("arena post".to_owned())]
        }),
        "the relative link completed by the base: {inlines:?}"
    );
    assert!(!format!("{inlines:?}").contains("javascript"), "a javascript: link keeps only its words: {inlines:?}");
    assert_eq!(
        blocks[2],
        Block::Image(Image {
            src: "https://blog.example.com/img/flame.png".to_owned(),
            alt: "Flame graph".to_owned(),
            pixel: false
        })
    );
    assert!(matches!(&blocks[4], Block::List { start: Some(1), items } if items.len() == 2), "{:?}", blocks[4]);
    assert_eq!(blocks[5], Block::Code { lang: "rust".to_owned(), text: "fn token() {}".to_owned() });
    assert!(
        matches!(&blocks[6], Block::Table(rows) if rows.len() == 2 && rows[0].head && !rows[1].head),
        "{:?}",
        blocks[6]
    );
    assert!(matches!(&blocks[7], Block::Quote(_)), "{:?}", blocks[7]);
    assert_eq!(blocks.len(), 8, "nothing after the quote is kept: {blocks:?}");
    for gone in ["<iframe>", "<script>", "<button>", "a javascript: link"] {
        assert!(article.dropped.iter().any(|said| said == gone), "{gone} said: {:?}", article.dropped);
    }
    let shown = article.doc.shown();
    assert!(shown.contains("See the arena post (blog.example.com) and the benchmark."), "{shown}");
    assert!(
        shown.contains("1. Tokens hold &str slices.\n2. Errors carry an offset:\n• no copy\n• printed on demand"),
        "{shown}"
    );
    assert!(shown.contains("Case | Before\nSmall | 1.8 ms"), "{shown}");
    assert!(!shown.contains("track") && !shown.contains("Subscribe"), "{shown}");
    assert_ranges(&article.doc.flat(Links::Host));
    assert_ranges(&article.doc.flat(Links::Full));
}

const MAIL: &str = r#"<div style="background:#f4f4f4"><table width="600"><tr><td>
<img src="https://cdn.shop.example.com/logo.png" alt="Shop" width="160" height="40">
<h1>Your order has shipped</h1>
<p>Hi Lin, order <b>#58213</b> left today.</p>
<table><tr><th>Item</th><th>Qty</th></tr><tr><td>Cable</td><td>2</td></tr></table>
<p><a href="https://track.example.com/c/9f2e">Track your parcel</a> · <a href="mailto:help@shop.example.com">help@shop.example.com</a></p>
<form action="https://shop.example.com/rate"><input name="stars"><button>Rate</button></form>
<img src="https://px.example.com/open.gif?id=1" width="1" height="1" alt="">
</td></tr></table></div>"#;

#[test]
fn a_mail_laid_out_in_tables_keeps_what_is_in_them() {
    let read = html(MAIL);
    let blocks = &read.doc.blocks;
    assert!(matches!(&blocks[0], Block::Image(image) if !image.pixel), "{:?}", blocks[0]);
    assert!(matches!(&blocks[1], Block::Heading(Level::One, _)), "{:?}", blocks[1]);
    assert!(matches!(&blocks[3], Block::Table(rows) if rows.len() == 2), "the table of data stays: {:?}", blocks[3]);
    assert!(
        matches!(blocks.last(), Some(Block::Image(image)) if image.pixel),
        "the one-pixel image is told apart: {:?}",
        blocks.last()
    );
    assert!(read.dropped.iter().any(|said| said.starts_with("a table for layout")), "{:?}", read.dropped);
    assert!(read.dropped.iter().any(|said| said == "<form>"), "{:?}", read.dropped);
    let shown = read.doc.shown();
    assert!(shown.contains("Track your parcel (track.example.com) · help@shop.example.com\n"), "{shown}");
    assert!(shown.ends_with("[tracking image]"), "{shown}");
    let agents = read.doc.for_agents();
    assert!(agents.contains("Track your parcel <https://track.example.com/c/9f2e>"), "{agents}");
    assert!(agents.contains("[tracking image <https://px.example.com/open.gif?id=1>]"), "{agents}");
    assert_ranges(&read.doc.flat(Links::Host));
}

#[test]
fn a_mails_quoted_part_is_taken_apart_when_asked() {
    let gmail = r#"<div dir="ltr">Sounds good.</div><br><div class="gmail_quote"><div class="gmail_attr">On Mon, Lin wrote:</div><blockquote class="gmail_quote">Can you ship before Friday?</blockquote></div>"#;
    let folded = read(Format::Html, gmail, None, Quotes::Fold);
    assert_eq!(folded.doc.shown(), "Sounds good.");
    assert_eq!(folded.quoted.shown(), "On Mon, Lin wrote:\n\nCan you ship before Friday?");
    assert_eq!(html(gmail).quoted, Doc::default(), "kept whole when not asked");
    let outlook = r#"<p>Yes.</p><hr><div id="divRplyFwdMsg"><b>From:</b> Lin</div><p>Old words</p>"#;
    let folded = read(Format::Html, outlook, None, Quotes::Fold);
    assert_eq!(folded.doc.shown(), "Yes.", "the rule before Outlook's header goes with it");
    assert_eq!(folded.quoted.shown(), "From: Lin\n\nOld words");
    let plain = "<p>Fine by me.</p><p>On Monday, Lin wrote:</p><blockquote><p>Friday?</p></blockquote>";
    let folded = read(Format::Html, plain, None, Quotes::Fold);
    assert_eq!(folded.doc.shown(), "Fine by me.");
    assert_eq!(folded.quoted.shown(), "On Monday, Lin wrote:\n\nFriday?");
    let only = "<blockquote><p>All of it quoted</p></blockquote>";
    let folded = read(Format::Html, only, None, Quotes::Fold);
    assert_eq!(folded.doc.shown(), "All of it quoted", "nothing is folded away when nothing would be left");
    assert!(folded.quoted.is_empty(), "{:?}", folded.quoted);
}

#[test]
fn markdown_comes_to_the_same_blocks() {
    let text = "## Release check\n\n**@Wang** the list, *by Friday*:\n\n1. CI green\n2. Notes, see [draft](https://github.com/example/app/releases)\n\n```shell\ngit revert v0.24.0\n```\n\n- [x] done\n- [ ] not yet\n\n| a | b |\n|---|--:|\n| 1 | 2 |\n\n~~old~~ <script>alert(1)</script>";
    let read = md(text);
    let shown = read.doc.shown();
    assert_eq!(
        shown,
        "Release check\n\n@Wang the list, by Friday:\n\n1. CI green\n2. Notes, see draft (github.com)\n\ngit revert v0.24.0\n\n• ☒ done\n• ☐ not yet\n\na | b\n1 | 2\n\nold"
    );
    assert!(
        read.dropped.iter().any(|said| said == "<script>"),
        "html in markdown is kept to the same part: {:?}",
        read.dropped
    );
    assert!(matches!(&read.doc.blocks[3], Block::Code { lang, .. } if lang == "shell"), "{:?}", read.doc.blocks[3]);
    let flat = read.doc.flat(Links::Host);
    assert_ranges(&flat);
    let strong = flat.lines[1].spans.iter().find(|span| span.marks.contains(Marks::STRONG)).expect("a bold span");
    assert_eq!(&flat.text[strong.range.clone()], "@Wang");
    let quiet = flat.lines[3].spans.iter().find(|span| span.marks.contains(Marks::QUIET)).expect("the host");
    assert_eq!(&flat.text[quiet.range.clone()], " (github.com)");
    assert_eq!(quiet.link, Some(0), "the host opens the link too");
    assert_eq!(flat.links, ["https://github.com/example/app/releases"]);
}

#[test]
fn plain_text_is_shown_as_it_is() {
    for text in ["one line", "two\nlines\n", "  spaced  \n\n\tand tabbed", "<b>not html</b>"] {
        let plain = read(Format::Text, text, None, Quotes::Fold);
        assert_eq!(plain.doc.shown(), text, "{text:?}");
        assert!(plain.quoted.is_empty() && plain.dropped.is_empty(), "{plain:?}");
        let flat = plain.doc.flat(Links::Host);
        assert_eq!(flat.lines.len(), 1, "{flat:?}");
        assert!(flat.lines[0].spans.is_empty(), "{flat:?}");
    }
    assert!(Doc::text("").is_empty(), "no words, no lines");
}

#[test]
fn spaces_are_shown_as_html_shows_them() {
    let read = html("<p>  a \n  <b> b </b>  c <br>  d  </p><p> <br> </p>");
    assert_eq!(read.doc.shown(), "a b c \nd");
}

#[test]
fn without_a_base_a_relative_link_keeps_its_words() {
    let read = html(r#"<p><a href="/x">there</a> and <a href="https://e.com/y">here</a></p><img src="/a.png">"#);
    assert_eq!(read.doc.shown(), "there and here (e.com)");
    assert!(read.dropped.iter().any(|said| said == "a link it cannot complete"), "{:?}", read.dropped);
    assert!(read.dropped.iter().any(|said| said == "an image it cannot complete"), "{:?}", read.dropped);
    let data = html(r#"<img src="data:image/png;base64,AAAA" alt="x"><p>after</p>"#);
    assert_eq!(data.doc.shown(), "after", "data: images are not kept");
}

#[test]
fn too_much_is_cut_and_said() {
    let many = "<p>x</p>".repeat(MOST_BLOCKS + 10);
    let read = html(&many);
    assert_eq!(read.doc.blocks.len(), MOST_BLOCKS + 1, "the most, and the note");
    assert_eq!(read.doc.blocks.last(), Some(&Block::Para(vec![Inline::Text(CUT_NOTE.to_owned())])));
    let long = format!("<p>{}</p><p>end</p>", "é".repeat(MOST_BYTES));
    let read = html(&long);
    let shown = read.doc.shown();
    assert!(shown.ends_with(CUT_NOTE) && !shown.contains("end"), "cut at a character, and said");
    let short = html("<p>short</p>");
    assert_eq!(short.doc.shown(), "short", "a short one is not cut");
}

#[test]
fn deep_nesting_is_laid_flat_and_runs_out_of_nothing() {
    let quotes = format!("{}deep{}", "<blockquote>".repeat(100), "</blockquote>".repeat(100));
    let read = html(&quotes);
    let flat = read.doc.flat(Links::Host);
    assert_eq!(flat.text, "deep");
    assert_eq!(flat.lines[0].quote, MOST_NESTED, "no deeper than the most");
    let lists = format!("{}x{}", "<ul><li>".repeat(100), "</li></ul>".repeat(100));
    let flat = html(&lists).doc.flat(Links::Host);
    assert!(flat.lines.iter().all(|line| line.list <= MOST_NESTED), "{:?}", flat.lines.last());
    let spans = format!("<p>{}words{}</p>", "<span><b>".repeat(5000), "</b></span>".repeat(5000));
    assert!(html(&spans).doc.shown().contains("words"), "very deep inlines are read as their text");
}

#[test]
fn a_flat_line_gives_the_spans_of_its_parts() {
    let flat = html("<table><tr><th>a</th><th><b>bold</b></th></tr><tr><td>1</td><td><a href=\"https://e.com\">e.com</a></td></tr></table>")
        .doc
        .flat(Links::Host);
    assert_ranges(&flat);
    let LineKind::Row { cells, head: true, .. } = &flat.lines[0].kind else {
        panic!("a head row: {:?}", flat.lines[0])
    };
    let spans = Flat::spans_in(&flat.lines[0], &cells[1]);
    assert_eq!(spans, [Span { range: 0..4, marks: Marks::STRONG, link: None }]);
    assert!(Flat::spans_in(&flat.lines[0], &cells[0]).is_empty(), "nothing marked in the first cell");
    assert_eq!(flat.text, "a | bold\n1 | e.com", "a link that names its host is not followed by it");
}

#[test]
fn formats_are_known_by_their_words() {
    assert_eq!(Format::of("text"), Some(Format::Text));
    assert_eq!(Format::of("markdown"), Some(Format::Markdown));
    assert_eq!(Format::of("html"), Some(Format::Html));
    assert_eq!(Format::of("asciidoc"), None);
    assert_eq!(Format::default(), Format::Text);
}

#[test]
fn degenerate_input_gives_nothing_or_its_words() {
    for (text, shown) in [
        ("", ""),
        ("   \n\t ", ""),
        ("<script>x()</script><style>p{}</style>", ""),
        ("<p><b>unclosed <i>both", "unclosed both"),
        ("a < b and c > d", "a < b and c > d"),
        ("<img alt=\"no address\">", ""),
        ("<a>no href</a>", "no href"),
        ("<table></table><ul></ul><blockquote></blockquote>", ""),
        ("</p></div></table>", ""),
    ] {
        let read = html(text);
        assert_eq!(read.doc.shown(), shown, "{text:?}");
        assert_ranges(&read.doc.flat(Links::Host));
        assert_ranges(&read.doc.flat(Links::Full));
    }
    for text in ["", "   ", "#", "```", "- ", "|a|\n|-|", "[x]()", "<"] {
        let read = md(text);
        assert_ranges(&read.doc.flat(Links::Host));
    }
    let folded = read(Format::Html, "", None, Quotes::Fold);
    assert!(folded.doc.is_empty() && folded.quoted.is_empty(), "nothing to fold");
    let odd_base = read(Format::Html, "<a href=\"x\">rel</a>", Some("ftp://e.com/"), Quotes::Keep);
    assert!(odd_base.doc.flat(Links::Host).links.is_empty(), "a base not http(s) makes no link: {:?}", odd_base.doc);
    let cut = format!("{}<p>end</p>", "中".repeat(MOST_BYTES / 3 + 1));
    let flat = read(Format::Text, &cut, None, Quotes::Keep).doc.flat(Links::Host);
    assert_ranges(&flat);
    assert_eq!(flat.text, cut, "plain text is shown whole, as before 0.24");
}

const DIFF: &str = "diff --git a/src/a.rs b/src/a.rs\nindex 1..2 100644\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -10,3 +10,3 @@ fn main() {\n same\n-old\n+new\n+added\n--- a line that was \"-- \"\n\\ No newline at end of file\n@@ -40 +41 @@\n-x\n\\ No newline at end of file\n+y\n";

#[test]
fn a_diff_is_one_code_block_its_text_as_it_came() {
    let got = read(Format::Diff, DIFF, None, Quotes::Fold);
    assert_eq!(
        got.doc.blocks,
        vec![Block::Code { lang: "diff".to_owned(), text: DIFF.trim_end_matches('\n').to_owned() }]
    );
    assert!(got.quoted.is_empty() && got.dropped.is_empty());
    // Copied and given to agents as it is.
    assert_eq!(got.doc.shown(), DIFF.trim_end_matches('\n'));
    assert_eq!(got.doc.for_agents(), DIFF.trim_end_matches('\n'));
    assert_eq!(Format::of("diff"), Some(Format::Diff));
    assert!(read(Format::Diff, "", None, Quotes::Keep).doc.is_empty());
    assert!(is_diff("diff") && is_diff("Patch") && !is_diff("rust"));
}

#[test]
fn a_diff_s_lines_are_numbered_from_its_hunks() {
    use DiffKind::{Added, File, Hunk, Removed, Same};
    let lines = diff_lines(DIFF.trim_end_matches('\n'));
    let got: Vec<(DiffKind, Option<u64>, Option<u64>)> =
        lines.iter().map(|line| (line.kind, line.old, line.new)).collect();
    assert_eq!(
        got,
        vec![
            (File, None, None),
            (File, None, None),
            (File, None, None),
            (File, None, None),
            (Hunk, None, None),
            (Same, Some(10), Some(10)),
            (Removed, Some(11), None),
            (Added, None, Some(11)),
            (Added, None, Some(12)),
            // Inside a hunk's counted lines a "---" line is a removed one, not a file's.
            (Removed, Some(12), None),
            (Same, None, None),
            (Hunk, None, None),
            (Removed, Some(40), None),
            // Within a hunk too, `\ No newline` counts nowhere: y is still the hunk's.
            (Same, None, None),
            (Added, None, Some(41)),
        ]
    );
}

#[test]
fn a_diff_too_long_is_cut_and_says_so_and_bad_hunks_number_nothing() {
    let long = format!("@@ -1,1 +1,1 @@\n{}", "+x\n".repeat(MOST_BYTES / 3 + 10));
    let cut = read(Format::Diff, &long, None, Quotes::Keep);
    assert!(matches!(&cut.doc.blocks[0], Block::Code { lang, text } if lang == "diff" && text.len() <= MOST_BYTES));
    assert_eq!(cut.doc.blocks.last(), Some(&Block::Para(vec![Inline::Text(CUT_NOTE.to_owned())])));
    // Headers that cannot be read leave the lines unnumbered, and nothing panics.
    for bad in ["@@ -a,b +c,d @@\n+x", "@@ -1, +2 @@\n-y", "@@ @@\n x", "@@ -99999999999999999999 +1 @@\n x"] {
        assert!(diff_lines(bad).iter().all(|line| line.old.is_none() && line.new.is_none()), "{bad}");
    }
    // A code block of Markdown named diff stays a code block in that language.
    let md = md("```diff\n-a\n+b\n```");
    assert_eq!(md.doc.blocks, vec![Block::Code { lang: "diff".to_owned(), text: "-a\n+b".to_owned() }]);
}

#[test]
fn a_hunk_at_the_largest_number_numbers_on_to_it_and_still_ends() {
    let lines = diff_lines("@@ -18446744073709551615,2 +18446744073709551615,2 @@\n a\n b\n@@ -1 +1 @@\n c");
    let got: Vec<(DiffKind, Option<u64>, Option<u64>)> =
        lines.iter().map(|line| (line.kind, line.old, line.new)).collect();
    assert_eq!(
        got,
        vec![
            (DiffKind::Hunk, None, None),
            (DiffKind::Same, Some(u64::MAX), Some(u64::MAX)),
            (DiffKind::Same, None, None),
            (DiffKind::Hunk, None, None),
            (DiffKind::Same, Some(1), Some(1)),
        ],
        "no number past the largest; the hunk ends after its two lines"
    );
}

#[test]
fn json_is_laid_out_and_its_parts_are_marked() {
    let got = read(Format::Json, r#"{"name":"a","n":[1,-2.5e3],"ok":true,"none":null}"#, None, Quotes::Keep);
    let Some(Block::Code { lang, text }) = got.doc.blocks.first() else { panic!("a code block: {:?}", got.doc) };
    assert_eq!(lang, "json");
    assert_eq!(
        text, "{\n  \"name\": \"a\",\n  \"n\": [\n    1,\n    -2.5e3\n  ],\n  \"ok\": true,\n  \"none\": null\n}",
        "laid out, the keys in their order, the numbers as written"
    );
    let empty = read(Format::Json, "{\"a\": {}, \"b\": [ ], \"c\": \"x, {y}: [z]\"}", None, Quotes::Keep);
    assert_eq!(empty.doc.shown(), "{\n  \"a\": {},\n  \"b\": [],\n  \"c\": \"x, {y}: [z]\"\n}", "a string as it is");
    let kinds: Vec<(&str, JsonKind)> = json_marks(text).into_iter().map(|(range, kind)| (&text[range], kind)).collect();
    assert_eq!(
        kinds,
        [
            ("\"name\"", JsonKind::Key),
            ("\"a\"", JsonKind::Text),
            ("\"n\"", JsonKind::Key),
            ("1", JsonKind::Number),
            ("-2.5e3", JsonKind::Number),
            ("\"ok\"", JsonKind::Key),
            ("true", JsonKind::Word),
            ("\"none\"", JsonKind::Key),
            ("null", JsonKind::Word),
        ]
    );
    // Not JSON: as it came, marked where it can be; nothing panics.
    let broken = read(Format::Json, "{\"a\": \"unended", None, Quotes::Keep);
    assert_eq!(broken.doc.shown(), "{\"a\": \"unended");
    for odd in ["\"\\", "\"é\\é\"", "{\"k\" : x}", "truth", "-", "\"\\\"\":1"] {
        let marks = json_marks(odd);
        assert!(marks.iter().all(|(range, _)| odd.get(range.clone()).is_some()), "{odd}: {marks:?}");
    }
    assert_eq!(json_marks("{\"k\" : x}")[0].1, JsonKind::Key, "a key before blank space and a colon");
    assert!(json_marks("truth").is_empty(), "a word that is none of the three");
    assert!(read(Format::Json, "  \n", None, Quotes::Keep).doc.is_empty());
    assert_eq!(Format::of("json"), Some(Format::Json));
    assert!(is_json("JSON") && !is_json("jsonl"));
    // A code block of Markdown in json is drawn so too.
    assert_eq!(md("```json\n{}\n```").doc.blocks, vec![Block::Code { lang: "json".to_owned(), text: "{}".to_owned() }]);
}

#[test]
fn json_too_deep_to_lay_out_is_shown_as_it_came_and_soon() {
    // Laid out, 10^10 bytes of indents: given up at 1 MB (about a millisecond), never built.
    let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
    let at = std::time::Instant::now();
    let got = read(Format::Json, &deep, None, Quotes::Keep);
    assert!(at.elapsed() < std::time::Duration::from_secs(5), "given up early: {:?}", at.elapsed());
    assert_eq!(got.doc.shown(), deep, "as it came");
    assert!(json_marks(&deep).is_empty(), "brackets only: nothing to color");
    // Deep, it reads (serde skips a value at any depth) yet laid out it would be gigabytes.
    let reads = format!("{}{}", "[".repeat(5_000), "]".repeat(5_000));
    let at = std::time::Instant::now();
    assert_eq!(read(Format::Json, &reads, None, Quotes::Keep).doc.shown(), reads, "as it came");
    assert!(at.elapsed() < std::time::Duration::from_secs(5), "not laid out to the end: {:?}", at.elapsed());
    let open = "{\"a\": [1, {\"b\": ".repeat(20_000);
    assert_eq!(read(Format::Json, &open, None, Quotes::Keep).doc.shown(), open, "never ended: as it came");
}
