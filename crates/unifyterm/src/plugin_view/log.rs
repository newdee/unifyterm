//! A plugin's `log` view (`docs/plan-plugins.md`, `log`): lines that keep coming from a stream the
//! plugin opens (`log/open`, then `log/lines` and `log/ended`, and `log/close` when it is no longer
//! shown). The newest lines are kept ([`Log::keep`]); the view follows the newest or stays where it
//! was; lines are filtered by level and by a word; ANSI colors are drawn in the theme's. What the
//! keys do and which lines show are here, apart from the window, and tested.

use std::collections::VecDeque;

use unifyterm_plugin::types::{Level, LogLine, Millis};

use crate::inbox::keys::Key;

/// The lines kept by default, and the bounds of `[plugins.NAME] log_lines`.
pub(crate) const KEEP_DEFAULT: usize = 10_000;

/// A color of the eight ANSI ones, by its number (0 black … 7 white); bright ones are the same.
pub(crate) type Ansi = u8;

/// A piece of a line in one look.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Span {
    pub(crate) text: String,
    pub(crate) color: Option<Ansi>,
    pub(crate) bold: bool,
}

/// A line as kept: its words in pieces of color, its words alone (searched), and what came with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Line {
    /// Its number in the stream as kept, counting from the first line ever kept: a line keeps it
    /// while older ones go, so a stopped view still shows the same lines.
    pub(crate) seq: u64,
    pub(crate) time: Millis,
    pub(crate) spans: Vec<Span>,
    pub(crate) plain: String,
    pub(crate) level: Option<Level>,
    pub(crate) source: Option<String>,
}

/// `text` read for its ANSI colors: the eight foreground colors (and their bright ones) and bold
/// kept, every other escape sequence and control character left out (a tab is kept).
pub(crate) fn spans(text: &str) -> Vec<Span> {
    let mut spans: Vec<Span> = Vec::new();
    let mut style = Style::default();
    let mut words = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            match chars.peek() {
                Some('[') => {
                    chars.next();
                    let mut params = String::new();
                    let mut last = None;
                    for c in chars.by_ref() {
                        if ('\u{40}'..='\u{7e}').contains(&c) {
                            last = Some(c);
                            break;
                        }
                        params.push(c);
                    }
                    if last == Some('m') {
                        put(&mut words, style, &mut spans);
                        style = sgr(&params, style);
                    }
                }
                Some(']') => {
                    // An operating system command: to BEL, or to ESC \.
                    chars.next();
                    while let Some(c) = chars.next() {
                        if c == '\u{7}' || (c == '\u{1b}' && chars.peek() == Some(&'\\')) {
                            if c == '\u{1b}' {
                                chars.next();
                            }
                            break;
                        }
                    }
                }
                Some(_) => {
                    chars.next();
                }
                None => {}
            }
        } else if c == '\t' || !c.is_control() {
            words.push(c);
        }
    }
    put(&mut words, style, &mut spans);
    spans
}

/// How the words are drawn at a point of a line: a color of the eight, and bold or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Style {
    color: Option<Ansi>,
    bold: bool,
}

/// The words gathered so far, as a piece of `color` and `bold` (joined to the last piece when it
/// looks the same).
fn put(words: &mut String, style: Style, spans: &mut Vec<Span>) {
    if words.is_empty() {
        return;
    }
    match spans.last_mut() {
        Some(last) if last.color == style.color && last.bold == style.bold => last.text.push_str(words),
        _ => spans.push(Span { text: std::mem::take(words), color: style.color, bold: style.bold }),
    }
    words.clear();
}

/// A select graphic rendition's parameters applied to the color and the boldness.
fn sgr(params: &str, style: Style) -> Style {
    let Style { mut color, mut bold } = style;
    let numbers: Vec<u16> = if params.is_empty() {
        vec![0]
    } else {
        params.split([';', ':']).map(|part| part.parse().unwrap_or(0)).collect()
    };
    let mut at = 0;
    while at < numbers.len() {
        match numbers[at] {
            0 => (color, bold) = (None, false),
            1 => bold = true,
            22 => bold = false,
            39 => color = None,
            code @ 30..=37 => color = u8::try_from(code - 30).ok(),
            code @ 90..=97 => color = u8::try_from(code - 90).ok(),
            // 256 colors or true color: their numbers are passed over, the color left as it was.
            38 | 48 => at += if numbers.get(at + 1) == Some(&5) { 2 } else { 4 },
            _ => {}
        }
        at += 1;
    }
    Style { color, bold }
}

