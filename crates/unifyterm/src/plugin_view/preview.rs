//! A file shown whole in place of a plugin's view (0.40, ut-plugins 2026-12-10): the plugin only
//! names it (an action's answer's `preview`), and UnifyTerm reads it, draws it and turns its pages.
//! A PDF's pages, one at a time, turned with `j` `k`; a picture, fit to the view; a video, played
//! (no sound, as `ut view`), Space pausing it; Markdown, JSON or other text, whole, scrolled. `h` or
//! Esc goes back to the view as it was. What the keys do and what a file is taken to be are here,
//! apart from the window, and tested.

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::RenderImage;

use crate::inbox::keys::Key;
use crate::pictures::Got;

/// The most of a text shown; past it, the first part, and a line saying so.
pub(crate) const TEXT_MOST: usize = 2 << 20;
/// The widest a video is decoded to, in pixels: wider is not seen better, and costs each frame.
pub(crate) const VIDEO_WIDEST: u32 = 1920;
/// The most frames a second a video is drawn at.
pub(crate) const VIDEO_MOST_FPS: f64 = 30.;

/// What a file is taken to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Pdf,
    Picture,
    Video,
    /// Text, read as this format.
    Text(unifyterm_rich::Format),
}

/// What the file at `path` is taken to be, by its name (a video, as `ut view` tells one; Markdown,
/// JSON), else by its first bytes (a PDF, a picture, text); none: nothing this shows.
pub(crate) fn kind_of(path: &str, head: &[u8]) -> Option<Kind> {
    if unifyterm_video::is_video(path) {
        return Some(Kind::Video);
    }
    let extension = std::path::Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .map_or_else(String::new, str::to_ascii_lowercase);
    match extension.as_str() {
        "md" | "markdown" => return Some(Kind::Text(unifyterm_rich::Format::Markdown)),
        "json" => return Some(Kind::Text(unifyterm_rich::Format::Json)),
        _ => {}
    }
    if unifyterm_pdf::is_pdf(head) {
        return Some(Kind::Pdf);
    }
    if image::guess_format(head).is_ok() {
        return Some(Kind::Picture);
    }
    is_text(head).then_some(Kind::Text(unifyterm_rich::Format::Text))
}

/// Whether `bytes` read as text: UTF-8 (the last character may be cut where the bytes end), with
/// no NUL, which a binary file has and text does not.
fn is_text(bytes: &[u8]) -> bool {
    if bytes.contains(&0) {
        return false;
    }
    match std::str::from_utf8(bytes) {
        Ok(_) => true,
        // A character cut by the end of what was read: at most 3 bytes of it left.
        Err(error) => error.error_len().is_none() && bytes.len() - error.valid_up_to() < 4,
    }
}

/// `text` as shown: whole up to [`TEXT_MOST`], else its first part, cut where a character begins,
/// and whether it was cut.
pub(crate) fn text_shown(bytes: &[u8]) -> (String, bool) {
    if bytes.len() <= TEXT_MOST {
        return (String::from_utf8_lossy(bytes).into_owned(), false);
    }
    let mut end = TEXT_MOST;
    // A character's following bytes are 0b10xxxxxx: back to where one begins.
    while end > 0 && bytes.get(end).is_some_and(|byte| byte & 0xC0 == 0x80) {
        end -= 1;
    }
    (String::from_utf8_lossy(bytes.get(..end).unwrap_or_default()).into_owned(), true)
}

/// A move among a PDF's pages, or in a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Move {
    By(isize),
    First,
    Last,
}

/// What a key asks of the preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Asked {
    /// Back to the view, as it was.
    Back,
    /// Another page of a PDF.
    Page(Move),
    /// A text scrolled: by lines (`By`), or by pages (`Pages`), to its top or its end.
    Lines(Move),
    Pages(isize),
    /// A video paused, or played on (from the start, once it ended).
    Pause,
}

/// What `key` asks of a preview of a file of `kind`; none: not a key of the preview's (the window's
/// own, as `q`, go on; any other does nothing while the preview shows).
pub(crate) fn asked_of(key: &Key, kind: Option<Kind>) -> Option<Asked> {
    if key.ctrl {
        return None;
    }
    if key.typed == Some('h') || key.name == "escape" {
        return Some(Asked::Back);
    }
    let down = key.typed == Some('j') || key.name == "down";
    let up = key.typed == Some('k') || key.name == "up";
    let first = key.typed == Some('g') || key.name == "home";
    let last = key.typed == Some('G') || key.name == "end";
    let space = key.typed == Some(' ') || key.name == "space";
    match kind? {
        Kind::Pdf => Some(match () {
            () if down || space || key.name == "pagedown" => Asked::Page(Move::By(1)),
            () if up || key.name == "pageup" => Asked::Page(Move::By(-1)),
            () if first => Asked::Page(Move::First),
            () if last => Asked::Page(Move::Last),
            () => return None,
        }),
        Kind::Text(_) => Some(match () {
            () if down => Asked::Lines(Move::By(1)),
            () if up => Asked::Lines(Move::By(-1)),
            () if space || key.name == "pagedown" => Asked::Pages(1),
            () if key.name == "pageup" => Asked::Pages(-1),
            () if first => Asked::Lines(Move::First),
            () if last => Asked::Lines(Move::Last),
            () => return None,
        }),
        Kind::Video => space.then_some(Asked::Pause),
        Kind::Picture => None,
    }
}

