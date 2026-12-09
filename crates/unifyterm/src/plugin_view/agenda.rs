//! A plugin's `agenda` view (`docs/plan-plugins.md`): the events of a day, or of a week, as the
//! plugin gives them for the week shown (`events/list`). The day moves as in the small month (`h`/`l`
//! a day, `j`/`k` a week), the event with `n`/`N`; `w` shows the week, `t` today. What the keys do is here, apart from the window, and
//! tested; so is which events a day has and in which order.

use chrono::{Datelike as _, Days, Local, NaiveDate, TimeZone as _, Timelike as _};
use gpui::{App, ClickEvent, FontWeight, Hsla, SharedString, Window, div, prelude::*, px};
use unifyterm_plugin::types::{Answer as Reply, Event};

use crate::follow::{Follow, Reach};
use crate::inbox::keys::Key;
use crate::inbox::look::Colors;
use crate::theme::Theme;

/// The hours a week shows at least; more when an event is earlier or later.
const FIRST_HOUR: u32 = 8;
const LAST_HOUR: u32 = 20;
/// The height of an hour in the week, in pixels.
const HOUR_HEIGHT: f32 = 40.;
/// A block shorter than this has its time and title on one line.
const BLOCK_TWO_LINES: f32 = 30.;
/// The height of the row of days above the week's hours.
const WEEK_HEAD: f32 = 26.;
/// Narrower than this, the week shows as its day.
pub(crate) const WEEK_NARROWEST: f32 = 900.;
const DAY_MS: i64 = 86_400_000;

/// What a click on a day or an event does: the window's, given the day or the event's place.
pub(crate) type Click = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Whether the keys are on the events (their edge then shows).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Focus {
    Here,
    Elsewhere,
}

/// Events with their places among the day's.
type Placed<'a> = Vec<(usize, &'a Event)>;

/// How a row of an event is drawn.
#[derive(Debug, Clone, Copy)]
struct RowLook {
    chosen: bool,
    past: bool,
}

/// The day's events, or the week's hours, keep the event chosen in sight: its day and its place
/// among the day's.
pub(crate) type Follows = Follow<(NaiveDate, usize)>;

/// A day, or the week it is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Span {
    Day,
    Week,
}

/// A move the keys ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Move {
    /// The next event of the day (or the one before).
    Event(isize),
    /// The day so many days on (or back).
    Day(i64),
    Today,
    /// The day, or the week.
    Span,
    First,
    Last,
}

/// The move a key asks for, when it asks for one.
pub(crate) fn move_of(key: &Key) -> Option<Move> {
    if key.ctrl {
        return None;
    }
    Some(match (key.name.as_str(), key.typed) {
        // The days move as in the small month (0.39): down and up a week, right and left a day.
        (_, Some('j')) | ("down", _) => Move::Day(7),
        (_, Some('k')) | ("up", _) => Move::Day(-7),
        (_, Some('l')) | ("right", _) => Move::Day(1),
        (_, Some('h')) | ("left", _) => Move::Day(-1),
        // The day's events, as a log's hits (0.39).
        (_, Some('n')) => Move::Event(1),
        (_, Some('N')) => Move::Event(-1),
        // A week: capitals, a big step (0.37); [ ] are the views, as in every part.
        (_, Some('L')) => Move::Day(7),
        (_, Some('H')) => Move::Day(-7),
        (_, Some('t')) => Move::Today,
        (_, Some('w')) => Move::Span,
        (_, Some('g')) | ("home", _) => Move::First,
        (_, Some('G')) | ("end", _) => Move::Last,
        _ => return None,
    })
}

/// The agenda shown: its day, its span, the event chosen, and the events of the week read.
#[derive(Debug, Clone)]
pub(crate) struct Agenda {
    pub(crate) day: NaiveDate,
    pub(crate) span: Span,
    /// The event chosen: its place among the day's ([`events_on`]).
    pub(crate) at: usize,
    /// The events the plugin gave for the week `week` (its Monday).
    pub(crate) events: Vec<Event>,
    pub(crate) week: Option<NaiveDate>,
    /// How many weeks were asked for: an answer to one asked before the last is let go.
    pub(crate) asked: u64,
}

