//! Images named in messages: fetched in the background when the settings' `[images]` or a click
//! lets it, and kept in memory while the window is open.
//!
//! Only `https` is fetched, at most [`MOST_BYTES`], within [`WAIT`]; only PNG, JPEG, GIF, WebP and
//! BMP no larger than [`MOST_SIDE`] each way are kept. Nothing about the person is sent: the
//! address, and `unifyterm/VERSION` as the program. A file on this machine that a plugin's row
//! names is read too (0.38, [`load_file_apart`]): a picture, or a PDF's first page drawn; or (0.40) a
//! video's first frame, which ffmpeg gives (the one the person's shell finds).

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

/// The most of a file on this machine read to show it (a plugin's row's `file`, 0.38).
const MOST_FILE_BYTES: u64 = 64 << 20;
/// How a file shown is told apart from an address among the pictures kept.
const FILE: &str = "file:";

/// The name a file at `path` is kept under among the pictures: never an address's.
pub(crate) fn file_key(path: &str) -> String {
    format!("{FILE}{path}")
}

/// The file at `path` on this machine as a picture, `pixels` wide when it is drawn here: a picture
/// as it is, a PDF's first page drawn (as `ut view` draws it), a video's first frame (0.40, as `ut
/// view` gives it). On a thread of its own, as a fetch.
pub(crate) async fn load_file_apart(path: String, pixels: u32) -> Result<Got, String> {
    apart(move || load_file(std::path::Path::new(&path), pixels)).await?
}

/// When the file at `path` last changed, in milliseconds since 1970 (0: not known), asked on a
/// thread of its own: a file on a disk far away answers slowly, and the window must not wait.
pub(crate) async fn file_changed_apart(path: String) -> u128 {
    apart(move || {
        std::fs::metadata(&path)
            .and_then(|file| file.modified())
            .ok()
            .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |since| since.as_millis())
    })
    .await
    .unwrap_or(0)
}

/// `work` done on a thread of its own, its answer awaited: what reads a file never holds the window.
pub(crate) async fn apart<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    let (answer, answered) = smol::channel::bounded(1);
    std::thread::Builder::new()
        .name("picture file".to_owned())
        .spawn(move || {
            let _ = answer.send_blocking(work());
        })
        .map_err(|error| error.to_string())?;
    answered.recv().await.map_err(|_| "the reading ended without an answer".to_owned())
}

/// The file at `path` read and checked as [`load_file_apart`] says.
fn load_file(path: &std::path::Path, pixels: u32) -> Result<Got, String> {
    // A video is named as one (as `ut view` tells it): ffmpeg reads it, not this.
    if unifyterm_video::is_video(&path.to_string_lossy()) {
        return image_of(first_frame(path)?);
    }
    let bytes = read_file(path)?;
    if !unifyterm_pdf::is_pdf(&bytes) {
        return image_of(bytes);
    }
    pdf_page(bytes, 0, pixels).map(|(page, _)| page)
}

/// The file at `path`, read whole, up to [`MOST_FILE_BYTES`].
pub(crate) fn read_file(path: &std::path::Path) -> Result<Vec<u8>, String> {
    use std::io::Read as _;
    let file = std::fs::File::open(path).map_err(|error| error.to_string())?;
    let mut bytes = Vec::new();
    file.take(MOST_FILE_BYTES + 1).read_to_end(&mut bytes).map_err(|error| error.to_string())?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MOST_FILE_BYTES {
        return Err("larger than 64 MB".to_owned());
    }
    Ok(bytes)
}

/// The page `index` (from 0) of the PDF `bytes` drawn `pixels` wide, and how many pages it has.
pub(crate) fn pdf_page(bytes: Vec<u8>, index: usize, pixels: u32) -> Result<(Got, usize), String> {
    let number = index.saturating_add(1).to_string();
    let wanted = unifyterm_pdf::PageList::parse(&number).unwrap_or_else(unifyterm_pdf::PageList::first);
    let mut drawn = None;
    unifyterm_pdf::draw(bytes, &wanted, pixels, |page| {
        drawn = Some((page.picture, page.count));
        std::ops::ControlFlow::Break(())
    })
    .map_err(|problem| problem.to_string())?;
    let (page, count) = drawn.ok_or_else(|| "the PDF's page was not drawn".to_owned())?;
    let mut png = Vec::new();
    page.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).map_err(|error| error.to_string())?;
    Ok((image_of(png)?, count))
}

/// The first frame of the video at `path`, as PNG bytes, from the ffmpeg the person's shell finds
/// (started with no window of its own); why not, with how to install it when it is not there.
fn first_frame(path: &std::path::Path) -> Result<Vec<u8>, String> {
    let Some(place) = unifyterm_process::place("ffmpeg") else {
        return Err(unifyterm_video::Unread::NoProgram("ffmpeg").to_string());
    };
    let mut ffmpeg = place.command();
    unifyterm_process::no_window(&mut ffmpeg);
    unifyterm_video::first_frame(ffmpeg, &path.to_string_lossy()).map_err(|why| why.to_string())
}

