//! PDF files, for `ut view` (its pages as pictures, drawn by hayro) and `ut md`
//! (its text as markdown, read by pdf-inspector). Both are pure Rust: nothing is
//! installed or fetched, and nothing leaves the machine.
//!
//! What they cannot do: a page whose fonts are not in the file and are not one
//! of PDF's 14 standard fonts (most often CJK text in a file made without its
//! fonts) is drawn with a standard font, so those characters are missing; a
//! scanned page has no text for `ut md`.

use std::collections::BTreeSet;
use std::ops::ControlFlow;

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::{LoadPdfError, Pdf};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};
use image::DynamicImage;

/// What a PDF starts with. The format lets other bytes come before it (within 1024), but a
/// file is taken for a PDF only when it starts with it: markdown that writes `%PDF-1.7` near
/// its top, or a picture that has it in its notes, stays what it is.
const HEADER: &[u8] = b"%PDF-";
/// A page is drawn at most this many times its size (points to pixels), at least this small.
const MOST_SCALE: f32 = 4.0;
const LEAST_SCALE: f32 = 0.25;
/// The longest side of a drawn page, in pixels: a poster of a page does not take all the memory.
const MOST_SIDE: f32 = 8192.0;

/// Whether `bytes` are a PDF file (by its header, not by its name).
pub(crate) fn is_pdf(bytes: &[u8]) -> bool {
    bytes.trim_ascii_start().starts_with(HEADER)
}

/// `work` done, or `None` when it panicked: hayro and pdf-inspector may on a broken file (as
/// hayro's own notes say), and that is a file this cannot read, said as such, not a crash.
fn unless_it_panics<T>(work: impl FnOnce() -> T) -> Option<T> {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).ok();
    std::panic::set_hook(hook);
    done
}

/// The pages asked for, as written: `all`, or numbers from 1 and ranges, with commas (`1,3-5`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PageList {
    All,
    Ranges(Ranges),
}

/// Ranges of pages, `first <= last`, both from 1; never empty (made only by `PageList::parse`
/// and `PageList::first`, which hold to that). Kept as ranges, not pages: `1-4000000000` is a
/// mistake to name, not four billion numbers to hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Ranges(Vec<(u32, u32)>);

impl PageList {
    /// The first page: what is shown when no pages are asked for.
    pub(crate) fn first() -> Self {
        Self::Ranges(Ranges(vec![(1, 1)]))
    }

    /// The list `text` writes, or `None` when it writes none.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        if text.eq_ignore_ascii_case("all") {
            return Some(Self::All);
        }
        let page = |word: &str| word.trim().parse::<u32>().ok().filter(|number| *number > 0);
        let ranges = text
            .split(',')
            .map(|part| match part.split_once('-') {
                Some((first, last)) => Some((page(first)?, page(last)?)).filter(|(first, last)| first <= last),
                None => page(part).map(|number| (number, number)),
            })
            .collect::<Option<Vec<_>>>()?;
        (!ranges.is_empty()).then_some(Self::Ranges(Ranges(ranges)))
    }

    /// The pages of a document of `count` pages, from 0, in order and each once; or the
    /// first page asked for (from 1) that it does not have.
    pub(crate) fn of(&self, count: usize) -> Result<Vec<usize>, u32> {
        let Self::Ranges(Ranges(ranges)) = self else { return Ok((0..count).collect()) };
        let mut pages = BTreeSet::new();
        for &(first, last) in ranges {
            let past = |page: u32| usize::try_from(page).map_or(true, |page| page > count);
            if past(first) {
                return Err(first);
            }
            if past(last) {
                return Err(u32::try_from(count).unwrap_or(u32::MAX).saturating_add(1));
            }
            pages.extend((first..=last).filter_map(|page| usize::try_from(page - 1).ok()));
        }
        Ok(pages.into_iter().collect())
    }
}

/// A page of a PDF as a picture.
pub(crate) struct DrawnPage {
    /// Its number, from 0.
    pub(crate) index: usize,
    /// How many pages the document has.
    pub(crate) count: usize,
    pub(crate) picture: DynamicImage,
}

/// Why a PDF's pages were not drawn.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Undrawn {
    /// It needs a password.
    Locked,
    /// It is no PDF this can read.
    Unreadable,
    /// It has no pages.
    Empty,
    /// It has `count` pages, and not this one (from 1).
    NoPage { page: u32, count: usize },
}