impl Agenda {
    pub(crate) fn new(today: NaiveDate) -> Self {
        Self { day: today, span: Span::Day, at: 0, events: Vec::new(), week: None, asked: 0 }
    }

    /// The events of the day shown, in order.
    pub(crate) fn on_day(&self) -> Vec<&Event> {
        events_on(&self.events, self.day)
    }

    pub(crate) fn chosen(&self) -> Option<&Event> {
        self.on_day().get(self.at).copied()
    }

    /// The week to read, when the day shown is out of the one read.
    pub(crate) fn wanted(&self) -> Option<NaiveDate> {
        let monday = monday(self.day);
        (self.week != Some(monday)).then_some(monday)
    }

    /// The week `monday`'s events came: kept, the event chosen kept in its day's bounds.
    pub(crate) fn read(&mut self, monday: NaiveDate, events: Vec<Event>) {
        self.week = Some(monday);
        self.events = events;
        self.at = self.at.min(self.on_day().len().saturating_sub(1));
    }

    /// Chooses the event `id` when the day shown has it.
    pub(crate) fn choose(&mut self, id: &str) -> bool {
        match self.on_day().iter().position(|event| event.id == id) {
            Some(at) => {
                self.at = at;
                true
            }
            None => false,
        }
    }

    /// Moves as `step` says, `today` being today.
    pub(crate) fn step(&mut self, step: Move, today: NaiveDate) {
        let count = self.on_day().len();
        match step {
            Move::Event(by) => {
                self.at = self.at.saturating_add_signed(by).min(count.saturating_sub(1));
            }
            Move::Day(by) => {
                let moved = if by >= 0 {
                    self.day.checked_add_days(Days::new(by.unsigned_abs()))
                } else {
                    self.day.checked_sub_days(Days::new(by.unsigned_abs()))
                };
                self.day = moved.unwrap_or(self.day);
                self.at = 0;
            }
            Move::Today => (self.day, self.at) = (today, 0),
            Move::Span => self.span = if self.span == Span::Day { Span::Week } else { Span::Day },
            Move::First => self.at = 0,
            Move::Last => self.at = count.saturating_sub(1),
        }
    }
}

/// The Monday of `day`'s week.
pub(crate) fn monday(day: NaiveDate) -> NaiveDate {
    day.checked_sub_days(Days::new(u64::from(day.weekday().num_days_from_monday()))).unwrap_or(day)
}

/// The first moment of `day` here, in milliseconds since 1970 (a midnight a change of clocks
/// skips: the first moment of that day there is).
pub(crate) fn start_ms(day: NaiveDate) -> i64 {
    let midnight = day.and_hms_opt(0, 0, 0).unwrap_or_default();
    match Local.from_local_datetime(&midnight).earliest() {
        Some(at) => at.timestamp_millis(),
        None => Local.from_utc_datetime(&midnight).timestamp_millis(),
    }
}

/// The events that are on `day`, those of whole days first, then by when they start: one that
/// gives an end before its start lasts no time, and is on the day it starts.
pub(crate) fn events_on(events: &[Event], day: NaiveDate) -> Vec<&Event> {
    let (from, to) = (start_ms(day), day.succ_opt().map_or(start_ms(day) + DAY_MS, start_ms));
    let mut on: Vec<&Event> = events
        .iter()
        .filter(|event| {
            let end = event.end.max(event.start + 1);
            event.start < to && end > from
        })
        .collect();
    on.sort_by(|a, b| b.all_day.cmp(&a.all_day).then(a.start.cmp(&b.start)).then(a.title.cmp(&b.title)));
    on
}

/// The hours the week shows: from eight to eight, and from the earliest event to the latest.
pub(crate) fn hours(events: &[Event]) -> (u32, u32) {
    events.iter().filter(|event| !event.all_day).fold((FIRST_HOUR, LAST_HOUR), |(first, last), event| {
        let (Some(start), Some(end)) =
            (Local.timestamp_millis_opt(event.start).single(), Local.timestamp_millis_opt(event.end).single())
        else {
            return (first, last);
        };
        let ends_late =
            if end.date_naive() > start.date_naive() { 24 } else { end.hour() + u32::from(end.minute() > 0) };
        (first.min(start.hour()), last.max(ends_late.min(24)))
    })
}

