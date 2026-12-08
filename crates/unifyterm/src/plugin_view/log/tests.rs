use unifyterm_plugin::types::{Level, LogLine};

use super::*;

fn line(time: i64, text: &str, level: Option<Level>) -> LogLine {
    LogLine { time, text: text.into(), level, source: None }
}

fn words(spans: &[Span]) -> Vec<(&str, Option<Ansi>, bool)> {
    spans.iter().map(|span| (span.text.as_str(), span.color, span.bold)).collect()
}

#[test]
fn ansi_colors_become_the_theme_s_and_every_other_escape_goes() {
    assert_eq!(words(&spans("plain")), [("plain", None, false)]);
    assert_eq!(
        words(&spans("\u{1b}[32mGET\u{1b}[0m /cart 200")),
        [("GET", Some(2), false), (" /cart 200", None, false)],
        "green, then reset"
    );
    assert_eq!(
        words(&spans("\u{1b}[1;91mERROR\u{1b}[22m still red\u{1b}[39m plain")),
        [("ERROR", Some(1), true), (" still red", Some(1), false), (" plain", None, false)],
        "bright red is red; bold off; color off"
    );
    assert_eq!(
        words(&spans("\u{1b}[38;5;208morange\u{1b}[38;2;1;2;3m rgb\u{1b}[m end")),
        [("orange rgb end", None, false)],
        "256 colors and true color are passed over, their numbers too: one look, one piece"
    );
    assert_eq!(
        words(&spans("\u{1b}[38;5;1;32mgreen")),
        [("green", Some(2), false)],
        "what follows a 256-color's number is read"
    );
    assert_eq!(words(&spans("a\u{1b}[2Kb\u{1b}[10;5Hc")), [("abc", None, false)], "a cursor move or an erase goes");
    assert_eq!(
        words(&spans("\u{1b}]0;title\u{7}x\u{1b}]8;;http://a\u{1b}\\y")),
        [("xy", None, false)],
        "a window title and a link go"
    );
    assert_eq!(words(&spans("tab\there\r\u{7}\u{0}")), [("tab\there", None, false)], "a tab stays; other controls go");
    assert_eq!(words(&spans("cut\u{1b}[3")), [("cut", None, false)], "a sequence cut short goes");
    assert_eq!(spans(""), []);
}

#[test]
fn the_newest_lines_are_kept_and_a_stopped_view_counts_what_came() {
    let mut log = Log { keep: 3, ..Log::default() };
    log.push((1..=2).map(|n| line(n, &format!("line {n}"), None)).collect());
    assert_eq!((log.lines.len(), log.dropped), (2, false));
    log.stop();
    log.cursor = Some(1);
    log.push((3..=5).map(|n| line(n, &format!("line {n}"), None)).collect());
    let kept: Vec<&str> = log.lines.iter().map(|line| line.plain.as_str()).collect();
    assert_eq!(kept, ["line 3", "line 4", "line 5"], "the oldest went");
    assert!(log.dropped);
    assert_eq!(log.follow, Follow::Paused { newer: 3 }, "three came while stopped");
    assert_eq!(log.cursor, None, "the line it was on went");
    assert_eq!(log.seqs(&[0, 1, 2]), [2, 3, 4], "a line keeps its number as older ones go");
    assert_eq!(log.by_seq(3).map(|line| line.plain.as_str()), Some("line 4"));
    assert_eq!(log.by_seq(1), None, "one that went is no longer there");
    assert_eq!(log.by_seq(9), None, "nor one not yet come");
    assert_eq!(log.since(), Some(5), "opened again from the newest line's time");
    log.go_on();
    assert_eq!(log.follow, Follow::On);
    let mut timeless = Log::default();
    timeless.push(vec![line(0, "no time", None)]);
    assert_eq!(timeless.since(), None, "no time given: none to go on from");
}

