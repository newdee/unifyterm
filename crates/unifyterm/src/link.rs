//! Web addresses in a terminal's words, for Ctrl-click (Cmd-click on macOS) to open them: where one
//! is in a line's text. A link a program writes (OSC 8) is the session's to read; this finds the
//! addresses written as plain words.

use std::ops::Range;

/// The schemes an address may begin with: only the web's (a click opens the browser).
const SCHEMES: [&str; 2] = ["https://", "http://"];

/// Characters that end an address: they are not in one as words write it (`<https://…>`, quotes).
const ENDS: [char; 9] = ['<', '>', '"', '\'', '`', '{', '}', '|', '\\'];

/// Characters an address does not end with, though it may hold them: a sentence's punctuation
/// after it ("see `https://example.com`.").
const NOT_LAST: [char; 8] = ['.', ',', ';', ':', '!', '?', '*', '_'];

/// The web address that holds the character at `at` in `text` (both in characters), as the
/// characters it takes; none when `at` is not in one.
pub(crate) fn address_at(text: &[char], at: usize) -> Option<Range<usize>> {
    addresses(text).into_iter().find(|range| range.contains(&at))
}

/// The web addresses in `text`, as the characters each takes, in order.
pub(crate) fn addresses(text: &[char]) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(start) = next_scheme(text, from) {
        let mut end = start;
        while end < text.len() && !text[end].is_whitespace() && !ENDS.contains(&text[end]) {
            end += 1;
        }
        let end = trimmed(text, start, end);
        let scheme =
            SCHEMES.iter().map(|scheme| scheme.chars().count()).find(|length| starts_with(text, start, *length));
        // A scheme with nothing after it is no address.
        if scheme.is_some_and(|length| end > start + length) {
            found.push(start..end);
        }
        from = end.max(start + 1);
    }
    found
}

/// Where the next scheme begins at or after `from`.
fn next_scheme(text: &[char], from: usize) -> Option<usize> {
    (from..text.len()).find(|at| SCHEMES.iter().any(|scheme| starts_with(text, *at, scheme.chars().count())))
}

/// Whether `text` at `at` begins with a scheme `length` characters long (case aside).
fn starts_with(text: &[char], at: usize, length: usize) -> bool {
    SCHEMES.iter().filter(|scheme| scheme.chars().count() == length).any(|scheme| {
        text.get(at..at + length)
            .is_some_and(|got| got.iter().zip(scheme.chars()).all(|(a, b)| a.to_ascii_lowercase() == b))
    })
}

/// Where an address from `start` to `end` really ends: a sentence's punctuation after it is not
/// in it, nor a closing bracket it did not open (`(see https://example.com)`).
fn trimmed(text: &[char], start: usize, mut end: usize) -> usize {
    loop {
        let Some(&last) = end.checked_sub(1).filter(|at| *at >= start).map(|at| &text[at]) else { return end };
        let opened = |open: char, close: char| {
            let words = &text[start..end];
            words.iter().filter(|c| **c == open).count() >= words.iter().filter(|c| **c == close).count()
        };
        let drop = NOT_LAST.contains(&last) || (last == ')' && !opened('(', ')')) || (last == ']' && !opened('[', ']'));
        if !drop {
            return end;
        }
        end -= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str) -> Vec<String> {
        let chars: Vec<char> = text.chars().collect();
        addresses(&chars).into_iter().map(|range| chars[range].iter().collect()).collect()
    }

    #[test]
    fn web_addresses_are_found_without_the_words_around_them() {
        assert_eq!(found("see https://example.com/a?b=1#c now"), ["https://example.com/a?b=1#c"]);
        assert_eq!(found("http://x.org, and https://y.org."), ["http://x.org", "https://y.org"], "punctuation after");
        assert_eq!(found("(see https://example.com)"), ["https://example.com"], "a bracket it did not open");
        assert_eq!(
            found("https://en.wikipedia.org/wiki/Rust_(programming_language)"),
            ["https://en.wikipedia.org/wiki/Rust_(programming_language)"],
            "one it opened stays"
        );
        assert_eq!(found("<https://example.com/x>"), ["https://example.com/x"]);
        assert_eq!(found("\"https://example.com\""), ["https://example.com"]);
        assert_eq!(found("HTTPS://EXAMPLE.COM"), ["HTTPS://EXAMPLE.COM"], "case aside");
        assert_eq!(found("链接：https://例子.中国/路径 后"), ["https://例子.中国/路径"], "words of any script");
    }

    #[test]
    fn what_is_not_a_web_address_is_not_found() {
        assert!(found("https:// alone").is_empty(), "a scheme with nothing after it");
        assert!(found("ftp://x.org file:///c/x mailto:a@b.c").is_empty(), "only the web's");
        assert_eq!(found("no address here"), Vec::<String>::new());
        assert_eq!(found(""), Vec::<String>::new());
        assert!(found("https://.").is_empty(), "nothing left once trimmed");
    }

    #[test]
    fn the_address_at_a_character_is_the_one_that_holds_it() {
        let chars: Vec<char> = "a https://x.org b https://y.org".chars().collect();
        assert_eq!(address_at(&chars, 2), Some(2..15));
        assert_eq!(address_at(&chars, 14), Some(2..15), "its last character");
        assert_eq!(address_at(&chars, 15), None, "the space after it");
        assert_eq!(address_at(&chars, 20), Some(18..31));
        assert_eq!(address_at(&chars, 0), None);
        assert_eq!(address_at(&chars, 99), None);
    }
}