/// A time of day, as `11:00`.
fn clock(ms: i64) -> String {
    Local.timestamp_millis_opt(ms).single().map_or_default(|at| at.format("%H:%M").to_string())
}

/// Hours into the day `day` that `ms` is, as a fraction.
fn hours_into(day: NaiveDate, ms: i64) -> f32 {
    #[expect(
        clippy::cast_precision_loss,
        clippy::as_conversions,
        reason = "milliseconds within a day: exact in f32's range"
    )]
    let into = (ms - start_ms(day)).clamp(0, DAY_MS) as f32;
    into / 3_600_000.
}

/// An answer as a word, and the color it is said in; none for the person's own events.
fn reply(colors: &Colors, answer: Reply) -> Option<(&'static str, Hsla)> {
    match answer {
        Reply::Accepted | Reply::Unknown => None,
        Reply::Invited => Some(("↩ waiting for you", colors.waiting)),
        Reply::Tentative => Some(("maybe", colors.muted)),
        Reply::Declined => Some(("declined", colors.wrong)),
    }
}

/// The small month at the side: the days of the shown day's month, Monday first, the day shown
/// pressed, today ringed, a dot under each day of the week read that has events.
pub(crate) fn month(theme: &Theme, agenda: &Agenda, today: NaiveDate, click: &dyn Fn(NaiveDate) -> Click) -> gpui::Div {
    let colors = Colors::of(theme);
    let first = agenda.day.with_day(1).unwrap_or(agenda.day);
    let start = monday(first);
    let names = ["M", "T", "W", "T", "F", "S", "S"]
        .map(|name| div().flex_1().flex().justify_center().text_size(px(10.5)).text_color(colors.muted).child(name));
    let weeks = (0..6u64).filter_map(|week| {
        let monday = start.checked_add_days(Days::new(week * 7))?;
        (week == 0 || monday.month() == first.month()).then(|| {
            div().flex().children((0..7u64).filter_map(|offset| {
                let day = monday.checked_add_days(Days::new(offset))?;
                let busy = agenda.week == Some(self::monday(day)) && !events_on(&agenda.events, day).is_empty();
                let shown = day == agenda.day;
                Some(
                    div()
                        .id(SharedString::from(format!("day-{day}")))
                        .flex_1()
                        .flex()
                        .flex_col()
                        .items_center()
                        .py(px(2.))
                        .rounded(px(4.))
                        .cursor_pointer()
                        .when(shown, |cell| cell.bg(colors.well))
                        .when(day == today, |cell| cell.border_1().border_color(colors.muted))
                        .text_size(px(11.5))
                        .text_color(if day.month() != first.month() {
                            colors.muted.opacity(0.5)
                        } else if shown || day == today {
                            colors.ink
                        } else {
                            colors.muted
                        })
                        .on_click(click(day))
                        .child(SharedString::from(day.day().to_string()))
                        .child(div().size(px(3.)).rounded_full().when(busy, |dot| dot.bg(colors.accent))),
                )
            }))
        })
    });
    div()
        .flex_none()
        .px_3()
        .py_2()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(
            div()
                .text_size(px(12.))
                .text_color(colors.muted)
                .pb_1()
                .child(SharedString::from(agenda.day.format("%B %Y").to_string())),
        )
        .child(div().flex().children(names))
        .children(weeks)
}

/// The day shown: its date, its events of whole days, its events by time with a line at now, and
/// the event chosen in full, with what its keys do.
pub(crate) struct DayLook<'a> {
    pub(crate) now_ms: i64,
    pub(crate) focus: Focus,
    /// The plugin's keys for an event, as `key`, `what`.
    pub(crate) keys: &'a [(String, String)],
    pub(crate) note: Option<(String, Hsla)>,
    pub(crate) follow: &'a Follows,
}

