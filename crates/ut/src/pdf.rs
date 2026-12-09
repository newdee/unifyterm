//! PDF files for `ut view` and `ut md`: the pages are drawn by the shared crate `unifyterm-pdf`
//! (hayro), the text read here by pdf-inspector, as markdown. Both are pure Rust: nothing is
//! installed or fetched, and nothing leaves the machine. A scanned page has no text for `ut md`.

use unifyterm_pdf::unless_it_panics;
pub(crate) use unifyterm_pdf::{PageList, draw, is_pdf};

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
}
