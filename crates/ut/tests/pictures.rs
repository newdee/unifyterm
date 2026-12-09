//! `ut view` and `ut md` print the same text on every system: their text
//! modes on a fixed picture and a fixed document, compared byte for byte
//! with `tests/golden/pictures.txt` (`UT_BLESS=1` writes it anew).

use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

/// The test picture: 64 × 64, four colored quarters and a white diagonal (as in `src/view.rs`).
fn picture(path: &Path) {
    let image = image::RgbaImage::from_fn(64, 64, |x, y| {
        if x == y || x + 1 == y {
            return image::Rgba([255, 255, 255, 255]);
        }
        match (x < 32, y < 32) {
            (true, true) => image::Rgba([220, 40, 40, 255]),
            (false, true) => image::Rgba([40, 200, 60, 255]),
            (true, false) => image::Rgba([40, 80, 220, 255]),
            (false, false) => image::Rgba([230, 210, 40, 255]),
        }
    });
    image.save(path).expect("write the picture");
}

const DOCUMENT: &str = "# UnifyTerm

One terminal for *Windows*, **macOS** and Linux, with `ut` commands and a history you can search as you type.

## Lists

- built-in commands
- a history
  - with candidates
1. first
2. second

> Quotes are indented with a bar.

| command | 中文 | runs |
|:--------|:----:|-----:|
| cat     | 是   | 1    |
| jq      | 是   | 12   |

```
ut view photo.png
```

- [x] done
- [ ] to do

See [the plan](docs/plan.md) and ![a picture](a.png).

---
";

fn ut(dir: &Path, words: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_ut"))
        .args(words)
        .current_dir(dir)
        .env("UT_NO_GLOB", "1")
        .output()
        .expect("run ut");
    assert!(output.status.success(), "{words:?}: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).expect("text")
}

#[test]
fn text_pictures_and_markdown_are_the_same_everywhere() {
    let dir = tempfile::tempdir().expect("a directory");
    picture(&dir.path().join("picture.png"));
    std::fs::write(dir.path().join("doc.md"), DOCUMENT).expect("write the document");
    let mut record = String::new();
    for (name, words) in [
        ("view --mode ascii --width 40", &["view", "--mode", "ascii", "--width", "40", "picture.png"][..]),
        ("view --mode braille --width 40", &["view", "--mode", "braille", "--width", "40", "picture.png"]),
        ("view --mode half --width 16", &["view", "--mode", "half", "--width", "16", "picture.png"]),
        ("view (a pipe: ascii, 80 columns at most, no wider than the picture)", &["view", "picture.png"]),
        ("md --width 60 (a pipe: no styles)", &["md", "--width", "60", "doc.md"]),
        ("md --width 60 --color=always", &["md", "--width", "60", "--color=always", "doc.md"]),
    ] {
        writeln!(record, "=== {name}").expect("writing to a String");
        for line in ut(dir.path(), words).split_inclusive('\n') {
            writeln!(record, "{}", line.escape_default()).expect("writing to a String");
        }
    }
    let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/pictures.txt");
    if std::env::var_os("UT_BLESS").is_some() {
        std::fs::write(&golden, &record).expect("write the record");
        return;
    }
    let kept = std::fs::read_to_string(&golden).expect("the record; write it with UT_BLESS=1").replace("\r\n", "\n");
    if kept != record {
        let differing: Vec<&str> = kept
            .split("=== ")
            .zip(record.split("=== "))
            .filter(|(was, is)| was != is)
            .map(|(_, is)| is.lines().next().unwrap_or(""))
            .collect();
        panic!("differs from the record: {differing:?}");
    }
}

#[test]
fn the_same_picture_twice_is_the_same_text() {
    let dir = tempfile::tempdir().expect("a directory");
    picture(&dir.path().join("picture.png"));
    let one = ut(dir.path(), &["view", "--mode", "braille", "picture.png"]);
    let two = ut(dir.path(), &["view", "--mode", "braille", "picture.png"]);
    assert_eq!(one, two);
}

/// A PDF written by hand (as smep's tests write one): each page a content stream on
/// US Letter (612 × 792 points), the font Helvetica (one of the 14 every reader has) as
/// `/F1`, and a 2 × 2 picture as `/Im1` (its pixels in hex, so the file stays text).
fn pdf(pages: &[&str]) -> Vec<u8> {
    let font = 3 + 2 * pages.len();
    let picture = font + 1;
    let kids: Vec<String> = (0..pages.len()).map(|n| format!("{} 0 R", 3 + 2 * n)).collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), pages.len()),
    ];
    for (n, content) in pages.iter().enumerate() {
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents {} 0 R /Resources << /Font << /F1 {font} 0 R >> /XObject << /Im1 {picture} 0 R >> >> >>",
            4 + 2 * n
        ));
        objects.push(format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()));
    }
    objects.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned());
    let pixels = "2E86DE2E86DE2E86DE2E86DE>";
    objects.push(format!(
        "<< /Type /XObject /Subtype /Image /Width 2 /Height 2 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /ASCIIHexDecode /Length {} >>\nstream\n{pixels}\nendstream",
        pixels.len()
    ));
    let mut out = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    for (n, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        writeln!(out, "{} 0 obj\n{object}\nendobj", n + 1).expect("writing to a String");
    }
    let xref = out.len();
    writeln!(out, "xref\n0 {}\n0000000000 65535 f ", objects.len() + 1).expect("writing to a String");
    for offset in offsets {
        writeln!(out, "{offset:010} 00000 n ").expect("writing to a String");
    }
    writeln!(out, "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF", objects.len() + 1)
        .expect("writing to a String");
    out.into_bytes()
}