pub(crate) fn day(theme: &Theme, agenda: &Agenda, shown: &DayLook<'_>, click: &dyn Fn(usize) -> Click) -> gpui::Div {
    let colors = Colors::of(theme);
    let events = agenda.on_day();
    let today = Local::now().date_naive();
    let (whole, timed): (Placed<'_>, Placed<'_>) =
        events.iter().copied().enumerate().partition(|(_, event)| event.all_day);
    let chips = whole.iter().map(|(at, event)| {
        let color = calendar_color(theme, event);
        div()
            .id(("whole", *at))
            .px_2()
            .rounded(px(4.))
            .bg(color.opacity(0.18))
            .text_size(px(11.5))
            .text_color(color)
            .cursor_pointer()
            .when(*at == agenda.at, |chip| chip.border_1().border_color(colors.accent))
            .on_click(click(*at))
            .child(SharedString::from(event.title.clone()))
    });
    let now_at = (agenda.day == today)
        .then(|| timed.iter().position(|(_, event)| event.start > shown.now_ms).unwrap_or(timed.len()));
    let mut rows: Vec<gpui::AnyElement> = Vec::new();
    for (place, (at, event)) in timed.iter().enumerate() {
        if now_at == Some(place) {
            rows.push(now_line(&colors, shown.now_ms));
        }
        let look = RowLook { chosen: *at == agenda.at, past: event.end < shown.now_ms };
        let mark = look.chosen.then(|| shown.follow.mark(Reach::of(place)).into_any_element());
        rows.push(event_row(theme, &colors, event, look, click(*at), mark));
    }
    if now_at == Some(timed.len()) && !timed.is_empty() {
        rows.push(now_line(&colors, shown.now_ms));
    }
    let empty = events
        .is_empty()
        .then(|| div().p_4().text_size(px(12.)).text_color(colors.muted).child("Nothing on this day."));
    let count = match events.len() {
        1 => "1 event".to_owned(),
        many => format!("{many} events"),
    };
    let head = div()
        .flex_none()
        .px_5()
        .py_3()
        .border_b_1()
        .border_color(colors.rule)
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(15.))
                .child(SharedString::from(agenda.day.format("%A, %-d %B").to_string())),
        )
        .child(div().text_size(px(12.)).text_color(colors.muted).child(SharedString::from(if agenda.day == today {
            format!("{count} · today")
        } else {
            count
        })))
        .children((!whole.is_empty()).then(|| div().flex().flex_wrap().gap_1().pt_1().children(chips)));
    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .child(head)
        .child(
            div()
                .id("events")
                .track_scroll(shown.follow.scroll())
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .px_3()
                .py_2()
                .flex()
                .flex_col()
                .gap_1()
                .border_1()
                .border_color(if shown.focus == Focus::Here {
                    colors.accent.opacity(0.5)
                } else {
                    gpui::transparent_black()
                })
                .children(rows)
                .children(empty),
        )
        .children(agenda.chosen().map(|event| detail(&colors, event, shown)))
}

fn calendar_color(theme: &Theme, event: &Event) -> Hsla {
    event
        .calendar
        .as_ref()
        .and_then(|calendar| crate::accent_of(calendar.color, theme))
        .unwrap_or_else(|| Colors::of(theme).muted)
}

fn now_line(colors: &Colors, now_ms: i64) -> gpui::AnyElement {
    div()
        .flex()
        .items_center()
        .gap_2()
        .px_2()
        .child(
            div()
                .w(px(96.))
                .text_size(px(10.5))
                .text_color(colors.wrong)
                .child(SharedString::from(format!("{} now", clock(now_ms)))),
        )
        .child(div().flex_1().h(px(1.)).bg(colors.wrong))
        .into_any_element()
}

/// An event of the day, with the list's mark (`mark`) when it is the event chosen.
fn event_row(
    theme: &Theme,
    colors: &Colors,
    event: &Event,
    look: RowLook,
    click: Click,
    mark: Option<gpui::AnyElement>,
) -> gpui::AnyElement {
    let RowLook { chosen, past } = look;
    let said = reply(colors, event.status);
    div()
        .id(SharedString::from(format!("event-{}", event.id)))
        .flex()
        .items_center()
        .gap_3()
        .px_2()
        .py(px(6.))
        .rounded(px(6.))
        .cursor_pointer()
        .when(chosen, |row| row.bg(colors.well))
        .when(past, |row| row.opacity(0.55))
        .on_click(click)
        .children(mark)
        .child(
            div()
                .w(px(96.))
                .flex_none()
                .text_size(px(12.))
                .text_color(colors.muted)
                .child(SharedString::from(format!("{} – {}", clock(event.start), clock(event.end)))),
        )
        .child(div().w(px(3.)).h(px(30.)).rounded(px(2.)).bg(calendar_color(theme, event)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div().truncate().font_weight(FontWeight::SEMIBOLD).child(SharedString::from(event.title.clone())),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(px(12.))
                        .text_color(colors.muted)
                        .child(SharedString::from(event.place.clone())),
                ),
        )
        .children(said.map(|(word, color)| div().flex_none().text_size(px(11.5)).text_color(color).child(word)))
        .into_any_element()
}