/// The least level shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Least {
    #[default]
    All,
    Info,
    Warn,
    Error,
}

impl Least {
    fn next(self) -> Self {
        match self {
            Self::All => Self::Info,
            Self::Info => Self::Warn,
            Self::Warn => Self::Error,
            Self::Error => Self::All,
        }
    }

    pub(crate) fn word(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Info => "info and up",
            Self::Warn => "warnings and up",
            Self::Error => "errors",
        }
    }

    /// Whether a line of `level` shows: one with no level (or one unknown) counts as info.
    fn keeps(self, level: Option<Level>) -> bool {
        let rank = match level {
            Some(Level::Trace) => 0,
            Some(Level::Debug) => 1,
            Some(Level::Info | Level::Unknown) | None => 2,
            Some(Level::Warn) => 3,
            Some(Level::Error) => 4,
        };
        let least = match self {
            Self::All => 0,
            Self::Info => 2,
            Self::Warn => 3,
            Self::Error => 4,
        };
        rank >= least
    }
}

/// Whether the view keeps up with the newest lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Follow {
    On,
    /// Stopped where it was: how many lines came since.
    Paused {
        newer: usize,
    },
}

/// How the stream is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Stream {
    /// Not open: the view is not shown, or the plugin is not up.
    Closed,
    /// `log/open` asked: the answer to this ask is awaited.
    Opening(u64),
    Open {
        id: String,
    },
    /// It ended, and why.
    Ended(String),
}

/// A switch the keys turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shown {
    Yes,
    No,
}

impl Shown {
    fn turned(self) -> Self {
        if self == Self::Yes { Self::No } else { Self::Yes }
    }
}

/// What a key on the log asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Asked {
    /// Stop where it is, or follow again.
    Pause,
    /// The newest line, following again.
    End,
    Top,
    /// The next hit of the search (1), or the one before (-1).
    Hit(isize),
    /// Only the lines with the word searched for, or all.
    Only,
    /// The next least level.
    Level,
    Times,
    Wrap,
    Copy,
    /// The stream opened again (it ended).
    Reopen,
    /// Up or down a line, stopping.
    Line(isize),
}

/// What a key asks of the log; none: another's (a search, leaving, the views).
pub(crate) fn asked_of(key: &Key) -> Option<Asked> {
    if key.ctrl {
        return None;
    }
    Some(match (key.name.as_str(), key.typed) {
        (_, Some(' ')) | ("space", _) => Asked::Pause,
        (_, Some('G')) | ("end", _) => Asked::End,
        (_, Some('g')) | ("home", _) => Asked::Top,
        (_, Some('n')) => Asked::Hit(1),
        (_, Some('N')) => Asked::Hit(-1),
        // As in less (0.37); f is the next filter, as in every part.
        (_, Some('&')) => Asked::Only,
        (_, Some('v')) => Asked::Level,
        (_, Some('t')) => Asked::Times,
        (_, Some('w')) => Asked::Wrap,
        (_, Some('y')) => Asked::Copy,
        (_, Some('o')) => Asked::Reopen,
        (_, Some('j')) | ("down", _) => Asked::Line(1),
        (_, Some('k')) | ("up", _) => Asked::Line(-1),
        _ => return None,
    })
}

