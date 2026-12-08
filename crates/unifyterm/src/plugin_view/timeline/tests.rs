use unifyterm_plugin::manifest::{Rule, StateColor};
use unifyterm_plugin::types::{RowTone, Segment};

use std::cmp::Reverse;

use super::*;

const MIN: i64 = 60_000;

fn row(id: &str, parent: Option<&str>, segments: &[(i64, Option<i64>, &str)]) -> SpanRow {
    SpanRow {
        id: id.into(),
        parent: parent.map(str::to_owned),
        label: id.into(),
        segments: segments
            .iter()
            .map(|(start, end, state)| Segment { start: *start, end: *end, state: (*state).into() })
            .collect(),
    }
}

fn ci() -> Rule {
    let named = |state: &str| StateColor { state: state.into(), color: RowTone::Faint };
    Rule { states: vec![named("queued"), named("success"), named("running"), named("failure")], ..Rule::default() }
}

fn timeline(rows: Vec<SpanRow>) -> Timeline {
    let mut timeline = Timeline::default();
    timeline.read(SpansList { rows });
    timeline
}

fn key(typed: char) -> Key {
    Key { name: typed.to_string(), typed: Some(typed), ctrl: false, shift: typed.is_uppercase() }
}

fn drawn(start: i64, end: Option<i64>, state: &str) -> Drawn {
    Drawn { start, end, state: state.into() }
}

#[test]
fn a_parent_shows_the_most_pressing_state_under_it_at_each_moment() {
    let now = 10 * MIN;
    let shown = timeline(vec![
        row("job", None, &[]),
        row("a", Some("job"), &[(0, Some(2 * MIN), "success"), (2 * MIN, Some(4 * MIN), "failure")]),
        row("b", Some("job"), &[(MIN, Some(3 * MIN), "running"), (5 * MIN, None, "running")]),
        row("own", None, &[(0, Some(MIN), "queued")]),
        row("kid", Some("own"), &[(0, Some(9 * MIN), "failure")]),
    ]);
    let rule = ci();
    let all = shown.drawn(Some(&rule), now);
    assert_eq!(
        all[0],
        [
            drawn(0, Some(MIN), "success"),
            drawn(MIN, Some(2 * MIN), "running"),
            drawn(2 * MIN, Some(4 * MIN), "failure"),
            drawn(5 * MIN, None, "running"),
        ],
        "a gap where none is under it; going on now as the row under it does"
    );
    assert_eq!(all[3], [drawn(0, Some(MIN), "queued")], "a parent's own segments are its");
    // With no rule, every state weighs the same: the first found at each moment.
    let plain = shown.drawn(None, now);
    assert_eq!(plain[0].first(), Some(&drawn(0, Some(2 * MIN), "success")));
    assert_eq!(state_at(&all[0], 90_000, now), Some("running"));
    assert_eq!(state_at(&all[0], 4 * MIN + 1, now), None, "between segments");
    assert_eq!(state_at(&all[0], 9 * MIN, now), Some("running"), "a segment going on reaches now");
    assert_eq!(span_of(&all, now), (0, now));
    assert_eq!(span_of(&[], now), (now - 3_600_000, now), "nothing: the hour before now");
    assert_eq!(span_of(&[vec![drawn(5, Some(5), "x")]], now), (5, 1005), "never shorter than a second");
}

#[test]
fn rows_are_a_tree_folded_searched_and_cut_where_they_go_round() {
    let mut shown = timeline(vec![
        row("build", None, &[]),
        row("checkout", Some("build"), &[(0, Some(MIN), "success")]),
        row("test", Some("build"), &[(MIN, None, "running")]),
        row("deploy", None, &[(0, Some(MIN), "queued")]),
        row("x", Some("y"), &[]),
        row("y", Some("x"), &[]),
    ]);
    let labels = |timeline: &Timeline, query: &str| -> Vec<String> {
        timeline.shown(query).iter().map(|at| timeline.rows[*at].id.clone()).collect()
    };
    assert_eq!(labels(&shown, ""), ["build", "checkout", "test", "deploy", "x", "y"], "a cycle cut at x");
    assert_eq!(labels(&shown, "TEST"), ["build", "test"], "found with the rows above it");
    let span = (0, MIN);
    // On a leaf, o folds its parent and the cursor goes to it.
    let rows = shown.shown("");
    shown.take(Asked::By(2), &rows, span);
    assert_eq!(shown.current(&rows), Some("test"));
    shown.take(Asked::Fold, &rows, span);
    let rows = shown.shown("");
    assert_eq!(labels(&shown, ""), ["build", "deploy", "x", "y"]);
    assert_eq!(shown.current(&rows), Some("build"));
    let outline = shown.outline(&rows, "");
    assert_eq!(outline[0].fold, Fold::Folded(2));
    assert_eq!(labels(&shown, "check"), ["build", "checkout"], "a search opens what is folded");
    shown.take(Asked::Fold, &rows, span);
    assert_eq!(labels(&shown, "").len(), 6, "opened again");
    // O folds every row with rows under it, then opens them all.
    let rows = shown.shown("");
    shown.take(Asked::Last, &rows, span);
    shown.take(Asked::FoldAll, &rows, span);
    assert_eq!(labels(&shown, ""), ["build", "deploy", "x"]);
    assert_eq!(shown.current(&shown.shown("")), Some("x"), "the cursor at the top of its tree");
    let rows = shown.shown("");
    shown.take(Asked::FoldAll, &rows, span);
    assert_eq!(labels(&shown, "").len(), 6);
}