#[test]
fn lines_are_shown_by_least_level_and_by_the_word_when_only_those() {
    let mut log = Log::default();
    log.push(vec![
        line(1, "trace", Some(Level::Trace)),
        line(2, "debug db", Some(Level::Debug)),
        line(3, "info", Some(Level::Info)),
        line(4, "no level DB", None),
        line(5, "warn db", Some(Level::Warn)),
        line(6, "error", Some(Level::Error)),
        line(7, "later level", Some(Level::Unknown)),
    ]);
    let count = |log: &Log, query: &str| log.shown(query).len();
    assert_eq!(count(&log, ""), 7);
    log.least = Least::Info;
    assert_eq!(count(&log, ""), 5, "info, none and unknown count as info");
    log.least = Least::Warn;
    assert_eq!(count(&log, ""), 2);
    log.least = Least::Error;
    assert_eq!(count(&log, ""), 1);
    log.least = Least::All;
    assert_eq!(count(&log, "db"), 7, "a word alone filters nothing");
    log.only = Shown::Yes;
    assert_eq!(count(&log, "db"), 3, "only those with it, case aside");
    assert_eq!(count(&log, " "), 7, "only, with no word: every line");
    assert_eq!(Least::Error.next(), Least::All, "round");
}

#[test]
fn a_search_goes_from_hit_to_hit_round_and_stops_the_view() {
    let mut log = Log::default();
    log.push(vec![line(1, "a hit", None), line(2, "b", None), line(3, "c hit", None), line(4, "d", None)]);
    let shown = log.shown("");
    assert_eq!(log.hit(&shown, "HIT", 1), Some(0), "the first, case aside");
    assert!(matches!(log.follow, Follow::Paused { .. }), "the view stops on it");
    assert_eq!(log.hit(&shown, "hit", 1), Some(2));
    assert_eq!(log.hit(&shown, "hit", 1), Some(0), "round");
    assert_eq!(log.hit(&shown, "hit", -1), Some(2), "back, round");
    assert_eq!(log.hit(&shown, "none", 1), None);
    assert_eq!(log.hit(&shown, "", 1), None);
    assert_eq!(log.take(Asked::Hit(1), &shown, ""), Taken::Said("nothing searched for: / searches".into()));
    assert_eq!(log.take(Asked::Hit(1), &shown, "zz"), Taken::Said("no line has “zz”".into()));
}

#[test]
fn the_keys_pause_follow_move_copy_and_turn_what_is_shown() {
    let mut log = Log::default();
    log.push(vec![line(1, "one", None), line(2, "two", None), line(3, "three", None)]);
    let shown = log.shown("");
    assert_eq!(log.take(Asked::Pause, &shown, ""), Taken::Done);
    assert_eq!(log.follow, Follow::Paused { newer: 0 });
    assert_eq!(log.take(Asked::Pause, &shown, ""), Taken::Done);
    assert_eq!(log.follow, Follow::On, "again: follows");
    assert_eq!(log.take(Asked::Copy, &shown, ""), Taken::Copy("three".into()), "no cursor: the newest shown");
    log.take(Asked::Line(-1), &shown, "");
    assert_eq!((log.cursor, log.follow), (Some(1), Follow::Paused { newer: 0 }), "up from the newest, stopped");
    assert_eq!(log.take(Asked::Copy, &shown, ""), Taken::Copy("two".into()), "the line at the cursor");
    log.take(Asked::Line(-5), &shown, "");
    assert_eq!(log.cursor, Some(0), "not past the first");
    log.take(Asked::Top, &shown, "");
    assert_eq!(log.cursor, Some(0));
    log.take(Asked::End, &shown, "");
    assert_eq!((log.cursor, log.follow), (None, Follow::On), "the newest, following");
    for (asked, was) in [(Asked::Times, Shown::Yes), (Asked::Wrap, Shown::No), (Asked::Only, Shown::No)] {
        log.take(asked, &shown, "");
        let now = match asked {
            Asked::Times => log.times,
            Asked::Wrap => log.wrap,
            _ => log.only,
        };
        assert_ne!(now, was, "{asked:?} turned");
    }
    log.take(Asked::Level, &shown, "");
    assert_eq!(log.least, Least::Info);
    assert_eq!(log.take(Asked::Reopen, &shown, ""), Taken::Reopen);
    let empty = Log::default();
    assert_eq!(empty.copied(&[]), None);
    let mut none = Log::default();
    none.line(&[], 1);
    assert_eq!(none.cursor, None, "no lines: nothing to move to");
}