/// What `H` and `L` ask of a log with its volume: the bar before, or after, the one chosen.
pub(crate) fn bar_of(key: &Key) -> Option<isize> {
    match key.typed.filter(|_| !key.ctrl) {
        Some('H') => Some(-1),
        Some('L') => Some(1),
        _ => None,
    }
}
/// The log shown: its stream, its lines, and how they are shown.
#[derive(Debug, Clone)]
pub(crate) struct Log {
    pub(crate) lines: VecDeque<Line>,
    /// The most lines kept: older ones go.
    pub(crate) keep: usize,
    /// Lines went because there were more than [`Log::keep`].
    pub(crate) dropped: bool,
    pub(crate) stream: Stream,
    /// What the stream is the log of (an action's `open`), and its title and sources as opened.
    pub(crate) item: Option<String>,
    pub(crate) title: String,
    pub(crate) sources: Vec<String>,
    pub(crate) follow: Follow,
    pub(crate) least: Least,
    /// Only the lines with the word searched for.
    pub(crate) only: Shown,
    pub(crate) times: Shown,
    pub(crate) wrap: Shown,
    /// The line at the cursor (stopped), as a place among the lines kept.
    pub(crate) cursor: Option<usize>,
    /// How many opens were asked: an answer to one asked before the last is let go.
    pub(crate) asked: u64,
    /// The number the next line kept gets.
    next_seq: u64,
    /// Lines that came for a stream before the answer naming it (the plugin may send them first):
    /// kept till the answer comes, then taken if it names their stream.
    pub(crate) early: Vec<unifyterm_plugin::types::LogLines>,
    /// The bar of the volume chosen (`H`, `L`), by a moment in it; none: none chosen (0.26).
    pub(crate) bar: Option<Millis>,
}

/// The most messages of lines kept for a stream not yet named.
pub(crate) const EARLY_MOST: usize = 16;

impl Default for Log {
    fn default() -> Self {
        Self {
            lines: VecDeque::new(),
            keep: KEEP_DEFAULT,
            dropped: false,
            stream: Stream::Closed,
            item: None,
            title: String::new(),
            sources: Vec::new(),
            follow: Follow::On,
            least: Least::All,
            only: Shown::No,
            times: Shown::Yes,
            wrap: Shown::No,
            cursor: None,
            asked: 0,
            next_seq: 0,
            early: Vec::new(),
            bar: None,
        }
    }
}

impl Log {
    /// The log of another view, or of the same view's other stream (another filter): no lines, no
    /// cursor, following. How many lines it keeps, how it shows them, and the counts go on.
    pub(crate) fn fresh(&self) -> Self {
        Self {
            keep: self.keep,
            least: self.least,
            times: self.times,
            wrap: self.wrap,
            asked: self.asked,
            next_seq: self.next_seq,
            ..Self::default()
        }
    }

    /// The stream of `item` begins anew: no lines yet (another item), following, no bar chosen.
    pub(crate) fn begin(&mut self, item: Option<String>) {
        if self.item != item {
            self.lines.clear();
            self.dropped = false;
        }
        self.item = item;
        self.go_on();
    }

    /// The line numbered `seq`, while it is kept.
    pub(crate) fn by_seq(&self, seq: u64) -> Option<&Line> {
        let first = self.lines.front()?.seq;
        self.lines.get(usize::try_from(seq.checked_sub(first)?).ok()?)
    }

    /// The numbers of the lines at `places` (places among the lines kept).
    pub(crate) fn seqs(&self, places: &[usize]) -> Vec<u64> {
        places.iter().filter_map(|at| self.lines.get(*at)).map(|line| line.seq).collect()
    }

    /// The time of the newest line kept: a stream opened again goes on from there.
    pub(crate) fn since(&self) -> Option<Millis> {
        self.lines.back().map(|line| line.time).filter(|time| *time > 0)
    }

    /// Whether `stream` is the one open.
    pub(crate) fn is_open(&self, stream: &str) -> bool {
        matches!(&self.stream, Stream::Open { id } if id == stream)
    }

    /// Lines of the open stream came: kept after the others (the oldest going past [`Log::keep`]).
    /// While stopped, the lines it stops on stay the same lines; how many came is counted.
    pub(crate) fn push(&mut self, lines: Vec<LogLine>) {
        let came = lines.len();
        for line in lines {
            let spans = spans(&line.text);
            let plain = spans.iter().map(|span| span.text.as_str()).collect();
            let seq = self.next_seq;
            self.next_seq += 1;
            self.lines.push_back(Line { seq, time: line.time, spans, plain, level: line.level, source: line.source });
        }
        let over = self.lines.len().saturating_sub(self.keep);
        if over > 0 {
            self.lines.drain(..over);
            self.dropped = true;
            self.cursor = self.cursor.and_then(|at| at.checked_sub(over));
        }
        if let Follow::Paused { newer } = &mut self.follow {
            *newer += came;
        }
    }