#[test]
fn the_cursor_of_time_shows_at_the_newest_moment_and_moves_by_steps_within_the_axis() {
    let mut shown = timeline(vec![row("a", None, &[(0, Some(60 * MIN), "up")])]);
    let rows = shown.shown("");
    let span = (0, 60 * MIN);
    assert_eq!(asked_of(&key('l'), None), Some(Asked::Time(1)));
    assert_eq!(asked_of(&key('H'), None), Some(Asked::Time(-10)));
    let escape = Key { name: "escape".into(), typed: None, ctrl: false, shift: false };
    assert_eq!(asked_of(&escape, None), None, "no cursor of time: Esc is UnifyTerm's");
    assert_eq!(asked_of(&escape, Some(0)), Some(Asked::TimeOff));
    shown.take(Asked::Time(-1), &rows, span);
    assert_eq!(shown.time, Some(60 * MIN), "shown first at the newest moment, not moved");
    shown.take(Asked::Time(-1), &rows, span);
    assert_eq!(shown.time, Some(59 * MIN), "a step is a sixtieth of the axis");
    shown.take(Asked::Time(-100), &rows, span);
    assert_eq!(shown.time, Some(0), "kept within the axis");
    shown.take(Asked::TimeOff, &rows, span);
    assert_eq!(shown.time, None);
}

#[test]
fn what_comes_is_kept_within_the_most_and_in_order() {
    let many: Vec<(i64, Option<i64>, &str)> = (0..600).map(|at| (600 - at, Some(601 - at), "up")).collect();
    let mut rows: Vec<SpanRow> = (0..2100).map(|at| row(&at.to_string(), None, &[])).collect();
    rows[0] = row("busy", None, &many);
    rows[1] = row("odd", None, &[(5 * MIN, Some(MIN), "up")]);
    let shown = timeline(rows);
    assert_eq!(shown.rows.len(), SPAN_ROWS_MOST);
    assert_eq!(shown.rows[0].segments.len(), SEGMENTS_MOST);
    assert!(shown.rows[0].segments.windows(2).all(|pair| pair[0].start <= pair[1].start), "in the order of start");
    assert_eq!(shown.rows[1].segments[0].end, Some(5 * MIN), "an end before its start: where it starts");
    assert_eq!(took(0, 48_000), "48s");
    assert_eq!(took(0, 188_000), "3m 08s");
    assert_eq!(took(0, 7_500_000), "2h 05m");
    assert_eq!(took(10, 0), "0s");
}

/// The parent's states found the slow way: at each cut, every segment looked at.
fn summed_slowly(under: &[&Drawn], states: &Rule, now: i64) -> Vec<Drawn> {
    let end_of = |segment: &Drawn| segment.end_at(now);
    let mut cuts: Vec<i64> = under.iter().flat_map(|segment| [segment.start, end_of(segment)]).collect();
    cuts.sort_unstable();
    cuts.dedup();
    let mut out: Vec<Drawn> = Vec::new();
    for pair in cuts.windows(2) {
        let there =
            under.iter().enumerate().filter(|(_, segment)| segment.start <= pair[0] && pair[0] < end_of(segment));
        // The most pressing; of those as pressing, the first.
        let Some((_, chosen)) = there.min_by_key(|(at, segment)| (Reverse(states.weight(&segment.state)), *at)) else {
            continue;
        };
        match out.last_mut() {
            Some(last) if last.state == chosen.state && last.end == Some(pair[0]) => last.end = Some(pair[1]),
            _ => out.push(Drawn { start: pair[0], end: Some(pair[1]), state: chosen.state.clone() }),
        }
    }
    let going_on = under.iter().filter(|segment| segment.end.is_none()).map(|segment| end_of(segment)).max();
    if let Some(last) = out.last_mut().filter(|last| going_on.is_some() && last.end == going_on) {
        last.end = None;
    }
    out
}