/// The page shown after `step` from `at`, of `count` pages: kept among them.
pub(crate) fn page_after(at: usize, count: usize, step: Move) -> usize {
    let last = count.saturating_sub(1);
    match step {
        Move::First => 0,
        Move::Last => last,
        Move::By(by) => at.saturating_add_signed(by).min(last),
    }
}

/// A video being played: ffmpeg decoding it, the frame shown, the time played (stopped while it is
/// paused). ffmpeg is stopped when this goes.
#[derive(Debug)]
pub(crate) struct Playing {
    pub(crate) ffmpeg: unifyterm_process::Started,
    /// The frames' size, in pixels.
    pub(crate) size: (u32, u32),
    pub(crate) frame: Option<Arc<RenderImage>>,
    /// Frames no longer shown, which the window lets go of when it draws next.
    pub(crate) retired: Vec<Arc<RenderImage>>,
    /// The time played before the clock last stopped, and when it last started; none: paused.
    pub(crate) played: Duration,
    pub(crate) since: Option<Instant>,
    /// It played to its end.
    pub(crate) ended: bool,
}

impl Playing {
    pub(crate) fn new(ffmpeg: unifyterm_process::Started, size: (u32, u32)) -> Self {
        Self {
            ffmpeg,
            size,
            frame: None,
            retired: Vec::new(),
            played: Duration::ZERO,
            since: Some(Instant::now()),
            ended: false,
        }
    }

    /// How long it has played, the time paused left out.
    pub(crate) fn clock(&self) -> Duration {
        self.played + self.since.map_or(Duration::ZERO, |since| since.elapsed())
    }

    pub(crate) fn paused(&self) -> bool {
        self.since.is_none()
    }

    /// Paused, or played on.
    pub(crate) fn pause(&mut self) {
        match self.since.take() {
            Some(since) => self.played += since.elapsed(),
            None => self.since = Some(Instant::now()),
        }
    }

    /// `frame` shown in place of the one before, which is let go of when the window draws next.
    pub(crate) fn show(&mut self, frame: Arc<RenderImage>) {
        if let Some(before) = self.frame.replace(frame) {
            self.retired.push(before);
        }
    }
}

impl Drop for Playing {
    fn drop(&mut self) {
        self.ffmpeg.stop();
    }
}

/// A frame of `size` as ffmpeg gives it (RGB, a byte each) as the window draws one: BGRA.
pub(crate) fn frame_of(rgb: &[u8], (width, height): (u32, u32)) -> Option<Arc<RenderImage>> {
    let mut bgra = Vec::with_capacity(rgb.len() / 3 * 4);
    for &[red, green, blue] in rgb.as_chunks::<3>().0 {
        bgra.extend_from_slice(&[blue, green, red, u8::MAX]);
    }
    let buffer = image::RgbaImage::from_raw(width, height, bgra)?;
    Some(Arc::new(RenderImage::new([image::Frame::new(buffer)])))
}

/// The size a video `width` × `height` is decoded to so that it fits `room` (in pixels, the
/// window's), at most [`VIDEO_WIDEST`] wide and never larger than it is: even each way (ffmpeg wants
/// that), its shape kept.
pub(crate) fn video_size((width, height): (u32, u32), (room_width, room_height): (f32, f32)) -> (u32, u32) {
    let (fit_width, _) = crate::pictures::fitted(width, height, room_width.max(2.), room_height.max(2.));
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::as_conversions,
        reason = "a width in pixels, a few thousand at most"
    )]
    let wide = (fit_width.round() as u32).min(width).clamp(2, VIDEO_WIDEST);
    let even = |value: u32| (value & !1).max(2);
    let tall = u64::from(wide) * u64::from(height) / u64::from(width.max(1));
    (even(wide), even(u32::try_from(tall).unwrap_or(u32::MAX)))
}

/// A file shown whole, as far as it is read.
#[derive(Debug)]
pub(crate) enum Shown {
    Reading,
    /// Why it is not shown.
    Failed(String),
    /// A PDF: its bytes (each page is drawn from them as it is turned to), the page shown (from
    /// 0), how many it has, the page drawn (none while it is drawn).
    Pages {
        bytes: Arc<[u8]>,
        at: usize,
        count: usize,
        page: Option<Got>,
        /// How wide the page shown, or the one being drawn, is drawn.
        pixels: u32,
    },
    Picture(Got),
    /// Text, as its format reads it; and whether it is only its first part.
    Text {
        format: unifyterm_rich::Format,
        text: String,
        cut: bool,
    },
    Video(Playing),
}