#[test]
fn a_stream_begun_for_another_item_starts_empty_and_only_the_open_stream_s_lines_count() {
    let mut log = Log::default();
    log.begin(Some("api".into()));
    log.push(vec![line(1, "api line", None)]);
    log.stop();
    log.begin(Some("api".into()));
    assert_eq!((log.lines.len(), log.follow), (1, Follow::On), "the same item again: its lines stay");
    log.begin(Some("worker".into()));
    assert!(log.lines.is_empty(), "another item: none of the first's");
    log.stream = Stream::Open { id: "s2".into() };
    assert!(log.is_open("s2") && !log.is_open("s1"));
    log.stream = Stream::Ended("exit 137".into());
    assert!(!log.is_open("s2"));
}

#[test]
fn the_keys_ask_for_what_the_log_does_and_leave_the_rest() {
    let key = |name: &str, typed: Option<char>| Key { name: name.into(), typed, ctrl: false, shift: false };
    assert_eq!(asked_of(&key("space", Some(' '))), Some(Asked::Pause));
    assert_eq!(asked_of(&key("g", Some('G'))), Some(Asked::End));
    assert_eq!(asked_of(&key("n", Some('N'))), Some(Asked::Hit(-1)));
    assert_eq!(asked_of(&key("v", Some('v'))), Some(Asked::Level));
    assert_eq!(asked_of(&key("7", Some('&'))), Some(Asked::Only), "& as in less (0.37)");
    // f is the next filter, as in every part (0.37).
    for (name, typed) in [
        ("slash", Some('/')),
        ("q", Some('q')),
        ("escape", None),
        ("tab", None),
        ("question", Some('?')),
        ("f", Some('f')),
    ] {
        assert_eq!(asked_of(&key(name, typed)), None, "{name}: another's");
    }
}

#[test]
fn a_log_for_another_view_or_filter_has_no_lines_and_keeps_how_it_shows_them_and_the_counts() {
    let mut log = Log { keep: 300, least: Least::Warn, wrap: Shown::Yes, asked: 4, ..Log::default() };
    log.push(vec![line(1, "a", None)]);
    log.item = Some("api".into());
    log.stop();
    let fresh = log.fresh();
    assert!(fresh.lines.is_empty() && fresh.item.is_none() && fresh.follow == Follow::On && !fresh.dropped);
    assert_eq!((fresh.keep, fresh.least, fresh.wrap, fresh.asked), (300, Least::Warn, Shown::Yes, 4));
    assert_eq!(fresh.since(), None, "no line of the log before to go on from");
    let mut next = fresh;
    next.push(vec![line(2, "b", None)]);
    assert!(next.lines[0].seq > log.lines[0].seq, "numbers are not given twice");
}

#[test]
fn fewer_lines_kept_takes_the_oldest_away_at_once_with_no_line_coming() {
    let mut log = Log { keep: 10, ..Log::default() };
    log.push((0..8).map(|n| line(n, &format!("l{n}"), None)).collect());
    log.keep = 3;
    log.push(Vec::new());
    let kept: Vec<&str> = log.lines.iter().map(|line| line.plain.as_str()).collect();
    assert_eq!((kept, log.dropped), (vec!["l5", "l6", "l7"], true));
    assert_eq!(log.follow, Follow::On, "nothing came: nothing counted");
}

