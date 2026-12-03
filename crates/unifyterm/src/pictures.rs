//! Images named in messages: fetched in the background when the settings' `[images]` or a click
//! lets it, and kept in memory while the window is open.
//!
//! Only `https` is fetched, at most [`MOST_BYTES`], within [`WAIT`]; only PNG, JPEG, GIF and WebP
//! no larger than [`MOST_SIDE`] each way are kept. Nothing about the person is sent: the address,
//! and `unifyterm/VERSION` as the program.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use gpui::{Image, ImageFormat};

/// The most of an image read.
const MOST_BYTES: u64 = 5 << 20;
/// How long a fetch may take.
const WAIT: Duration = Duration::from_secs(10);
/// The widest and tallest image kept, in pixels.
const MOST_SIDE: u32 = 8000;
/// How many images are kept; past it, those done are let go.
const MOST_KEPT: usize = 200;
/// How many images are fetched at once; the others wait their turn.
const AT_ONCE: usize = 4;

/// The fetches under way, and what tells one waiting that a turn is free.
static FETCHING: (Mutex<usize>, Condvar) = (Mutex::new(0), Condvar::new());

/// A turn to fetch, given back when dropped.
struct Turn;

impl Turn {
    fn take() -> Self {
        let (fetching, freed) = &FETCHING;
        let mut fetching = fetching.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        while *fetching >= AT_ONCE {
            fetching = freed.wait(fetching).unwrap_or_else(std::sync::PoisonError::into_inner);
        }
        *fetching += 1;
        Self
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        let (fetching, freed) = &FETCHING;
        *fetching.lock().unwrap_or_else(std::sync::PoisonError::into_inner) -= 1;
        freed.notify_one();
    }
}

/// An image, as far as the window has it.
#[derive(Debug, Clone)]
pub(crate) enum Picture {
    /// Not asked for.
    Wait,
    Loading,
    Ready(Got),
    /// Why it could not be had.
    Failed(String),
}

/// An image had, with its size in pixels.
#[derive(Debug, Clone)]
pub(crate) struct Got {
    pub(crate) image: Arc<Image>,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

/// The images asked for, by address.
#[derive(Debug, Default)]
pub(crate) struct Pictures {
    got: HashMap<String, Picture>,
}

impl Pictures {
    pub(crate) fn look(&self, src: &str) -> Picture {
        self.got.get(src).cloned().unwrap_or(Picture::Wait)
    }

    /// Whether `src` is to be fetched now: not asked for, or it failed. It is loading from now.
    pub(crate) fn begin(&mut self, src: &str) -> bool {
        if matches!(self.got.get(src), Some(Picture::Loading | Picture::Ready(_))) {
            return false;
        }
        if self.got.len() >= MOST_KEPT {
            self.got.retain(|_, picture| matches!(picture, Picture::Loading));
        }
        self.got.insert(src.to_owned(), Picture::Loading);
        true
    }

    pub(crate) fn end(&mut self, src: &str, got: Result<Got, String>) {
        self.got.insert(src.to_owned(), got.map_or_else(Picture::Failed, Picture::Ready));
    }
}

/// The image at `src`, fetched on a thread of its own, [`AT_ONCE`] at a time. A fetch waits on
/// the network up to [`WAIT`]: on the window's background threads (on Linux as many as the cores)
/// many would hold up all else that runs there, a mail being sent among it.
pub(crate) async fn fetch_apart(src: String) -> Result<Got, String> {
    let (answer, answered) = smol::channel::bounded(1);
    std::thread::Builder::new()
        .name("picture".to_owned())
        .spawn(move || {
            let _turn = Turn::take();
            // The view may be gone: then no one waits for the answer.
            let _ = answer.send_blocking(fetch(&src));
        })
        .map_err(|error| error.to_string())?;
    answered.recv().await.map_err(|_| "the fetch ended without an answer".to_owned())?
}

/// The image at `src`, fetched and checked.
fn fetch(src: &str) -> Result<Got, String> {
    if !src.starts_with("https://") {
        return Err("only https is fetched".to_owned());
    }
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(WAIT)).build().into();
    let mut answer = agent
        .get(src)
        .header("User-Agent", concat!("unifyterm/", env!("CARGO_PKG_VERSION")))
        .call()
        .map_err(|error| error.to_string())?;
    let bytes = answer.body_mut().with_config().limit(MOST_BYTES).read_to_vec().map_err(|error| match error {
        ureq::Error::BodyExceedsLimit(_) => "larger than 5 MB".to_owned(),
        other => other.to_string(),
    })?;
    image_of(bytes)
}

/// Bytes as an image the window draws, if they are one of the kinds kept and not too large.
fn image_of(bytes: Vec<u8>) -> Result<Got, String> {
    let reader =
        image::ImageReader::new(Cursor::new(&bytes)).with_guessed_format().map_err(|error| error.to_string())?;
    let format = match reader.format() {
        Some(image::ImageFormat::Png) => ImageFormat::Png,
        Some(image::ImageFormat::Jpeg) => ImageFormat::Jpeg,
        Some(image::ImageFormat::Gif) => ImageFormat::Gif,
        Some(image::ImageFormat::WebP) => ImageFormat::Webp,
        _ => return Err("not a PNG, JPEG, GIF or WebP image".to_owned()),
    };
    let (width, height) = reader.into_dimensions().map_err(|error| error.to_string())?;
    if width > MOST_SIDE || height > MOST_SIDE {
        return Err(format!("{width}×{height} is larger than {MOST_SIDE} each way"));
    }
    Ok(Got { image: Arc::new(Image::from_bytes(format, bytes)), width, height })
}