fn detail(colors: &Colors, event: &Event, shown: &DayLook<'_>) -> gpui::Div {
    let line = |label: &'static str, value: gpui::AnyElement| {
        div()
            .flex()
            .gap_3()
            .items_start()
            .text_size(px(12.5))
            .child(div().w(px(48.)).flex_none().text_color(colors.muted).child(label))
            .child(value)
    };
    let when =
        if event.all_day { "all day".to_owned() } else { format!("{} – {}", clock(event.start), clock(event.end)) };
    let people = div().flex().flex_wrap().gap_1().children(event.people.iter().map(|person| {
        let answer = person
            .answer
            .and_then(|answer| reply(colors, answer).map(|(word, _)| word))
            .map(|word| word.trim_start_matches("↩ "));
        let said = match (person.answer, answer) {
            (Some(Reply::Accepted), _) => " ✓".to_owned(),
            (_, Some(word)) => format!(" · {word}"),
            _ => String::new(),
        };
        div()
            .px_2()
            .rounded_full()
            .border_1()
            .border_color(colors.rule)
            .text_size(px(11.5))
            .child(SharedString::from(format!("{}{said}", person.name)))
    }));
    let keys = div().flex().flex_wrap().gap_2().children(shown.keys.iter().map(|(key, what)| {
        div()
            .flex()
            .gap_1()
            .px_2()
            .rounded(px(4.))
            .border_1()
            .border_color(colors.rule)
            .text_size(px(11.5))
            .child(div().text_color(colors.accent).child(SharedString::from(key.clone())))
            .child(SharedString::from(what.clone()))
    }));
    div()
        .flex_none()
        .border_t_1()
        .border_color(colors.rule)
        .px_5()
        .py_3()
        .flex()
        .flex_col()
        .gap_2()
        .child(line("When", div().child(SharedString::from(when)).into_any_element()))
        .when(!event.place.is_empty(), |card| {
            card.child(line("Where", div().child(SharedString::from(event.place.clone())).into_any_element()))
        })
        .when(!event.people.is_empty(), |card| card.child(line("Who", people.into_any_element())))
        .when(!event.text.is_empty(), |card| {
            card.child(line(
                "",
                div().text_color(colors.ink).child(SharedString::from(event.text.clone())).into_any_element(),
            ))
        })
        .child(keys)
        .children(
            shown.note.as_ref().map(|(text, color)| {
                div().text_size(px(11.5)).text_color(*color).child(SharedString::from(text.clone()))
            }),
        )
}

/// The hours a week shows: the first and the last, and how far down an hour of a day is.
#[derive(Debug, Clone, Copy)]
struct Hours {
    first: u32,
    last: u32,
}

impl Hours {
    #[expect(clippy::cast_precision_loss, clippy::as_conversions, reason = "at most 24 hours")]
    fn span(self) -> f32 {
        (self.last - self.first) as f32
    }

    fn height(self) -> f32 {
        WEEK_HEAD + self.span() * HOUR_HEIGHT
    }

    /// How far down `hours` into a day is.
    #[expect(clippy::cast_precision_loss, clippy::as_conversions, reason = "at most 24 hours")]
    fn top(self, hours: f32) -> f32 {
        WEEK_HEAD + (hours - self.first as f32).clamp(0., self.span()) * HOUR_HEIGHT
    }

    /// How far down the hour `hour` is.
    #[expect(clippy::cast_precision_loss, clippy::as_conversions, reason = "at most 24 hours")]
    fn top_of(self, hour: u32) -> f32 {
        self.top(hour as f32)
    }
}