/// The file shown whole: its full path, what it is taken to be, how far it is read.
#[derive(Debug)]
pub(crate) struct Preview {
    pub(crate) path: String,
    pub(crate) kind: Option<Kind>,
    pub(crate) shown: Shown,
    /// Which preview this is: what reads it, or plays it, for an earlier one stops.
    pub(crate) number: u64,
}

impl Preview {
    /// The file's name, as its title.
    pub(crate) fn name(&self) -> String {
        std::path::Path::new(&self.path)
            .file_name()
            .map_or_else(|| self.path.clone(), |name| name.to_string_lossy().into_owned())
    }

    /// What is said beside its name: the page of a PDF, a video playing or not, a text cut.
    pub(crate) fn state(&self) -> String {
        match &self.shown {
            Shown::Reading => "reading…".to_owned(),
            Shown::Pages { at, count, .. } => format!("page {}/{count}", at + 1),
            Shown::Picture(got) => format!("{} × {}", got.width, got.height),
            Shown::Text { cut: true, .. } => "the first 2 MB".to_owned(),
            Shown::Text { text, .. } if text.is_empty() => "empty".to_owned(),
            Shown::Failed(_) | Shown::Text { .. } => String::new(),
            Shown::Video(playing) if playing.ended => "ended: Space plays it again".to_owned(),
            Shown::Video(playing) if playing.paused() => "paused: Space plays on".to_owned(),
            Shown::Video(_) => "playing: Space pauses".to_owned(),
        }
    }

    /// The keys it takes, as the line at the window's foot says them.
    pub(crate) fn keys(&self) -> &'static [(&'static str, &'static str)] {
        match self.kind {
            Some(Kind::Pdf) => &[("j/k", "page"), ("g/G", "first, last"), ("h/Esc", "back"), ("q", "leave")],
            Some(Kind::Text(_)) => {
                &[("j/k", "scroll"), ("Space", "a page"), ("g/G", "top, end"), ("h/Esc", "back"), ("q", "leave")]
            }
            Some(Kind::Video) => &[("Space", "pause"), ("h/Esc", "back"), ("q", "leave")],
            Some(Kind::Picture) | None => &[("h/Esc", "back"), ("q", "leave")],
        }
    }
}

/// What the room for a preview loses to the page around it (the strip over it, the line of the
/// file's name, the line of notes under it, the margins), about, in points.
const CHROME: f32 = 150.;
/// The widest a text is set in a preview, in points: lines wider than that are hard to read.
const TEXT_WIDEST: f32 = 860.;
/// How far a line of a text scrolls (`j` `k`), in points; a page is most of the room.
const LINE_SCROLL: f32 = 40.;
const PAGE_SHARE: f32 = 0.9;
/// The widest a PDF's page is drawn, in pixels.
const PAGE_WIDEST: u32 = 2400;
/// How much wider or narrower than drawn the room grows before a page is drawn again, in pixels.
const PAGE_REDRAW_STEP: u32 = 200;
/// How long the pace of a video waits at most at a time (while it is paused, say), so that it
/// sees a pause, a page left, at once.
const VIDEO_LOOK: Duration = Duration::from_millis(40);
/// How many frames are decoded ahead of the one drawn.
const VIDEO_AHEAD: usize = 2;

/// A file read for a preview, on a thread of its own.
enum Read {
    Pages { bytes: Arc<[u8]>, count: usize, page: Got, pixels: u32 },
    Picture(Got),
    Text { format: unifyterm_rich::Format, text: String, cut: bool },
    Video(unifyterm_video::Probe),
}

/// A program the person's shell finds, made to start with no window of its own.
fn program(name: &'static str) -> Result<std::process::Command, String> {
    let place = unifyterm_process::place(name).ok_or_else(|| unifyterm_video::Unread::NoProgram(name).to_string())?;
    let mut command = place.command();
    unifyterm_process::no_window(&mut command);
    Ok(command)
}