    /// The lines shown, as places among the lines kept: of the least level and up, and, when
    /// only those, with `query` in them (case aside).
    pub(crate) fn shown(&self, query: &str) -> Vec<usize> {
        let query = query.trim().to_lowercase();
        let only = self.only == Shown::Yes && !query.is_empty();
        (0..self.lines.len())
            .filter(|at| {
                let line = &self.lines[*at];
                self.least.keeps(line.level) && (!only || line.plain.to_lowercase().contains(&query))
            })
            .collect()
    }

    /// The next line of `shown` with `query` in it after the cursor (`by` 1), or before it (-1),
    /// round; the cursor goes there and the view stops. None: no line has it.
    pub(crate) fn hit(&mut self, shown: &[usize], query: &str, by: isize) -> Option<usize> {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return None;
        }
        let hits: Vec<usize> =
            shown.iter().copied().filter(|at| self.lines[*at].plain.to_lowercase().contains(&query)).collect();
        let found = match (self.cursor, by > 0) {
            (Some(at), true) => hits.iter().copied().find(|hit| *hit > at).or_else(|| hits.first().copied()),
            (Some(at), false) => hits.iter().copied().rev().find(|hit| *hit < at).or_else(|| hits.last().copied()),
            (None, true) => hits.first().copied(),
            (None, false) => hits.last().copied(),
        }?;
        self.cursor = Some(found);
        self.stop();
        Some(found)
    }

    /// The view stops where it is.
    pub(crate) fn stop(&mut self) {
        if self.follow == Follow::On {
            self.follow = Follow::Paused { newer: 0 };
        }
    }

    /// The view follows the newest line again; no bar of the volume is chosen.
    pub(crate) fn go_on(&mut self) {
        (self.follow, self.cursor, self.bar) = (Follow::On, None, None);
    }

    /// The bar `by` bars from the one chosen (none chosen: the newest) chosen; the cursor goes to
    /// its first line among `shown` (none shown in it: the next shown after it), and the view stops.
    pub(crate) fn choose_bar(&mut self, shown: &[usize], by: isize) {
        let volume = volume_of(self);
        let Some(last) = volume.bars.len().checked_sub(1) else { return };
        let place = match self.bar.and_then(|moment| volume.place_of(moment)) {
            Some(place) => place.saturating_add_signed(by).min(last),
            None => last,
        };
        let start = volume.bars[place].start;
        self.bar = Some(start);
        if let Some(at) = shown.iter().copied().find(|at| self.lines[*at].time >= start) {
            self.cursor = Some(at);
        }
        self.stop();
    }

    /// Moves the cursor a line among `shown` (from the newest when there is none); the view stops.
    pub(crate) fn line(&mut self, shown: &[usize], by: isize) {
        let Some(last) = shown.len().checked_sub(1) else { return };
        let place = self.cursor.and_then(|at| shown.iter().position(|line| *line >= at)).unwrap_or(last);
        let place = place.saturating_add_signed(by).min(last);
        self.cursor = Some(shown[place]);
        self.stop();
    }

    /// The words of the line at the cursor, else of the newest shown.
    pub(crate) fn copied(&self, shown: &[usize]) -> Option<String> {
        let at = self.cursor.filter(|at| shown.contains(at)).or_else(|| shown.last().copied())?;
        Some(self.lines[at].plain.clone())
    }

    /// Does what a key asked that is the log's alone; whether the stream is to be opened again.
    pub(crate) fn take(&mut self, asked: Asked, shown: &[usize], query: &str) -> Taken {
        match asked {
            Asked::Pause => match self.follow {
                Follow::On => self.stop(),
                Follow::Paused { .. } => self.go_on(),
            },
            Asked::End => self.go_on(),
            Asked::Top => {
                self.cursor = shown.first().copied();
                self.stop();
            }
            Asked::Hit(by) => {
                if self.hit(shown, query, by).is_none() {
                    return Taken::Said(if query.trim().is_empty() {
                        "nothing searched for: / searches".to_owned()
                    } else {
                        format!("no line has “{}”", query.trim())
                    });
                }
            }
            Asked::Only => self.only = self.only.turned(),
            Asked::Level => self.least = self.least.next(),
            Asked::Times => self.times = self.times.turned(),
            Asked::Wrap => self.wrap = self.wrap.turned(),
            Asked::Line(by) => self.line(shown, by),
            Asked::Copy => return self.copied(shown).map_or(Taken::Said("no line to copy".to_owned()), Taken::Copy),
            Asked::Reopen => return Taken::Reopen,
        }
        Taken::Done
    }
}