/// The size to draw an image of `width` × `height` pixels at: as it is, or made smaller, its
/// shape kept, to be no wider than `widest` and no taller than `tallest`.
///
/// Both sides are given to the element: GPUI's `img` takes the image's width as its own, and the
/// layout then makes the height follow it past any `max_h`.
pub(crate) fn fitted(width: u32, height: u32, widest: f32, tallest: f32) -> (f32, f32) {
    // Past 65535 pixels a side is taken as that: no image kept is so large (`MOST_SIDE`).
    let side = |pixels: u32| u16::try_from(pixels.max(1)).map_or(f32::from(u16::MAX), f32::from);
    let (width, height) = (side(width), side(height));
    let scale = (widest.max(1.) / width).min(tallest.max(1.) / height).min(1.);
    (width * scale, height * scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = Vec::new();
        image::RgbaImage::new(width, height)
            .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
            .expect("a png is written");
        bytes
    }

    #[test]
    fn only_images_of_the_kinds_kept_and_not_too_large_are_kept() {
        assert!(image_of(png(3, 2)).is_ok(), "a small png");
        assert_eq!(
            image_of(b"<html>not an image</html>".to_vec()).err().as_deref(),
            Some("not a PNG, JPEG, GIF or WebP image")
        );
        let wide = image_of(png(MOST_SIDE + 1, 1)).err().unwrap_or_default();
        assert!(wide.contains("larger than"), "{wide}");
    }

    #[test]
    fn an_image_is_fetched_once_and_again_only_after_it_failed() {
        let mut pictures = Pictures::default();
        assert!(matches!(pictures.look("https://e.com/a.png"), Picture::Wait), "not asked for");
        assert!(pictures.begin("https://e.com/a.png"), "fetched");
        assert!(!pictures.begin("https://e.com/a.png"), "not twice while loading");
        pictures.end("https://e.com/a.png", Err("timed out".to_owned()));
        assert!(
            matches!(pictures.look("https://e.com/a.png"), Picture::Failed(why) if why == "timed out"),
            "why it failed"
        );
        assert!(pictures.begin("https://e.com/a.png"), "a failed one may be tried again");
        pictures.end("https://e.com/a.png", image_of(png(1, 1)));
        assert!(matches!(pictures.look("https://e.com/a.png"), Picture::Ready(_)), "ready");
        assert!(!pictures.begin("https://e.com/a.png"), "a ready one is not fetched again");
        assert_eq!(fetch("http://e.com/a.png").err().as_deref(), Some("only https is fetched"));
    }

    #[test]
    fn an_image_is_made_smaller_to_fit_its_shape_kept() {
        assert_eq!(fitted(560, 560, 748., 480.), (480., 480.), "too tall: made 480 tall, as wide");
        assert_eq!(fitted(2000, 500, 800., 480.), (800., 200.), "too wide");
        assert_eq!(fitted(100, 50, 800., 480.), (100., 50.), "small: as it is");
        assert_eq!(fitted(0, 0, 800., 480.), (1., 1.), "no size: a pixel, not a division by zero");
        assert_eq!(fitted(100, 100, 0., 0.), (1., 1.), "no room: a pixel");
    }

    #[test]
    fn no_more_than_the_most_at_once_fetch() {
        let (now, most) = (Arc::new(Mutex::new(0_usize)), Arc::new(Mutex::new(0_usize)));
        let threads: Vec<_> = (0..AT_ONCE * 3)
            .map(|_| {
                let (now, most) = (Arc::clone(&now), Arc::clone(&most));
                std::thread::spawn(move || {
                    let _turn = Turn::take();
                    let at = {
                        let mut now = now.lock().expect("lock");
                        *now += 1;
                        *now
                    };
                    let mut most = most.lock().expect("lock");
                    *most = (*most).max(at);
                    drop(most);
                    std::thread::sleep(Duration::from_millis(20));
                    *now.lock().expect("lock") -= 1;
                })
            })
            .collect();
        for thread in threads {
            thread.join().expect("a fetch's thread");
        }
        let most = *most.lock().expect("lock");
        assert!((2..=AT_ONCE).contains(&most), "at most {AT_ONCE} at once, and more than one: {most}");
        assert_eq!(*FETCHING.0.lock().expect("lock"), 0, "every turn given back");
    }

    #[test]
    fn past_the_most_kept_those_done_are_let_go() {
        let mut pictures = Pictures::default();
        for at in 0..MOST_KEPT {
            pictures.begin(&format!("https://e.com/{at}"));
            pictures.end(&format!("https://e.com/{at}"), Err("no".to_owned()));
        }
        pictures.begin("https://e.com/loading");
        assert!(pictures.begin("https://e.com/new"), "room is made");
        assert!(pictures.got.len() <= 2, "the done ones went: {}", pictures.got.len());
        assert!(matches!(pictures.look("https://e.com/loading"), Picture::Loading), "one loading stays");
    }
}