/// The file at `path` read for a preview: what it is, and what is shown of it first (`pixels`: how
/// wide a page is drawn).
fn read(path: &str, pixels: u32) -> Result<(Kind, Read), String> {
    if unifyterm_video::is_video(path) {
        let probe = unifyterm_video::probe(program("ffprobe")?, path).map_err(|why| why.to_string())?;
        return Ok((Kind::Video, Read::Video(probe)));
    }
    let bytes = crate::pictures::read_file(std::path::Path::new(path))?;
    let head = bytes.get(..bytes.len().min(4096)).unwrap_or_default();
    let kind = kind_of(path, head).ok_or("not a file this shows: a PDF, a picture, a video or text")?;
    let read = match kind {
        Kind::Pdf => {
            let (page, count) = crate::pictures::pdf_page(bytes.clone(), 0, pixels)?;
            Read::Pages { bytes: Arc::from(bytes), count, page, pixels }
        }
        Kind::Picture => Read::Picture(crate::pictures::picture_of(bytes)?),
        Kind::Text(format) => {
            let (text, cut) = text_shown(&bytes);
            Read::Text { format, text, cut }
        }
        Kind::Video => return Err("a video is told by its name".to_owned()),
    };
    Ok((kind, read))
}

use gpui::{Context, SharedString, div, prelude::*, px};

use super::{PluginView, Tone};

impl PluginView {
    /// The room a preview has, in points: the view's, less what is around it.
    fn preview_room(&self) -> (f32, f32) {
        ((self.widths.window - 32.).max(64.), (self.room_height - CHROME).max(64.))
    }