#[test]
fn the_volume_counts_every_line_in_the_shortest_bars_that_fit_their_span_in_sixty() {
    const T: i64 = 1_800_000_000_000;
    let mut log = Log::default();
    log.push(vec![
        line(T, "a", Some(Level::Error)),
        line(T + 500, "b", Some(Level::Warn)),
        line(T + 1500, "c", None),
        line(0, "no time", None),
        line(T + 59_000, "d", Some(Level::Debug)),
    ]);
    let volume = volume_of(&log);
    assert_eq!(volume.length, 1000, "59 seconds fit in 60 bars of a second");
    // Errors only shown: the bars are as they were.
    log.least = Least::Error;
    assert!(log.shown("").len() < 4, "fewer lines shown");
    assert_eq!(volume_of(&log), volume, "every line counted, whatever is shown");
    assert_eq!(volume.bars.len(), 60, "every bar from the oldest's to the newest's, empty ones too");
    assert_eq!((volume.bars[0].errors, volume.bars[0].warnings, volume.bars[0].rest), (1, 1, 0));
    assert_eq!(volume.bars[1].total(), 1);
    assert_eq!(volume.bars.iter().map(Bar::total).sum::<usize>(), 4, "the line with no time is not counted");
    // A minute's span no longer fits in 60 one-second bars: five seconds each.
    log.push(vec![line(T + 60_000, "e", None)]);
    let wider = volume_of(&log);
    assert_eq!((wider.length, wider.bars.len()), (5000, 13));
    assert_eq!(wider.place_of(T + 60_000), Some(12));
    assert_eq!(wider.place_of(T - 1), None);
    assert_eq!(volume_of(&Log::default()), Volume::default());
    // A day and more: bars of a day, the longest.
    let mut years = Log::default();
    years.push(vec![line(T, "a", None), line(T + 400 * 86_400_000, "b", None)]);
    let years_volume = volume_of(&years);
    assert_eq!((years_volume.length, years_volume.bars.len()), (86_400_000, BARS_MOST), "the newest 60 days only");
    assert_eq!(years_volume.bars.iter().map(Bar::total).sum::<usize>(), 1, "the line before them is in none");
    // Never more than 60 bars, wherever the lines fall: 59.5 seconds that would take 61 bars of a
    // second once the first starts at a whole second take bars of five.
    let mut edge = Log::default();
    edge.push(vec![line(T + 999, "a", None), line(T + 60_000, "b", None)]);
    let edged = volume_of(&edge);
    assert_eq!((edged.length, edged.bars.len()), (5000, 13));
    for span in [1000, 59_999, 60_000, 299_999, 3_600_000, 86_400_000 * 59] {
        let mut any = Log::default();
        any.push(vec![line(T + 777, "a", None), line(T + 777 + span, "b", None)]);
        let drawn = volume_of(&any);
        assert!(drawn.bars.len() <= BARS_MOST, "{span}: {}", drawn.bars.len());
        assert_eq!(drawn.bars.iter().map(Bar::total).sum::<usize>(), 2, "{span}: both counted");
    }
    assert_eq!([1000, 30_000, 300_000, 3_600_000, 86_400_000].map(length_words), ["1s", "30s", "5m", "1h", "1d"]);
}

#[test]
fn h_and_l_choose_a_bar_and_go_to_its_first_line_stopping_and_g_lets_it_go() {
    const T: i64 = 1_800_000_000_000;
    let mut log = Log::default();
    log.push(vec![line(T, "a", None), line(T + 2000, "b", None), line(T + 2100, "c", None), line(T + 5000, "d", None)]);
    let shown = log.shown("");
    log.choose_bar(&shown, -1);
    assert_eq!((log.bar, log.cursor), (Some(T + 5000), Some(3)), "none chosen: the newest");
    assert!(matches!(log.follow, Follow::Paused { .. }));
    log.choose_bar(&shown, -1);
    assert_eq!((log.bar, log.cursor), (Some(T + 4000), Some(3)), "an empty bar: the next line after it");
    log.choose_bar(&shown, -2);
    assert_eq!((log.bar, log.cursor), (Some(T + 2000), Some(1)));
    log.choose_bar(&shown, -10);
    assert_eq!(log.bar, Some(T), "kept within the bars");
    log.choose_bar(&shown, 100);
    assert_eq!(log.bar, Some(T + 5000));
    log.take(Asked::End, &shown, "");
    assert_eq!((log.bar, log.cursor, log.follow), (None, None, Follow::On));
    // The stream begun again (the view shown again): following, so no bar chosen either.
    log.choose_bar(&shown, -1);
    log.begin(log.item.clone());
    assert_eq!((log.bar, log.cursor, log.follow, log.lines.len()), (None, None, Follow::On, 4), "the lines stay");
    let h = Key { name: "H".into(), typed: Some('H'), ctrl: false, shift: true };
    assert_eq!(bar_of(&h), Some(-1));
    assert_eq!(bar_of(&Key { ctrl: true, ..h.clone() }), None);
    assert_eq!(bar_of(&Key { typed: Some('h'), ..h }), None);
    let mut empty = Log::default();
    empty.choose_bar(&[], 1);
    assert_eq!(empty.bar, None, "no lines: nothing chosen");
}