/// Two pages: the top half red with a line of text under it, then all blue.
fn two_pages(path: &Path) {
    let first = "1 0 0 rg 0 396 612 396 re f 0 g BT /F1 24 Tf 72 200 Td (Hello from UnifyTerm) Tj ET";
    let second = "0 0 1 rg 0 0 612 792 re f";
    std::fs::write(path, pdf(&[first, second])).expect("write the PDF");
}

fn run(dir: &Path, words: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_ut")).args(words).current_dir(dir).env("UT_NO_GLOB", "1").output().expect("run ut")
}

#[test]
fn a_pdf_s_pages_are_pictures_and_its_text_is_markdown() {
    let dir = tempfile::tempdir().expect("a directory");
    two_pages(&dir.path().join("doc.pdf"));
    // The first page by default: a header naming it (there are two), red on top, white below.
    let first = ut(dir.path(), &["view", "--mode", "half", "--width", "20", "doc.pdf"]);
    assert!(first.starts_with("page 1 of 2\n"), "{first:?}");
    assert!(first.contains("38;2;255;0;0;48;2;255;0;0m▀"), "a red cell inside the red half");
    assert!(first.contains("38;2;255;255;255;48;2;255;255;255m▀"), "a white cell on the white ground");
    assert!(!first.contains("page 2"), "only the first page unless asked");
    let rows = first.lines().count() - 1;
    assert_eq!(rows, 13, "20 pixels across, 792/612 as tall: 26 pixels, 2 a cell");
    // Pages asked for: each once, in order, under its header.
    let both = ut(dir.path(), &["view", "--mode", "half", "--width", "20", "--pages", "2,1-2", "doc.pdf"]);
    let headers: Vec<&str> = both.lines().filter(|line| line.starts_with("page ")).collect();
    assert_eq!(headers, ["page 1 of 2", "page 2 of 2"]);
    assert!(
        both.split("page 2 of 2\n").nth(1).expect("page 2").contains("38;2;0;0;255;48;2;0;0;255m▀"),
        "page 2 is blue"
    );
    // A pipe gets the ASCII picture, as for a picture file.
    let piped = ut(dir.path(), &["view", "--pages", "all", "doc.pdf"]);
    assert!(piped.lines().filter(|line| !line.starts_with("page ")).all(str::is_ascii));
    // The text, as markdown, for reading and searching.
    let text = ut(dir.path(), &["md", "doc.pdf"]);
    assert!(text.contains("Hello from UnifyTerm"), "{text:?}");
    // A page that is a picture (a scan) is said to be one, not left out; its picture is drawn.
    let scan = "q 612 0 0 792 0 0 cm /Im1 Do Q";
    let words = "BT /F1 24 Tf 72 700 Td (Text on page two) Tj ET";
    std::fs::write(dir.path().join("scan.pdf"), pdf(&[scan, words])).expect("write");
    let text = ut(dir.path(), &["md", "scan.pdf"]);
    assert!(text.contains("Page 1 has no text to read") && text.contains("Text on page two"), "{text:?}");
    assert!(!text.contains("Page 2 has no text"), "{text:?}");
    let drawn = ut(dir.path(), &["view", "--mode", "half", "--width", "8", "--pages", "1", "scan.pdf"]);
    assert!(drawn.contains("38;2;46;134;222;48;2;46;134;222m▀"), "the scan's color: {drawn:?}");
    // The same file twice: the same pictures.
    assert_eq!(first, ut(dir.path(), &["view", "--mode", "half", "--width", "20", "doc.pdf"]));
}