impl std::fmt::Display for Undrawn {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Locked => write!(formatter, "the PDF needs a password, which this cannot take"),
            Self::Unreadable => write!(formatter, "not a PDF this can read"),
            Self::Empty => write!(formatter, "the PDF has no pages"),
            Self::NoPage { page, count } => {
                write!(formatter, "it has {count} page{}, no page {page}", if *count == 1 { "" } else { "s" })
            }
        }
    }
}

/// The pages of the PDF `bytes` that `wanted` names, each drawn `pixels` wide on white and
/// given to `each` before the next is drawn: one page's picture is held at a time, however
/// many are asked for (`--pages all` of a long book). `each` stops the drawing with `Break`.
/// Only hayro's own work is guarded against panics: one in `each` is a bug of this program,
/// not a broken file, and is not said to be one.
pub(crate) fn draw(
    bytes: Vec<u8>,
    wanted: &PageList,
    pixels: u32,
    mut each: impl FnMut(DrawnPage) -> ControlFlow<()>,
) -> Result<(), Undrawn> {
    let pdf = unless_it_panics(|| Pdf::new(bytes)).ok_or(Undrawn::Unreadable)?.map_err(|error| match error {
        LoadPdfError::Decryption(_) => Undrawn::Locked,
        LoadPdfError::Invalid => Undrawn::Unreadable,
    })?;
    let all = unless_it_panics(|| pdf.pages()).ok_or(Undrawn::Unreadable)?;
    let count = all.len();
    if count == 0 {
        return Err(Undrawn::Empty);
    }
    let chosen = wanted.of(count).map_err(|page| Undrawn::NoPage { page, count })?;
    let cache = RenderCache::new();
    let interpreter = InterpreterSettings::default();
    for index in chosen {
        let Some(page) = all.get(index) else { continue };
        let picture =
            unless_it_panics(|| draw_page(page, &cache, &interpreter, pixels)).flatten().ok_or(Undrawn::Unreadable)?;
        if each(DrawnPage { index, count, picture }).is_break() {
            break;
        }
    }
    Ok(())
}

/// `page` drawn `pixels` wide on white; `None` if hayro's pixels do not make a picture.
fn draw_page<'a>(
    page: &'a hayro::hayro_syntax::page::Page<'a>,
    cache: &RenderCache<'a>,
    interpreter: &InterpreterSettings,
    pixels: u32,
) -> Option<DynamicImage> {
    let (width, height) = page.render_dimensions();
    let scale = scale(width, height, pixels);
    let pixmap = hayro::render(
        page,
        cache,
        interpreter,
        &RenderSettings::default(),
        &PixmapSettings { x_scale: scale, y_scale: scale, bg_color: WHITE },
    );
    // On a white ground every pixel is opaque, so hayro's premultiplied colors are the colors.
    let picture = image::RgbaImage::from_raw(
        u32::from(pixmap.width()),
        u32::from(pixmap.height()),
        pixmap.data_as_u8_slice().to_vec(),
    )?;
    Some(DynamicImage::ImageRgba8(picture))
}

/// How much larger than its size (in points) a page `width` × `height` is drawn to be `pixels` wide.
fn scale(width: f32, height: f32, pixels: u32) -> f32 {
    #[expect(clippy::cast_precision_loss, clippy::as_conversions, reason = "a width in pixels: far below 2^24")]
    let wanted = pixels as f32 / width.max(1.0);
    let room = MOST_SIDE / width.max(height).max(1.0);
    // The room in memory comes last: it wins over the least scale.
    wanted.clamp(LEAST_SCALE, MOST_SCALE).min(room)
}

/// The text of the PDF `bytes`, as markdown, page by page (as smep imports a PDF): a page
/// without text that can be read is said to be one, not left out: a picture of a page (a
/// scan, as pdf-inspector's detection finds them) or text whose font does not decode (as its
/// extraction marks it). A document with no text at all is an error.
pub(crate) fn markdown(bytes: &[u8]) -> Result<String, String> {
    let said = |error: pdf_inspector::PdfError| match error {
        pdf_inspector::PdfError::Encrypted => "the PDF needs a password, which this cannot take".to_owned(),
        other => format!("not a PDF this can read: {other}"),
    };
    let unreadable = || "not a PDF this can read".to_owned();
    let read = unless_it_panics(|| pdf_inspector::extract_pages_markdown_mem(bytes, None))
        .ok_or_else(unreadable)?
        .map_err(said)?;
    // Pages from 1 that are pictures.
    let pictures = unless_it_panics(|| pdf_inspector::detect_pdf_mem(bytes))
        .ok_or_else(unreadable)?
        .map_err(said)?
        .pages_needing_ocr;
    let mut parts = Vec::new();
    let mut any = false;
    for page in &read.pages {
        let text = page.markdown.trim();
        if unreadable_page(page, &pictures) {
            parts.push(format!("> Page {} has no text to read (a scan?): 'ut view' shows it.", page.page + 1));
        } else if !text.is_empty() {
            parts.push(text.to_owned());
            any = true;
        }
    }
    if !any {
        return Err("the PDF has no text to read (scanned pages?): 'ut view' shows its pages".to_owned());
    }
    let mut text = parts.join("\n\n");
    text.push('\n');
    Ok(text)
}

