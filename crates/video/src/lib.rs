//! Videos, read through ffmpeg: which files are videos (by their names), a video's first frame, its
//! size and rate (ffprobe), and its frames decoded at a size to raw RGB, with the pace they are
//! drawn at. For `ut view` (in the terminal) and the window (a plugin's details, its preview).
//!
//! ffmpeg is not found here: the caller gives the command for it ([`std::process::Command`]), so
//! that `ut` runs the one on its shell's `PATH`, and the window the one the person's shell finds,
//! with no console window of its own.

use std::fmt;
use std::io;
use std::process::{Command, Stdio};
use std::time::Duration;

/// The file names played as videos.
pub const EXTENSIONS: [&str; 9] = ["mp4", "m4v", "mkv", "webm", "mov", "avi", "wmv", "flv", "mpg"];

/// How ffmpeg is installed on this system, one line.
#[cfg(windows)]
pub const INSTALL: &str = "winget install Gyan.FFmpeg";
#[cfg(target_os = "macos")]
pub const INSTALL: &str = "brew install ffmpeg";
#[cfg(not(any(windows, target_os = "macos")))]
pub const INSTALL: &str = "sudo apt install ffmpeg (or your system's package manager)";

/// Whether `file` is named as a video.
#[must_use]
pub fn is_video(file: &str) -> bool {
    std::path::Path::new(file)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| EXTENSIONS.iter().any(|known| extension.eq_ignore_ascii_case(known)))
}

/// Why a video was not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unread {
    /// The program (ffmpeg or ffprobe) is not there.
    NoProgram(&'static str),
    /// It ran, and gave nothing: what it or the system said.
    Failed(String),
}

impl fmt::Display for Unread {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoProgram(program) => write!(formatter, "needs {program} (install: {INSTALL})"),
            Self::Failed(why) => write!(formatter, "{why}"),
        }
    }
}

/// `program`'s failure to start, as an [`Unread`].
fn not_started(program: &'static str, error: &io::Error) -> Unread {
    if error.kind() == io::ErrorKind::NotFound {
        Unread::NoProgram(program)
    } else {
        Unread::Failed(format!("{program}: {error}"))
    }
}