#[test]
fn pdf_mistakes_are_named() {
    let dir = tempfile::tempdir().expect("a directory");
    two_pages(&dir.path().join("doc.pdf"));
    picture(&dir.path().join("picture.png"));
    std::fs::write(dir.path().join("broken.pdf"), "%PDF-1.4\nnothing more").expect("write");
    std::fs::write(dir.path().join("blank.pdf"), pdf(&["0 0 1 rg 0 0 612 792 re f"])).expect("write");
    let said = |output: &std::process::Output| String::from_utf8_lossy(&output.stderr).into_owned();
    let past = run(dir.path(), &["view", "--pages", "3", "doc.pdf"]);
    assert_eq!(past.status.code(), Some(1));
    assert!(said(&past).contains("it has 2 pages, no page 3"), "{}", said(&past));
    let range = run(dir.path(), &["view", "--pages", "2-9", "doc.pdf"]);
    assert!(said(&range).contains("no page 3"), "the first page it does not have: {}", said(&range));
    for wrong in ["0", "3-1", "x", ""] {
        assert_eq!(run(dir.path(), &["view", "--pages", wrong, "doc.pdf"]).status.code(), Some(2), "{wrong:?}");
    }
    let not_pdf = run(dir.path(), &["view", "--pages", "1", "picture.png"]);
    assert_eq!(not_pdf.status.code(), Some(2));
    assert!(said(&not_pdf).contains("--pages is for a PDF"));
    let broken = run(dir.path(), &["view", "broken.pdf"]);
    assert_eq!(broken.status.code(), Some(1));
    assert!(said(&broken).contains("not a PDF this can read"), "{}", said(&broken));
    assert_eq!(run(dir.path(), &["md", "broken.pdf"]).status.code(), Some(1));
    let blank = run(dir.path(), &["md", "blank.pdf"]);
    assert_eq!(blank.status.code(), Some(1));
    assert!(said(&blank).contains("no text to read"), "{}", said(&blank));
    assert!(run(dir.path(), &["view", "blank.pdf"]).status.success(), "a page without text is still a picture");
}

#[test]
fn mistakes_are_named() {
    let dir = tempfile::tempdir().expect("a directory");
    std::fs::write(dir.path().join("not.png"), "text").expect("write");
    let run = |words: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ut")).args(words).current_dir(dir.path()).output().expect("run ut")
    };
    let missing = run(&["view", "none.png"]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("none.png"));
    let bad = run(&["view", "not.png"]);
    assert_eq!(bad.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&bad.stderr).contains("not a picture"));
    assert_eq!(run(&["view", "--mode", "x", "not.png"]).status.code(), Some(2));
    assert_eq!(run(&["md", "--width", "5"]).status.code(), Some(2));
}