/// An event of the week as a block as long as it lasts: its time and title, on one line when short.
fn block(
    theme: &Theme,
    agenda: &Agenda,
    day: NaiveDate,
    at: usize,
    event: &Event,
    hours: Hours,
    click: Click,
) -> gpui::Stateful<gpui::Div> {
    let colors = Colors::of(theme);
    let (from, to) = (hours_into(day, event.start), hours_into(day, event.end.max(event.start)));
    let (y, bottom) = (hours.top(from), hours.top(to));
    let color = calendar_color(theme, event);
    let time =
        div().flex_none().text_size(px(10.)).text_color(colors.muted).child(SharedString::from(clock(event.start)));
    let title = div().text_size(px(11.)).child(SharedString::from(event.title.clone()));
    let block = div()
        .id(SharedString::from(format!("block-{day}-{}", event.id)))
        .absolute()
        .top(px(y + 1.))
        .left(px(2.))
        .right(px(2.))
        .h(px((bottom - y - 2.).max(16.)))
        .overflow_hidden()
        .rounded(px(4.))
        .bg(color.opacity(0.22))
        .border_l_2()
        .border_color(color)
        .when(day == agenda.day && at == agenda.at, |block| block.border_1().border_color(colors.accent))
        .px_1()
        .cursor_pointer()
        .on_click(click);
    if bottom - y < BLOCK_TWO_LINES {
        block.flex().gap_1().items_center().child(time).child(title.truncate())
    } else {
        block.child(time).child(title)
    }
}

/// One day of the week: its name (and how many whole-day events it has), the hours' lines, its
/// events as blocks.
fn week_column(
    theme: &Theme,
    agenda: &Agenda,
    day: NaiveDate,
    hours: Hours,
    click: &dyn Fn(NaiveDate, usize) -> Click,
    follow: &Follows,
) -> gpui::Div {
    let colors = Colors::of(theme);
    let today = Local::now().date_naive();
    let rules = (hours.first..=hours.last).map(|hour| {
        div().absolute().top(px(hours.top_of(hour))).left_0().right_0().h(px(1.)).bg(colors.rule.opacity(0.5))
    });
    let events = events_on(&agenda.events, day);
    let blocks = events.iter().enumerate().filter(|(_, event)| !event.all_day).map(|(at, event)| {
        let chosen = day == agenda.day && at == agenda.at;
        block(theme, agenda, day, at, event, hours, click(day, at))
            .when(chosen, |block| block.child(follow.mark(Reach::Row)))
    });
    let whole = events.iter().filter(|event| event.all_day).count();
    let head = div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(px(WEEK_HEAD))
        .flex()
        .justify_center()
        .items_center()
        .gap_1()
        .text_size(px(11.5))
        .text_color(if day == agenda.day { colors.ink } else { colors.muted })
        .when(day == agenda.day, |head| head.font_weight(FontWeight::SEMIBOLD))
        .child(SharedString::from(day.format("%a %-d").to_string()))
        .children((whole > 0).then(|| div().text_color(colors.accent).child(SharedString::from(format!("+{whole}")))));
    div()
        .flex_1()
        .min_w_0()
        .relative()
        .h(px(hours.height()))
        .border_l_1()
        .border_color(colors.rule)
        .when(day == today, |column| column.bg(colors.blue.opacity(0.35)))
        .child(head)
        .children(rules)
        .children(blocks)
}