    /// How many pixels wide a PDF's page is drawn in a preview: as wide as the room, in the
    /// window's pixels.
    fn page_pixels(&self) -> u32 {
        let (width, _) = self.preview_room();
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::as_conversions,
            reason = "a width in pixels, a few thousand at most"
        )]
        let pixels = (width * self.scale.max(1.)).round().max(1.) as u32;
        pixels.min(PAGE_WIDEST)
    }

    /// The file at `path` shown whole in place of the view (an action's `preview`), read in the
    /// background; a preview shown before goes.
    pub(super) fn open_preview(&mut self, path: String, cx: &mut Context<'_, Self>) {
        self.close_preview();
        self.previews += 1;
        let number = self.previews;
        self.preview_scroll = gpui::ScrollHandle::new();
        if !std::path::Path::new(&path).is_absolute() {
            // Never read against wherever the window was started from.
            let shown = Shown::Failed("not a full path".to_owned());
            self.preview = Some(Preview { path, kind: None, shown, number });
            return;
        }
        self.preview = Some(Preview { path: path.clone(), kind: None, shown: Shown::Reading, number });
        let pixels = self.page_pixels();
        cx.spawn(async move |this, cx| {
            let got = crate::pictures::apart(move || read(&path, pixels)).await.and_then(|read| read);
            let _ = this.update(cx, |this, cx| this.preview_read(number, got, cx));
        })
        .detach();
        cx.notify();
    }

    /// What was read for the preview `number`: shown, when that preview still shows.
    fn preview_read(&mut self, number: u64, got: Result<(Kind, Read), String>, cx: &mut Context<'_, Self>) {
        let Some(preview) = self.preview.as_mut().filter(|preview| preview.number == number) else { return };
        match got {
            Err(why) => preview.shown = Shown::Failed(why),
            Ok((kind, read)) => {
                preview.kind = Some(kind);
                preview.shown = match read {
                    Read::Pages { bytes, count, page, pixels } => {
                        Shown::Pages { bytes, at: 0, count, page: Some(page), pixels }
                    }
                    Read::Picture(got) => Shown::Picture(got),
                    Read::Text { format, text, cut } => Shown::Text { format, text, cut },
                    Read::Video(probe) => {
                        self.play(number, probe, cx);
                        return;
                    }
                };
            }
        }
        cx.notify();
    }

    /// The video of the preview `number` played: ffmpeg decodes it to fit the room, a thread reads
    /// its frames, and each is shown at its time (dropped when drawing falls behind), the time
    /// paused left out. It stops when the preview goes.
    fn play(&mut self, number: u64, probe: unifyterm_video::Probe, cx: &mut Context<'_, Self>) {
        let (width, height) = self.preview_room();
        let scale = self.scale.max(1.);
        let size = video_size((probe.width, probe.height), (width * scale, height * scale));
        let fps = probe.fps.min(VIDEO_MOST_FPS);
        let Some(preview) = self.preview.as_mut().filter(|preview| preview.number == number) else { return };
        let started = program("ffmpeg").and_then(|ffmpeg| {
            let mut decoding = unifyterm_video::decoding(ffmpeg, &preview.path, size, fps);
            unifyterm_process::no_window(&mut decoding);
            unifyterm_process::spawn(&mut decoding).map_err(|error| format!("ffmpeg: {error}"))
        });
        let mut started = match started {
            Ok(started) => started,
            Err(why) => {
                preview.shown = Shown::Failed(why);
                cx.notify();
                return;
            }
        };
        let Some(mut pipe) = started.child.stdout.take() else {
            preview.shown = Shown::Failed("ffmpeg gave nothing to read".to_owned());
            return;
        };
        let frame_bytes = usize::try_from(u64::from(size.0) * u64::from(size.1) * 3).unwrap_or(usize::MAX);
        let (send, frames) = smol::channel::bounded::<Vec<u8>>(VIDEO_AHEAD);
        let reading = std::thread::Builder::new().name("video frames".to_owned()).spawn(move || {
            use std::io::Read as _;
            loop {
                let mut frame = vec![0; frame_bytes];
                if pipe.read_exact(&mut frame).is_err() || send.send_blocking(frame).is_err() {
                    break;
                }
            }
        });
        if let Err(error) = reading {
            preview.shown = Shown::Failed(format!("the frames could not be read: {error}"));
            return;
        }
        preview.shown = Shown::Video(Playing::new(started, size));
        cx.spawn(async move |this, cx| {
            let period = Duration::from_secs_f64(1. / fps);
            let mut count: u32 = 0;
            while let Ok(frame) = frames.recv().await {
                let (due, next) = (period * count, period * count.saturating_add(1));
                count = count.saturating_add(1);
                let drawn = loop {
                    let clock = this.update(cx, |this, _| this.playing(number).map(|playing| playing.clock()));
                    let Ok(Some(clock)) = clock else { return };
                    match unifyterm_video::step(due, next, clock) {
                        unifyterm_video::Step::Wait(left) => {
                            cx.background_executor().timer(left.min(VIDEO_LOOK)).await;
                        }
                        unifyterm_video::Step::Draw => break true,
                        unifyterm_video::Step::Drop => break false,
                    }
                };
                if drawn && let Some(image) = frame_of(&frame, size) {
                    let shown = this.update(cx, |this, cx| {
                        let Some(playing) = this.playing(number) else { return false };
                        playing.show(image);
                        cx.notify();
                        true
                    });
                    if !matches!(shown, Ok(true)) {
                        return;
                    }
                }
            }
            let _ = this.update(cx, |this, cx| {
                if let Some(playing) = this.playing(number) {
                    playing.ended = true;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// The video the preview `number` plays, while that preview shows.
    fn playing(&mut self, number: u64) -> Option<&mut Playing> {
        match self.preview.as_mut().filter(|preview| preview.number == number) {
            Some(Preview { shown: Shown::Video(playing), .. }) => Some(playing),
            _ => None,
        }
    }

    /// The preview goes: a video stops, and its frames are let go of when the window draws next.
    pub(super) fn close_preview(&mut self) {
        if let Some(Preview { shown: Shown::Video(mut playing), .. }) = self.preview.take() {
            self.frames_gone.append(&mut playing.retired);
            self.frames_gone.extend(playing.frame.take());
        }
    }

    /// A key while a preview shows: whether it was one of its own.
    pub(super) fn preview_key(&mut self, key: &Key, cx: &mut Context<'_, Self>) -> bool {
        let Some(preview) = &mut self.preview else { return false };
        let Some(asked) = asked_of(key, preview.kind) else { return false };
        match asked {
            Asked::Back => self.close_preview(),
            Asked::Page(step) => {
                let wanted = self.page_pixels();
                if let Some(Preview { shown: Shown::Pages { bytes, at, count, page, pixels }, number, .. }) =
                    &mut self.preview
                {
                    let to = page_after(*at, *count, step);
                    if to != *at {
                        (*at, *page, *pixels) = (to, None, wanted);
                        Self::draw_page(Arc::clone(bytes), (*number, to), wanted, cx);
                    }
                }
            }
            Asked::Lines(step) => {
                let offset = self.preview_scroll.offset();
                let lowest = -f32::from(self.preview_scroll.max_offset().height);
                let y = match step {
                    Move::By(by) => f32::from(offset.y) - LINE_SCROLL * by_points(by),
                    Move::First => 0.,
                    Move::Last => lowest,
                };
                self.preview_scroll.set_offset(gpui::point(offset.x, px(y.clamp(lowest, 0.))));
            }
            Asked::Pages(by) => {
                let offset = self.preview_scroll.offset();
                let lowest = -f32::from(self.preview_scroll.max_offset().height);
                let page = self.preview_room().1 * PAGE_SHARE;
                let y = (f32::from(offset.y) - page * by_points(by)).clamp(lowest, 0.);
                self.preview_scroll.set_offset(gpui::point(offset.x, px(y)));
            }
            Asked::Pause => {
                if let Shown::Video(playing) = &mut preview.shown {
                    if playing.ended {
                        // Played to its end: from the start again.
                        let path = preview.path.clone();
                        self.open_preview(path, cx);
                    } else {
                        playing.pause();
                    }
                }
            }
        }
        true
    }

    /// The page `at` of the PDF `bytes` of the preview `number` drawn, in the background.
    fn draw_page(bytes: Arc<[u8]>, (number, at): (u64, usize), pixels: u32, cx: &mut Context<'_, Self>) {
        cx.spawn(async move |this, cx| {
            let got = crate::pictures::apart(move || crate::pictures::pdf_page(bytes.to_vec(), at, pixels))
                .await
                .and_then(|drawn| drawn);
            let _ = this.update(cx, |this, cx| {
                let Some(preview) = this.preview.as_mut().filter(|preview| preview.number == number) else { return };
                match (&mut preview.shown, got) {
                    // Only the page still asked for, as wide as asked last: turned on or made wider
                    // meanwhile, the later one is drawn.
                    (Shown::Pages { at: shown, page, pixels: asked, .. }, Ok((got, _)))
                        if *shown == at && *asked == pixels =>
                    {
                        *page = Some(got);
                    }
                    (Shown::Pages { at: shown, .. }, Err(why)) if *shown == at => {
                        this.note = Some((format!("page {}: {why}", at + 1), Tone::Wrong));
                    }
                    _ => return,
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// A PDF's page drawn again when the room is much wider or narrower than it was drawn for (the
    /// window made larger): until then the page drawn before stays, fitted.
    pub(super) fn fit_preview_page(&mut self, cx: &mut Context<'_, Self>) {
        let wanted = self.page_pixels();
        let Some(Preview { shown: Shown::Pages { bytes, at, pixels, .. }, number, .. }) = &mut self.preview else {
            return;
        };
        if pixels.abs_diff(wanted) < PAGE_REDRAW_STEP {
            return;
        }
        *pixels = wanted;
        Self::draw_page(Arc::clone(bytes), (*number, *at), wanted, cx);
    }

    /// The preview, in place of the view: the file's name, how it is, its keys; then the file.
    pub(super) fn preview_body(&self, cx: &mut Context<'_, Self>) -> gpui::Div {
        let theme = &self.settings.theme;
        let colors = self.colors();
        let Some(preview) = &self.preview else { return div().flex_1() };
        let (room_width, room_height) = self.preview_room();
        let fitted = |got: &Got| {
            let (width, height) = crate::pictures::fitted(got.width, got.height, room_width, room_height);
            gpui::img(Arc::clone(&got.image)).w(px(width)).h(px(height)).into_any_element()
        };
        let said = |text: String| div().text_size(px(12.5)).text_color(colors.muted).child(SharedString::from(text));
        let shown = match &preview.shown {
            Shown::Reading => said(format!("Reading {}…", preview.path)).into_any_element(),
            Shown::Failed(why) => {
                div().text_size(px(12.5)).text_color(colors.wrong).child(format!("Not shown: {why}")).into_any_element()
            }
            Shown::Pages { page: Some(page), .. } | Shown::Picture(page) => fitted(page),
            Shown::Pages { page: None, at, .. } => said(format!("Drawing page {}…", at + 1)).into_any_element(),
            Shown::Video(playing) => match &playing.frame {
                Some(frame) => {
                    let (width, height) =
                        crate::pictures::fitted(playing.size.0, playing.size.1, room_width, room_height);
                    gpui::img(Arc::clone(frame)).w(px(width)).h(px(height)).into_any_element()
                }
                None => said("Starting the video…".to_owned()).into_any_element(),
            },
            Shown::Text { format, text, .. } => self.preview_text(*format, text, room_width.min(TEXT_WIDEST), cx),
        };
        let head = div()
            .flex()
            .items_center()
            .gap_3()
            .px_4()
            .py_2()
            .border_b_1()
            .border_color(colors.rule)
            .child(
                div()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_size(px(13.))
                    .child(SharedString::from(preview.name())),
            )
            .child(said(preview.state()));
        let scrolled = matches!(preview.shown, Shown::Text { .. });
        let body = div()
            .id("preview-body")
            .flex_1()
            .min_h_0()
            .p_4()
            .flex()
            .flex_col()
            .items_center()
            .when(scrolled, |body| body.overflow_y_scroll().track_scroll(&self.preview_scroll))
            .when(!scrolled, gpui::Styled::justify_center)
            .child(shown);
        let page = div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .bg(crate::seen_through(theme.background, theme.opacity))
            .child(head)
            .child(body)
            .children(self.note.as_ref().map(|(text, tone)| {
                let color = if *tone == Tone::Wrong { colors.wrong } else { colors.muted };
                div().px_4().py_1().text_size(px(12.)).text_color(color).child(SharedString::from(text.clone()))
            }));
        self.under_strip(page, cx)
    }

    /// A text shown whole, as its format reads it, `widest` wide: as the details draw theirs.
    fn preview_text(
        &self,
        format: unifyterm_rich::Format,
        text: &str,
        widest: f32,
        cx: &mut Context<'_, Self>,
    ) -> gpui::AnyElement {
        let theme = &self.settings.theme;
        let colors = crate::inbox::look::Colors::of(theme);
        let mono = SharedString::from(self.settings.config.font.family.clone());
        if format == unifyterm_rich::Format::Text {
            return div()
                .w(px(widest))
                .text_size(px(PREVIEW_WORDS))
                .font_family(mono)
                .text_color(colors.ink)
                .child(SharedString::from(text.to_owned()))
                .into_any_element();
        }
        let path = self.preview.as_ref().map_or_else(String::new, |preview| preview.path.clone());
        let word = format!("{format:?}");
        let parts = ["preview", path.as_str(), text, word.as_str()];
        let body = self.bodies.get(&parts, || {
            let read = unifyterm_rich::read(format, text, None, unifyterm_rich::Quotes::Keep);
            crate::inbox::body::Body::of(read.doc, unifyterm_rich::Doc::default())
        });
        let picture = |src: &str| self.pictures.look(src);
        let fetch = |src: String| -> crate::inbox::body::OnClick {
            Box::new(cx.listener(move |this, _, _, cx| this.fetch_picture(src.clone(), cx)))
        };
        let media = crate::inbox::body::Media { mono, picture: &picture, fetch: &fetch };
        // With a Markdown theme, on a sheet of its page, as the details.
        let page = crate::inbox::page::Look::of(theme, PREVIEW_WORDS);
        let how = crate::inbox::body::Draw {
            theme,
            media: &media,
            key: usize::MAX - 1,
            selected: None,
            widest: widest - page.sheet_margins(),
            size: PREVIEW_WORDS,
        };
        div()
            .w(px(widest))
            .text_size(px(PREVIEW_WORDS))
            .child(page.sheet(div()).child(crate::inbox::body::draw(body.shown(crate::inbox::body::Open::No), &how)))
            .into_any_element()
    }
}

/// The size of a preview's words, in points: a little larger than the details', it is read whole.
const PREVIEW_WORDS: f32 = 14.;

/// A count of steps as points to multiply by.
fn by_points(by: isize) -> f32 {
    #[expect(clippy::cast_precision_loss, clippy::as_conversions, reason = "a step or two, or 20")]
    let by = by as f32;
    by
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(name: &str, typed: Option<char>) -> Key {
        Key { name: name.into(), typed, ctrl: false, shift: false }
    }

    /// What the line over a preview says of it: the page, a text cut or empty, nothing for one not
    /// shown (its reason is the page itself).
    #[test]
    fn the_line_over_a_preview_says_how_it_is() {
        let preview = |shown: Shown| Preview { path: "/a/b.txt".into(), kind: None, shown, number: 1 };
        let text = |text: &str, cut: bool| Shown::Text { format: unifyterm_rich::Format::Text, text: text.into(), cut };
        assert_eq!(preview(text("", false)).state(), "empty");
        assert_eq!(preview(text("a", false)).state(), "");
        assert_eq!(preview(text("a", true)).state(), "the first 2 MB");
        assert_eq!(preview(Shown::Failed("why".into())).state(), "");
        let pages = Shown::Pages { bytes: Arc::from(Vec::new()), at: 2, count: 12, page: None, pixels: 600 };
        assert_eq!(preview(pages).state(), "page 3/12");
        assert_eq!(preview(Shown::Reading).name(), "b.txt");
    }

    #[test]
    fn a_file_is_taken_by_its_name_then_its_bytes() {
        let png = {
            let mut bytes = Vec::new();
            image::RgbImage::new(1, 1)
                .write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png)
                .expect("a PNG");
            bytes
        };
        assert_eq!(kind_of("/a/clip.MOV", b""), Some(Kind::Video), "a video by its name");
        assert_eq!(kind_of("/a/README.md", b"# Title"), Some(Kind::Text(unifyterm_rich::Format::Markdown)));
        assert_eq!(kind_of("/a/b.JSON", b"{}"), Some(Kind::Text(unifyterm_rich::Format::Json)));
        assert_eq!(kind_of("/a/paper", b"%PDF-1.7\n"), Some(Kind::Pdf), "a PDF by its bytes");
        assert_eq!(kind_of("/a/photo.dat", &png), Some(Kind::Picture), "a picture by its bytes");
        assert_eq!(kind_of("/a/notes.txt", "words, 中文".as_bytes()), Some(Kind::Text(unifyterm_rich::Format::Text)));
        assert_eq!(kind_of("/a/app.exe", b"MZ\x90\x00\x03"), None, "a NUL: not text");
        assert_eq!(kind_of("/a/bad.bin", b"\xff\xfe\xfd words"), None, "not UTF-8");
        // Read up to a length that cut a character: still text.
        let cut = "终端".as_bytes();
        assert_eq!(kind_of("/a/x.log", &cut[..4]), Some(Kind::Text(unifyterm_rich::Format::Text)));
    }

    #[test]
    fn a_long_text_is_cut_where_a_character_begins() {
        let (whole, cut) = text_shown(b"short");
        assert_eq!((whole.as_str(), cut), ("short", false));
        let mut long = "a".repeat(TEXT_MOST - 1).into_bytes();
        long.extend_from_slice("终端".as_bytes());
        let (shown, cut) = text_shown(&long);
        assert!(cut, "cut");
        assert_eq!(shown.len(), TEXT_MOST - 1, "back to where 终 begins");
        assert!(!shown.contains('\u{fffd}'), "no broken character");
    }

    #[test]
    fn the_keys_are_the_kind_s() {
        let pdf = Some(Kind::Pdf);
        assert_eq!(asked_of(&key("h", Some('h')), pdf), Some(Asked::Back));
        assert_eq!(asked_of(&key("escape", None), None), Some(Asked::Back), "back from what failed too");
        assert_eq!(asked_of(&key("j", Some('j')), pdf), Some(Asked::Page(Move::By(1))));
        assert_eq!(asked_of(&key("pageup", None), pdf), Some(Asked::Page(Move::By(-1))));
        assert_eq!(asked_of(&key("G", Some('G')), pdf), Some(Asked::Page(Move::Last)));
        let text = Some(Kind::Text(unifyterm_rich::Format::Markdown));
        assert_eq!(asked_of(&key("k", Some('k')), text), Some(Asked::Lines(Move::By(-1))));
        assert_eq!(asked_of(&key("space", Some(' ')), text), Some(Asked::Pages(1)));
        assert_eq!(asked_of(&key("g", Some('g')), text), Some(Asked::Lines(Move::First)));
        assert_eq!(asked_of(&key("space", Some(' ')), Some(Kind::Video)), Some(Asked::Pause));
        assert_eq!(asked_of(&key("j", Some('j')), Some(Kind::Picture)), None, "a picture has no pages");
        assert_eq!(asked_of(&key("q", Some('q')), pdf), None, "q is the window's");
        let ctrl = Key { name: "h".into(), typed: Some('h'), ctrl: true, shift: false };
        assert_eq!(asked_of(&ctrl, pdf), None, "Ctrl-H is not h");
    }

    #[test]
    fn pages_are_turned_within_the_document() {
        assert_eq!(page_after(0, 12, Move::By(1)), 1);
        assert_eq!(page_after(0, 12, Move::By(-1)), 0, "no page before the first");
        assert_eq!(page_after(11, 12, Move::By(1)), 11, "no page after the last");
        assert_eq!(page_after(5, 12, Move::Last), 11);
        assert_eq!(page_after(5, 12, Move::First), 0);
        assert_eq!(page_after(0, 0, Move::By(1)), 0, "no pages: the first");
    }

    #[test]
    fn a_video_is_decoded_to_fit_even_and_never_larger() {
        assert_eq!(video_size((1920, 1080), (960., 1000.)), (960, 540), "as wide as the room");
        assert_eq!(video_size((1920, 1080), (4000., 540.)), (960, 540), "as tall as the room");
        assert_eq!(video_size((640, 360), (4000., 4000.)), (640, 360), "never larger than it is");
        assert_eq!(video_size((3840, 2160), (8000., 8000.)), (1920, 1080), "at most 1920 wide");
        let (width, height) = video_size((101, 57), (1000., 1000.));
        assert!(width % 2 == 0 && height % 2 == 0, "even: {width} × {height}");
    }

    #[test]
    fn a_frame_is_drawn_as_bgra() {
        let frame = frame_of(&[10, 20, 30, 40, 50, 60], (2, 1)).expect("a frame");
        let bytes = frame.as_bytes(0).expect("its pixels");
        assert_eq!(bytes, [30, 20, 10, 255, 60, 50, 40, 255], "blue, green, red, opaque");
        assert!(frame_of(&[1, 2, 3], (2, 1)).is_none(), "too few bytes for its size");
    }

    #[test]
    fn a_paused_video_s_clock_stops() {
        let started = unifyterm_process::spawn(
            std::process::Command::new(if cfg!(windows) { "cmd" } else { "true" }).args(if cfg!(windows) {
                &["/c", "exit"][..]
            } else {
                &[][..]
            }),
        )
        .expect("a program to stand for ffmpeg");
        let mut playing = Playing::new(started, (2, 2));
        playing.pause();
        assert!(playing.paused(), "paused");
        let stopped = playing.clock();
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(playing.clock(), stopped, "the clock does not go on while paused");
        playing.pause();
        std::thread::sleep(Duration::from_millis(30));
        assert!(playing.clock() >= stopped + Duration::from_millis(25), "and goes on once played on");
        let first = frame_of(&[0; 12], (2, 2)).expect("a frame");
        playing.show(Arc::clone(&first));
        playing.show(frame_of(&[1; 12], (2, 2)).expect("a frame"));
        assert_eq!(playing.retired.len(), 1, "the frame before is let go of");
        assert!(Arc::ptr_eq(&playing.retired[0], &first), "that one");
    }
}