/// Whether `page` (its number from 0) has no text to read: its extraction marks it (text that
/// does not decode), or it gave no text and detection lists it among the pictures (`pictures`:
/// pages from 1).
fn unreadable_page(page: &pdf_inspector::PageMarkdown, pictures: &[u32]) -> bool {
    page.needs_ocr || (page.markdown.trim().is_empty() && pictures.contains(&(page.page + 1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pdf_is_known_by_its_header() {
        assert!(is_pdf(b"%PDF-1.7\n..."));
        assert!(is_pdf(b"\r\n %PDF-1.4"), "after blank space");
        assert!(!is_pdf(b"# Formats\n\nA PDF file starts with %PDF-1.7.\n"), "markdown about PDF is markdown");
        assert!(!is_pdf(b"\x89PNG"));
        assert!(!is_pdf(b""));
    }

    #[test]
    fn a_page_without_text_is_named_by_its_number_from_1() {
        let page = |page: u32, markdown: &str| pdf_inspector::PageMarkdown {
            page,
            markdown: markdown.to_owned(),
            needs_ocr: false,
            ocr_reason: None,
        };
        assert!(unreadable_page(&page(1, " \n"), &[2]), "the second page, listed as 2");
        assert!(!unreadable_page(&page(1, ""), &[1]), "page 1 listed is not the second page");
        assert!(!unreadable_page(&page(0, ""), &[]), "a blank page nobody lists is just blank");
        assert!(!unreadable_page(&page(0, "words"), &[1]), "a listed page that gave text is read");
        let garbled = pdf_inspector::PageMarkdown { needs_ocr: true, ..page(0, "x?#") };
        assert!(unreadable_page(&garbled, &[]), "text that does not decode");
    }

    #[test]
    fn a_panic_is_an_answer_not_a_crash() {
        assert_eq!(unless_it_panics(|| 7), Some(7));
        let none: Option<()> = unless_it_panics(|| panic!("a broken file"));
        assert_eq!(none, None);
        assert_eq!(unless_it_panics(|| 8), Some(8), "the hook is back and later work is answered");
    }

    #[test]
    fn page_lists_are_read_and_held_to_the_document() {
        assert_eq!(PageList::parse("all"), Some(PageList::All));
        assert_eq!(PageList::parse("3"), Some(PageList::Ranges(Ranges(vec![(3, 3)]))));
        assert_eq!(PageList::parse("1, 3-5"), Some(PageList::Ranges(Ranges(vec![(1, 1), (3, 5)]))));
        assert_eq!(PageList::first().of(9), Ok(vec![0]));
        for wrong in ["", "0", "5-3", "a", "1,", "-2", "1-"] {
            assert_eq!(PageList::parse(wrong), None, "{wrong:?}");
        }
        let list = |text: &str| PageList::parse(text).expect("a list");
        assert_eq!(list("3-4,1,4").of(5), Ok(vec![0, 2, 3]), "in order, each once, from 0");
        assert_eq!(list("all").of(3), Ok(vec![0, 1, 2]));
        assert_eq!(list("all").of(0), Ok(vec![]));
        assert_eq!(list("2,7").of(5), Err(7));
        assert_eq!(list("4-4000000000").of(5), Err(6), "the first page past the end, without holding the range");
    }

    #[test]
    fn pages_are_drawn_to_the_width_within_limits() {
        // A4 is 595 × 842 points.
        assert!((scale(595.0, 842.0, 1190) - 2.0).abs() < 0.01);
        assert!((scale(595.0, 842.0, 100_000) - MOST_SCALE).abs() < f32::EPSILON, "never more than 4 times");
        assert!((scale(595.0, 842.0, 1) - LEAST_SCALE).abs() < f32::EPSILON);
        assert!(scale(14_400.0, 14_400.0, 100_000) * 14_400.0 <= MOST_SIDE, "a poster stays within memory");
        assert!(scale(100_000.0, 100_000.0, 1) * 100_000.0 <= MOST_SIDE, "even below the least scale");
    }
}