/// A picture's bytes (PNG, JPEG, GIF, WebP, BMP), checked, as the window draws it.
pub(crate) fn picture_of(bytes: Vec<u8>) -> Result<Got, String> {
    image_of(bytes)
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
        Some(image::ImageFormat::Bmp) => ImageFormat::Bmp,
        _ => return Err("not a PNG, JPEG, GIF, WebP or BMP image".to_owned()),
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
            Some("not a PNG, JPEG, GIF, WebP or BMP image")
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

    /// A two-page PDF written by hand: a US Letter page filled red, then one on its side (wider than
    /// tall), so which page was drawn is told by its shape.
    fn red_pdf() -> Vec<u8> {
        use std::fmt::Write as _;
        let content = "1 0 0 rg 0 0 792 792 re f";
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R 5 0 R] /Count 2 >>".to_owned(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R >>".to_owned(),
            format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 792 612] /Contents 4 0 R >>".to_owned(),
        ];
        let mut out = String::from("%PDF-1.4\n");
        let mut offsets = Vec::new();
        for (at, object) in objects.iter().enumerate() {
            offsets.push(out.len());
            write!(out, "{} 0 obj\n{object}\nendobj\n", at + 1).expect("writing to a String");
        }
        let xref = out.len();
        write!(out, "xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).expect("writing to a String");
        for offset in offsets {
            writeln!(out, "{offset:010} 00000 n ").expect("writing to a String");
        }
        write!(out, "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1)
            .expect("writing to a String");
        out.into_bytes()
    }

    /// A video is shown by its first frame, when ffmpeg is there (made by it here, 64 × 48); without
    /// it, the reason says how to install it.
    #[test]
    fn a_video_shown_is_its_first_frame() {
        let dir = tempfile::tempdir().expect("a folder");
        let video = dir.path().join("clip.mp4");
        let Some(place) = unifyterm_process::place("ffmpeg") else {
            let why = load_file(&video, 600).err().unwrap_or_default();
            assert!(why.starts_with("needs ffmpeg (install: "), "{why}");
            return;
        };
        let made = place
            .command()
            .args(["-v", "error", "-f", "lavfi", "-i", "color=c=red:s=64x48:d=1", "-pix_fmt", "yuv420p"])
            .arg(&video)
            .status()
            .expect("ffmpeg ran");
        assert!(made.success(), "a video made");
        let frame = load_file(&video, 600).expect("its first frame");
        assert_eq!((frame.width, frame.height), (64, 48), "the frame as it is");
        let named = dir.path().join("words.webm");
        std::fs::write(&named, b"not a video").expect("written");
        let why = load_file(&named, 600).err().unwrap_or_default();
        assert!(why.contains("ffmpeg found no frame"), "named a video, and not one: {why}");
    }

    #[test]
    fn a_file_shown_is_a_picture_or_a_pdf_s_first_page() {
        let dir = std::env::temp_dir().join(format!("unifyterm-pictures-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a folder");
        let write = |name: &str, bytes: &[u8]| {
            let path = dir.join(name);
            std::fs::write(&path, bytes).expect("written");
            path
        };
        let shown = load_file(&write("a.png", &png(3, 2)), 600).expect("a picture");
        assert_eq!((shown.width, shown.height), (3, 2), "a picture as it is");
        let mut bmp = Vec::new();
        image::RgbImage::new(4, 5).write_to(&mut Cursor::new(&mut bmp), image::ImageFormat::Bmp).expect("a BMP");
        let shown = load_file(&write("a.bmp", &bmp), 600).expect("a BMP shown");
        assert_eq!((shown.width, shown.height), (4, 5));
        let page = load_file(&write("a.pdf", &red_pdf()), 600).expect("a PDF's page");
        assert_eq!(page.width, 600, "drawn as wide as asked");
        assert_eq!(page.height, 776, "the first page only, its shape kept: 792 / 612 × 600");
        let not = load_file(&write("a.txt", b"words"), 600).err().unwrap_or_default();
        assert!(not.contains("not a PNG"), "{not}");
        let broken = load_file(&write("b.pdf", b"%PDF-1.4 nothing"), 600).err().unwrap_or_default();
        assert_eq!(broken, "not a PDF this can read");
        assert!(load_file(&dir.join("gone.png"), 600).is_err(), "no file");
        let sized = |name: &str, bytes: u64| {
            let path = dir.join(name);
            std::fs::File::create(&path).and_then(|file| file.set_len(bytes)).expect("a file of a size");
            load_file(&path, 600).err().unwrap_or_default()
        };
        assert!(sized("most.bin", MOST_FILE_BYTES).contains("not a PNG"), "64 MB is read");
        assert_eq!(sized("over.bin", MOST_FILE_BYTES + 1), "larger than 64 MB");
        assert_eq!(file_key("/a"), "file:/a", "never taken for an address");
        let png_path = dir.join("a.png").to_string_lossy().into_owned();
        assert!(smol::block_on(file_changed_apart(png_path.clone())) > 0, "when it changed, read apart");
        assert_eq!(smol::block_on(file_changed_apart(dir.join("gone").to_string_lossy().into_owned())), 0);
        let apart = smol::block_on(load_file_apart(png_path, 600)).expect("read on its own thread");
        assert_eq!((apart.width, apart.height), (3, 2));
        let _ = std::fs::remove_dir_all(&dir);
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