/// How long the volume's bars may be, shortest first: the shortest that fits the lines' span in
/// [`BARS_MOST`] bars.
pub(crate) const BAR_LENGTHS: [Millis; 10] =
    [1000, 5000, 10_000, 30_000, 60_000, 300_000, 900_000, 3_600_000, 21_600_000, 86_400_000];
/// The most bars of the volume.
pub(crate) const BARS_MOST: usize = 60;

/// A bar of the volume: when it starts, and how many lines in it are errors, warnings, the rest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Bar {
    pub(crate) start: Millis,
    pub(crate) errors: usize,
    pub(crate) warnings: usize,
    pub(crate) rest: usize,
}

impl Bar {
    pub(crate) fn total(&self) -> usize {
        self.errors + self.warnings + self.rest
    }
}

/// A bar's length as words: "1s", "30s", "5m", "1h", "1d".
pub(crate) fn length_words(length: Millis) -> String {
    match length {
        86_400_000.. => format!("{}d", length / 86_400_000),
        3_600_000.. => format!("{}h", length / 3_600_000),
        60_000.. => format!("{}m", length / 60_000),
        _ => format!("{}s", length / 1000),
    }
}

/// Every line kept counted in bars of one length, from the oldest line's bar to the newest's
/// (empty ones too), no more than [`BARS_MOST`]; lines with no time are not counted.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Volume {
    /// How long each bar is.
    pub(crate) length: Millis,
    pub(crate) bars: Vec<Bar>,
}

impl Volume {
    /// The place of the bar `moment` is in; none: before or after them all.
    pub(crate) fn place_of(&self, moment: Millis) -> Option<usize> {
        let first = self.bars.first()?.start;
        // Before the first bar is none (a division would round it into the first).
        let since = moment.checked_sub(first).filter(|since| *since >= 0)?;
        let place = usize::try_from(since.checked_div(self.length)?).ok()?;
        (place < self.bars.len()).then_some(place)
    }
}

/// The volume of every line `log` has: when something went wrong, whatever level or words are
/// shown (20.4).
pub(crate) fn volume_of(log: &Log) -> Volume {
    let times = || log.lines.iter().map(|line| line.time).filter(|time| *time > 0);
    let (Some(oldest), Some(newest)) = (times().min(), times().max()) else { return Volume::default() };
    // How many bars of `length` hold the lines, each bar starting at a whole number of them.
    let bars_of = |length: Millis| (newest - (oldest - oldest.rem_euclid(length))) / length + 1;
    let most = Millis::try_from(BARS_MOST).unwrap_or(Millis::MAX);
    let length = BAR_LENGTHS
        .iter()
        .copied()
        .find(|length| bars_of(*length) <= most)
        .unwrap_or(BAR_LENGTHS[BAR_LENGTHS.len() - 1]);
    // Longer than the longest bars hold: the newest of them only (the older lines are not counted).
    let first = (oldest - oldest.rem_euclid(length)).max(newest - newest.rem_euclid(length) - (most - 1) * length);
    let count = usize::try_from((newest - first) / length).map_or(1, |last| last + 1);
    let bars: Vec<Bar> = (0..count)
        .map(|place| Bar { start: first + length * Millis::try_from(place).unwrap_or(0), ..Bar::default() })
        .collect();
    let mut volume = Volume { length, bars };
    for line in &log.lines {
        // One place for every line: a line before the first bar (or with no time) is in none.
        let Some(place) = volume.place_of(line.time).filter(|_| line.time > 0) else { continue };
        let bar = &mut volume.bars[place];
        match line.level {
            Some(Level::Error) => bar.errors += 1,
            Some(Level::Warn) => bar.warnings += 1,
            _ => bar.rest += 1,
        }
    }
    volume
}

/// What came of a key the log took.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Taken {
    Done,
    /// A line for the person.
    Said(String),
    /// These words to the clipboard.
    Copy(String),
    /// The stream to be opened again.
    Reopen,
}

#[cfg(test)]
mod tests;