#[test]
fn a_parent_s_states_are_those_found_the_slow_way_whatever_the_segments() {
    let words = ["queued", "success", "failure", "skipped"];
    let mut seed: u64 = 0x2026_1204;
    let mut next = |most: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        i64::try_from((seed >> 33) % most).expect("small")
    };
    let now = 400;
    for _ in 0..300 {
        let count = next(12);
        let under: Vec<Drawn> = (0..count)
            .map(|_| {
                let start = next(300);
                let end = match next(5) {
                    0 => None,
                    1 => Some(start),
                    _ => Some(start + next(120)),
                };
                drawn(start, end, words[usize::try_from(next(4)).expect("small")])
            })
            .collect();
        let refs: Vec<&Drawn> = under.iter().collect();
        assert_eq!(summed(&refs, Some(&ci()), now), summed_slowly(&refs, &ci(), now), "{under:?}");
    }
}

#[test]
fn a_step_that_took_no_time_is_in_its_parent_at_its_moment() {
    let now = 10 * MIN;
    let shown = timeline(vec![
        row("job", None, &[]),
        row("build", Some("job"), &[(0, Some(MIN), "success")]),
        row("test", Some("job"), &[(MIN, Some(MIN), "failure")]),
    ]);
    let rows = shown.drawn(Some(&ci()), now);
    assert_eq!(rows[0], [drawn(0, Some(MIN), "success"), drawn(MIN, Some(MIN + 1), "failure")]);
    assert_eq!(state_at(&rows[0], MIN, now), state_at(&rows[2], MIN, now), "the parent says what the step says");
    // Started this very millisecond and going on: the parent's goes on too.
    let started = timeline(vec![row("job", None, &[]), row("deploy", Some("job"), &[(now, None, "running")])]);
    assert_eq!(started.drawn(Some(&ci()), now)[0], [drawn(now, None, "running")]);
}

#[test]
fn the_row_at_the_cursor_says_its_last_state_with_that_state_s_own_start_and_length() {
    let now = 90 * MIN;
    let step = [drawn(10 * MIN, Some(12 * MIN), "success")];
    let one = format!("build · success · started {} · took 2m 00s", moment(10 * MIN));
    assert_eq!(row_words("build", &step, now), one, "a step: its own times only");
    let container = [drawn(0, Some(60 * MIN), "running"), drawn(60 * MIN, None, "restarting")];
    let many = format!(
        "api · restarting · started {} · took 30m 00s (going on) · from {}, 1h 30m in all",
        moment(60 * MIN),
        moment(0)
    );
    assert_eq!(row_words("api", &container, now), many, "not the row's whole length as the state's");
    assert_eq!(row_words("empty", &[], now), "empty · nothing");
}

#[test]
fn a_segment_out_of_1970_to_9999_is_not_drawn_and_none_overflows() {
    let now = 1_800_000_000_000;
    let mut shown = timeline(vec![
        row("a", None, &[(i64::MIN, Some(i64::MAX), "up"), (-1, Some(5), "up"), (MOMENT_LAST + 1, None, "up")]),
        row("b", None, &[(now, Some(i64::MAX), "up"), (MOMENT_LAST, None, "up")]),
    ]);
    assert!(shown.rows[0].segments.is_empty(), "each starts out of them");
    let ends: Vec<Option<i64>> = shown.rows[1].segments.iter().map(|segment| segment.end).collect();
    assert_eq!(ends, [Some(MOMENT_LAST), None], "an end after the last moment: the last moment");
    let drawn = shown.drawn(None, now);
    let span = span_of(&drawn, now);
    assert_eq!(span, (now, MOMENT_LAST + 1), "the segment from the last moment takes its millisecond");
    assert!((0. ..=1.).contains(&part(now, span)));
    let rows = shown.shown("");
    shown.take(Asked::Time(-1), &rows, span);
    shown.take(Asked::Time(-10), &rows, span);
    assert!(shown.time.is_some_and(|time| (span.0..=span.1).contains(&time)));
}

#[test]
fn the_list_draws_only_the_rows_asked_for() {
    let theme = crate::theme::Theme::default();
    let rows: Vec<SpanRow> =
        (0..2000).map(|at| row(&format!("step {at}"), None, &[(0, Some(MIN), "success")])).collect();
    let timeline = timeline(rows);
    let now = 10 * MIN;
    let drawn = timeline.drawn(None, now);
    let frame = Frame {
        shown: (0..2000).collect(),
        outline: Vec::new(),
        span: span_of(&drawn, now),
        drawn,
        now,
        focused: true,
    };
    let look = frame.look(&timeline, None, ("", None), "mono");
    assert_eq!(lines(&theme, &look, 100..130).len(), 30, "thirty of 2000 asked, thirty drawn");
    // A place the rows no longer have: an empty line, not a panic.
    let gone = Frame { shown: vec![0, 5000], ..frame };
    let look = gone.look(&timeline, None, ("", None), "mono");
    assert_eq!(lines(&theme, &look, 0..2).len(), 2);
}