/// The video `file`'s first frame, as PNG bytes; `ffmpeg` runs it.
///
/// # Errors
/// ffmpeg is not there, or found no frame.
pub fn first_frame(mut ffmpeg: Command, file: &str) -> Result<Vec<u8>, Unread> {
    let output = ffmpeg
        .args(["-v", "error", "-nostdin", "-i", file, "-frames:v", "1", "-f", "image2pipe", "-vcodec", "png", "-"])
        .stdin(Stdio::null())
        .output()
        .map_err(|error| not_started("ffmpeg", &error))?;
    if output.stdout.is_empty() {
        return Err(Unread::Failed(format!(
            "{file}: ffmpeg found no frame: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(output.stdout)
}

/// What ffprobe says of a video's first stream.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Probe {
    pub width: u32,
    pub height: u32,
    pub fps: f64,
}

/// ffprobe's `width,height,avg_frame_rate` line, as `64,64,10/1`.
#[must_use]
pub fn parse_probe(line: &str) -> Option<Probe> {
    let mut parts = line.trim().split(',');
    let width = parts.next()?.parse().ok().filter(|width| *width > 0)?;
    let height = parts.next()?.parse().ok().filter(|height| *height > 0)?;
    let rate = parts.next()?;
    let fps = match rate.split_once('/') {
        Some((top, bottom)) => top.parse::<f64>().ok()? / bottom.parse::<f64>().ok().filter(|bottom| *bottom > 0.0)?,
        None => rate.parse().ok()?,
    };
    (fps.is_finite() && fps > 0.0).then_some(Probe { width, height, fps })
}

/// The size and rate of the video `file`; `ffprobe` runs it.
///
/// # Errors
/// ffprobe is not there, or found no video stream.
pub fn probe(mut ffprobe: Command, file: &str) -> Result<Probe, Unread> {
    let output = ffprobe
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height,avg_frame_rate"])
        .args(["-of", "csv=p=0", file])
        .stdin(Stdio::null())
        .output()
        .map_err(|error| not_started("ffprobe", &error))?;
    let said = String::from_utf8_lossy(&output.stdout);
    let first = said.lines().next().unwrap_or_default();
    parse_probe(first).ok_or_else(|| {
        let why = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        Unread::Failed(format!(
            "{file}: no video stream ffprobe can read{}",
            if why.is_empty() { String::new() } else { format!(": {why}") }
        ))
    })
}

/// `ffmpeg` made to decode the video `file` to raw RGB frames of `width` × `height` (each `width *
/// height * 3` bytes) at `fps` on its standard output; standard input and error are let go. It is
/// not started: the caller starts it, as it starts its programs.
#[must_use]
pub fn decoding(mut ffmpeg: Command, file: &str, (width, height): (u32, u32), fps: f64) -> Command {
    let filter = format!("scale={width}:{height},fps={fps}");
    ffmpeg
        .args(["-v", "error", "-nostdin", "-i", file, "-vf", &filter, "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    ffmpeg
}

/// What to do with a frame due at `due` when the next is due at `next`, at `now`.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Step {
    /// Too early: wait this long, then draw it.
    Wait(Duration),
    Draw,
    /// The next frame is due already: this one is skipped.
    Drop,
}

/// What to do with a frame, as [`Step`] says: frames are drawn at their pace, and those drawing
/// fell behind on are dropped.
#[must_use]
pub fn step(due: Duration, next: Duration, now: Duration) -> Step {
    if now >= next {
        Step::Drop
    } else if now < due {
        Step::Wait(due.saturating_sub(now))
    } else {
        Step::Draw
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn videos_are_told_by_their_names() {
        assert!(is_video("clip.MP4"), "any case");
        assert!(is_video("C:/a/b.webm"), "a path");
        assert!(!is_video("photo.png"), "a picture");
        assert!(!is_video("mp4"), "a name with no extension");
    }

    #[test]
    fn ffprobe_lines_are_read() {
        assert_eq!(parse_probe("64,64,10/1\n"), Some(Probe { width: 64, height: 64, fps: 10.0 }));
        assert_eq!(
            parse_probe("1920,1080,30000/1001").map(|probe| (probe.fps * 1000.0).round()),
            Some(29970.0),
            "a fraction"
        );
        assert_eq!(parse_probe("64,64,0/0"), None, "no rate");
        assert_eq!(parse_probe("0,64,25/1"), None, "no width");
        assert_eq!(parse_probe(""), None, "nothing");
    }

    /// Frames due every 100 ms; drawing frame `n` takes `costs[n]` ms. Which are drawn.
    fn played(costs: &[u64]) -> Vec<bool> {
        let period = Duration::from_millis(100);
        let mut now = Duration::ZERO;
        let mut drawn = Vec::new();
        for (number, cost) in costs.iter().enumerate() {
            let number = u32::try_from(number).expect("a few frames");
            let (due, next) = (period * number, period * (number + 1));
            match step(due, next, now) {
                Step::Wait(left) => {
                    now += left + Duration::from_millis(*cost);
                    drawn.push(true);
                }
                Step::Draw => {
                    now += Duration::from_millis(*cost);
                    drawn.push(true);
                }
                Step::Drop => drawn.push(false),
            }
        }
        drawn
    }

    #[test]
    fn frames_keep_the_pace_and_late_ones_are_dropped() {
        assert_eq!(played(&[10, 10, 10, 10]), [true, true, true, true], "fast enough: every frame");
        // Frame 1 takes 250 ms: it ends at 350 ms, when frames 2 (200) and 3 (300) are past due.
        assert_eq!(played(&[10, 250, 10, 10, 10]), [true, true, false, true, true], "one late");
        assert_eq!(played(&[10, 450, 10, 10, 10, 10]), [true, true, false, false, false, true], "three late");
        assert_eq!(
            step(Duration::from_millis(100), Duration::from_millis(200), Duration::from_millis(40)),
            Step::Wait(Duration::from_millis(60)),
            "early: waits"
        );
    }

    #[test]
    fn a_missing_program_says_how_to_install_it() {
        let missing = first_frame(Command::new("no-such-ffmpeg-anywhere"), "a.mp4");
        assert_eq!(missing, Err(Unread::NoProgram("ffmpeg")), "not there");
        let said = Unread::NoProgram("ffmpeg").to_string();
        assert!(said.starts_with("needs ffmpeg (install: ") && said.contains(INSTALL), "{said}");
        let probed = probe(Command::new("no-such-ffprobe-anywhere"), "a.mp4");
        assert_eq!(probed, Err(Unread::NoProgram("ffprobe")), "not there");
    }
}