/// The week of the day shown: a column a day, its events as blocks as long as they last; the day
/// shown named in bold, today's column lighter.
pub(crate) fn week(
    theme: &Theme,
    agenda: &Agenda,
    focus: Focus,
    click: &dyn Fn(NaiveDate, usize) -> Click,
    follow: &Follows,
) -> gpui::Div {
    let colors = Colors::of(theme);
    let monday = monday(agenda.day);
    let (first, last) = hours(&agenda.events);
    let hours = Hours { first, last };
    let gutter = div().w(px(44.)).flex_none().relative().h(px(hours.height())).children((first..=last).map(|hour| {
        div()
            .absolute()
            .top(px(hours.top_of(hour) - 7.))
            .right(px(6.))
            .text_size(px(10.))
            .text_color(colors.muted)
            .child(SharedString::from(format!("{hour:02}:00")))
    }));
    let days: Vec<NaiveDate> = (0..7u64).filter_map(|offset| monday.checked_add_days(Days::new(offset))).collect();
    let count: usize = days.iter().map(|day| events_on(&agenda.events, *day).len()).sum();
    let columns = days.iter().map(|day| week_column(theme, agenda, *day, hours, click, follow));
    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .child(
            div()
                .flex_none()
                .px_5()
                .py_3()
                .border_b_1()
                .border_color(colors.rule)
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(15.))
                        .child(SharedString::from(format!("Week of {}", monday.format("%-d %B")))),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(colors.muted)
                        .child(SharedString::from(format!("{count} events · {} chosen", agenda.day.format("%A")))),
                ),
        )
        .child(
            div()
                .id("week")
                .track_scroll(follow.scroll())
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .border_1()
                .border_color(if focus == Focus::Here { colors.accent.opacity(0.5) } else { gpui::transparent_black() })
                .child(div().flex().child(gutter).children(columns)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(day: NaiveDate, hour: u32, minute: u32) -> i64 {
        start_ms(day) + i64::from(hour) * 3_600_000 + i64::from(minute) * 60_000
    }

    fn event(id: &str, start: i64, end: i64) -> Event {
        Event { id: id.into(), title: id.into(), start, end, ..Event::default() }
    }

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).expect("a date")
    }

    #[test]
    fn a_day_has_its_events_whole_days_first_then_by_their_start() {
        let tue = date(2026, 12, 1);
        let wed = date(2026, 12, 2);
        let events = vec![
            event("lunch", at(tue, 12, 30), at(tue, 13, 15)),
            event("standup", at(tue, 9, 30), at(tue, 10, 0)),
            Event { all_day: true, ..event("trip", start_ms(tue), start_ms(date(2026, 12, 3))) },
            event("late", at(tue, 23, 0), at(wed, 1, 0)),
            event("tomorrow", at(wed, 9, 0), at(wed, 10, 0)),
            // A whole day that begins after an event of the night before: whole days still first.
            Event { all_day: true, ..event("holiday", start_ms(wed), start_ms(date(2026, 12, 3))) },
            event("ends-at-midnight", at(tue, 22, 0), start_ms(wed)),
            event("backwards", at(tue, 15, 0), at(tue, 14, 0)),
        ];
        let ids = |day| events_on(&events, day).iter().map(|event| event.id.as_str()).collect::<Vec<_>>();
        assert_eq!(ids(tue), ["trip", "standup", "lunch", "backwards", "ends-at-midnight", "late"]);
        assert_eq!(
            ids(wed),
            ["trip", "holiday", "late", "tomorrow"],
            "whole days first; one past midnight is on both days; one ending at it is not"
        );
        assert_eq!(ids(date(2026, 12, 4)), Vec::<&str>::new());
    }

    #[test]
    fn keys_move_the_event_the_day_and_the_span() {
        let tue = date(2026, 12, 1);
        let mut agenda = Agenda::new(tue);
        agenda.read(
            monday(tue),
            vec![event("a", at(tue, 9, 0), at(tue, 10, 0)), event("b", at(tue, 11, 0), at(tue, 12, 0))],
        );
        let key = |name: &str, typed: Option<char>| Key { name: name.into(), typed, ctrl: false, shift: false };
        let press = |agenda: &mut Agenda, name: &str, typed: Option<char>| {
            let step = move_of(&key(name, typed)).expect("a move");
            agenda.step(step, tue);
        };
        press(&mut agenda, "n", Some('n'));
        press(&mut agenda, "n", Some('n'));
        assert_eq!(agenda.chosen().map(|event| event.id.as_str()), Some("b"), "the last stays the last");
        press(&mut agenda, "n", Some('N'));
        assert_eq!(agenda.at, 0, "N: the event before");
        press(&mut agenda, "n", Some('n'));
        press(&mut agenda, "g", Some('g'));
        assert_eq!(agenda.at, 0);
        // j k: a week down and up, as in the small month; so do the arrows.
        press(&mut agenda, "j", Some('j'));
        assert_eq!((agenda.day, agenda.wanted()), (date(2026, 12, 8), Some(date(2026, 12, 7))), "j: a week on");
        press(&mut agenda, "k", Some('k'));
        assert_eq!(agenda.day, tue, "k: a week back");
        press(&mut agenda, "down", None);
        press(&mut agenda, "up", None);
        assert_eq!(agenda.day, tue, "down and up as j and k");
        agenda.read(monday(tue), agenda.events.clone());
        press(&mut agenda, "l", Some('l'));
        assert_eq!((agenda.day, agenda.at, agenda.chosen().is_none()), (date(2026, 12, 2), 0, true), "an empty day");
        assert_eq!(agenda.wanted(), None, "the same week: nothing to read");
        press(&mut agenda, "h", Some('h'));
        assert_eq!(agenda.day, tue, "h: the day before");
        press(&mut agenda, "l", Some('l'));
        assert_eq!(
            move_of(&Key { name: "]".into(), typed: Some(']'), ctrl: false, shift: false }),
            None,
            "] is the views'"
        );
        press(&mut agenda, "l", Some('L'));
        assert_eq!(agenda.wanted(), Some(date(2026, 12, 7)), "L: the next week; another week: read it");
        press(&mut agenda, "t", Some('t'));
        assert_eq!(agenda.day, tue);
        press(&mut agenda, "w", Some('w'));
        assert_eq!(agenda.span, Span::Week);
        press(&mut agenda, "w", Some('w'));
        assert_eq!(agenda.span, Span::Day);
        assert!(
            move_of(&Key { name: "j".into(), typed: Some('j'), ctrl: true, shift: false }).is_none(),
            "Ctrl+J is not a move"
        );
        assert!(move_of(&key("x", Some('x'))).is_none());
        assert!(agenda.choose("b") && agenda.at == 1);
        assert!(!agenda.choose("gone"));
    }

    #[test]
    fn a_week_down_crosses_the_year_and_n_on_an_empty_day_does_nothing() {
        let mon = date(2026, 12, 28);
        let mut agenda = Agenda::new(mon);
        agenda.read(monday(mon), Vec::new());
        let typed = |c: char| Key { name: c.to_string(), typed: Some(c), ctrl: false, shift: false };
        for c in ['n', 'N', 'n'] {
            agenda.step(move_of(&typed(c)).expect("a move"), mon);
        }
        assert_eq!((agenda.day, agenda.at, agenda.chosen().is_none()), (mon, 0, true), "no event: nowhere to go");
        agenda.step(move_of(&typed('j')).expect("a move"), mon);
        assert_eq!((agenda.day, agenda.wanted()), (date(2027, 1, 4), Some(date(2027, 1, 4))), "into the next year");
        agenda.step(move_of(&typed('k')).expect("a move"), mon);
        agenda.step(move_of(&typed('k')).expect("a move"), mon);
        assert_eq!(agenda.day, date(2026, 12, 21));
        assert!(move_of(&Key { ctrl: true, ..typed('n') }).is_none(), "Ctrl+N is not a move");
    }

    #[test]
    fn a_week_read_keeps_the_chosen_event_in_its_day_and_starts_on_monday() {
        let sun = date(2026, 12, 6);
        assert_eq!(monday(sun), date(2026, 11, 30));
        assert_eq!(monday(date(2026, 11, 30)), date(2026, 11, 30));
        let mut agenda = Agenda::new(sun);
        agenda.at = 5;
        agenda.read(monday(sun), vec![event("one", at(sun, 10, 0), at(sun, 11, 0))]);
        assert_eq!(agenda.at, 0, "five is beyond the one there is");
        agenda.read(monday(sun), Vec::new());
        assert_eq!((agenda.at, agenda.chosen().is_none()), (0, true));
    }

    #[test]
    fn the_week_shows_eight_to_eight_and_more_when_an_event_is_out_of_it() {
        let tue = date(2026, 12, 1);
        assert_eq!(hours(&[]), (8, 20));
        assert_eq!(hours(&[event("a", at(tue, 9, 0), at(tue, 10, 0))]), (8, 20));
        assert_eq!(hours(&[event("early", at(tue, 6, 30), at(tue, 7, 0))]), (6, 20));
        assert_eq!(
            hours(&[event("late", at(tue, 20, 0), at(tue, 21, 15))]),
            (8, 22),
            "ends past the hour: its hour shows"
        );
        assert_eq!(hours(&[event("night", at(tue, 22, 0), at(date(2026, 12, 2), 1, 0))]), (8, 24));
        let whole = Event { all_day: true, ..event("trip", start_ms(tue), start_ms(date(2026, 12, 3))) };
        assert_eq!(hours(&[whole]), (8, 20), "a whole day is not drawn in the hours");
    }
}
