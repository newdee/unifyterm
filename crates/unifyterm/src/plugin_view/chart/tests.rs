use unifyterm_plugin::manifest::{XKind, YAxis, YKind};
use unifyterm_plugin::types::{ChartMark, Series, SeriesList, SeriesPoints};

use super::*;

fn series(id: &str, points: &[[f64; 2]]) -> Series {
    Series { id: id.into(), title: format!("{id}-title"), color: None, points: points.to_vec() }
}

fn chart_of(all: Vec<Series>) -> Chart {
    let mut chart = Chart::default();
    chart.read(SeriesList { series: all, categories: Vec::new(), marks: Vec::new() });
    chart
}

#[test]
fn series_are_read_in_the_order_of_x_and_a_hidden_one_stays_hidden_while_it_is_there() {
    let mut chart = chart_of(vec![series("a", &[[3., 1.], [1., 2.], [2., 3.]]), series("b", &[[1., 0.]])]);
    assert_eq!(chart.series[0].points, [[1., 2.], [2., 3.], [3., 1.]], "sorted by x");
    chart.hidden.insert("b".into());
    chart.read(SeriesList { series: vec![series("a", &[]), series("b", &[])], ..SeriesList::default() });
    assert!(chart.hidden.contains("b"), "read again: still hidden");
    chart.read(SeriesList { series: vec![series("a", &[])], ..SeriesList::default() });
    assert!(chart.hidden.is_empty(), "gone: its hiding goes with it");
}

#[test]
fn new_points_go_after_their_series_and_those_before_the_range_go() {
    let mut chart = chart_of(vec![series("a", &[[1., 1.], [2., 2.]]), series("b", &[[1., 5.]])]);
    chart.push(
        &[
            SeriesPoints { id: "a".into(), points: vec![[3., 3.], [4., 4.]] },
            SeriesPoints { id: "x".into(), points: vec![[9., 9.]] },
        ],
        Some(2.),
    );
    assert_eq!(chart.series[0].points, [[2., 2.], [3., 3.], [4., 4.]], "added; before 2 gone");
    assert!(chart.series[1].points.is_empty(), "b's only point was before the range");
    assert_eq!(chart.series.len(), 2, "a series not known is let go");
    chart.push(&[SeriesPoints { id: "a".into(), points: vec![[0.5, 7.]] }], None);
    assert_eq!(chart.series[0].points[0], [0.5, 7.], "out of order: put in its place");
}

#[test]
fn the_places_are_every_x_of_the_series_shown_once_and_a_category_s_are_its_names() {
    let mut chart = chart_of(vec![series("a", &[[1., 0.], [3., 0.]]), series("b", &[[2., 0.], [3., 0.]])]);
    let shown = chart.shown("");
    assert_eq!(chart.places(XKind::Time, &shown), [1., 2., 3.]);
    chart.hidden.insert("b".into());
    assert_eq!(chart.places(XKind::Time, &chart.shown("")), [1., 3.], "a hidden series' places are not gone through");
    assert_eq!(chart.shown("A-TI"), [0], "found by title, case aside");
    chart.categories = vec!["GET /cart".into(), "GET /items".into()];
    assert_eq!(chart.places(XKind::Category, &[]), [0., 1.]);
    assert_eq!(Chart::default().places(XKind::Time, &[]), Vec::<f64>::new());
}

#[test]
fn the_cursor_moves_within_the_places_and_follows_the_newest_at_the_last() {
    let mut chart = chart_of(vec![series("a", &[[1., 0.], [2., 0.], [3., 0.], [4., 0.]])]);
    let places = chart.places(XKind::Time, &chart.shown(""));
    assert_eq!(chart.at(&places), Some(3), "the newest at first");
    chart.take(Asked::By(-1), &places, &[0], 0);
    assert_eq!((chart.cursor, chart.at(&places)), (Some(3.), Some(2)), "on the x of the third place");
    chart.take(Asked::By(-10), &places, &[0], 0);
    assert_eq!(chart.cursor, Some(1.), "not before the first");
    chart.take(Asked::By(10), &places, &[0], 0);
    assert_eq!(chart.cursor, None, "at the last: it follows");
    chart.take(Asked::First, &places, &[0], 0);
    chart.take(Asked::Last, &places, &[0], 0);
    assert_eq!(chart.cursor, None);
    assert_eq!(Chart::default().at(&[]), None, "no places: no cursor");
    let mut one = chart_of(vec![series("a", &[[1., 0.]])]);
    one.take(Asked::First, &[1.], &[0], 0);
    assert_eq!(one.at(&[1.]), Some(0), "one place: it is the first and the last");
}

#[test]
fn the_cursor_stays_on_its_x_as_points_come_and_go_and_series_are_hidden() {
    let mut chart = chart_of(vec![
        series("a", &[[10., 0.], [20., 0.], [30., 0.], [40., 0.]]),
        series("b", &[[15., 0.], [25., 0.]]),
    ]);
    let places = chart.places(XKind::Time, &chart.shown(""));
    chart.take(Asked::By(-2), &places, &[0, 1], 0);
    assert_eq!(chart.cursor, Some(25.), "looking back, on 25");
    // A new point comes and those before 18 go: the places shift, the cursor does not.
    chart.push(&[SeriesPoints { id: "a".into(), points: vec![[50., 0.]] }], Some(18.));
    let places = chart.places(XKind::Time, &chart.shown(""));
    assert_eq!(places.get(chart.at(&places).expect("a place")), Some(&25.), "still on 25");
    // The series that has 25 hidden: the nearest place of those left.
    chart.hidden.insert("b".into());
    let places = chart.places(XKind::Time, &chart.shown(""));
    assert_eq!(places, [20., 30., 40., 50.]);
    assert_eq!(places.get(chart.at(&places).expect("a place")), Some(&20.), "25 is as near 20 as 30: the earlier");
    // Everything it was near gone: the oldest left.
    chart.push(&[], Some(45.));
    let places = chart.places(XKind::Time, &chart.shown(""));
    assert_eq!(chart.at(&places), Some(0));
}

#[test]
fn a_key_shows_or_hides_a_series_turns_the_range_within_bounds_and_the_table() {
    let mut chart = chart_of(vec![series("a", &[]), series("b", &[])]);
    let listed = [0, 1];
    chart.take(Asked::Toggle(1), &[], &listed, 0);
    assert!(chart.hidden.contains("b"));
    chart.take(Asked::Toggle(1), &[], &listed, 0);
    assert!(chart.hidden.is_empty(), "again: shown");
    chart.take(Asked::Toggle(7), &[], &listed, 0);
    assert!(chart.hidden.is_empty(), "no eighth series: nothing");
    assert_eq!(chart.chosen.as_deref(), Some("b"), "a click chooses the series too");
    chart.take(Asked::Range(1), &[], &listed, 3);
    chart.take(Asked::Range(5), &[], &listed, 3);
    assert_eq!(chart.range, 2, "not past the last range");
    chart.take(Asked::Range(-9), &[], &listed, 3);
    assert_eq!(chart.range, 0);
    chart.take(Asked::Range(1), &[], &listed, 0);
    assert_eq!(chart.range, 0, "no ranges: nothing to turn");
    chart.take(Asked::Table, &[], &listed, 0);
    assert_eq!(chart.look, Look::Table);
}

#[test]
fn a_value_is_the_nearest_point_s() {
    let a = series("a", &[[10., 1.], [20., 2.], [30., 3.]]);
    assert_eq!(value_at(&a, 20.), Some(2.));
    assert_eq!(value_at(&a, 24.), Some(2.), "nearer 20");
    assert_eq!(value_at(&a, 26.), Some(3.), "nearer 30");
    assert_eq!(value_at(&a, -5.), Some(1.), "before all: the first");
    assert_eq!(value_at(&a, 99.), Some(3.), "after all: the last");
    assert_eq!(value_at(&series("e", &[]), 1.), None);
}

#[test]
fn y_runs_from_nought_or_the_axis_own_bounds_and_stacked_to_the_most_of_the_sums() {
    let chart = chart_of(vec![series("a", &[[1., 2.], [2., 4.]]), series("b", &[[1., 3.], [2., 1.]])]);
    let shown = chart.shown("");
    let places = chart.places(XKind::Time, &shown);
    let plain = YAxis::default();
    let flat_spec = |y: YAxis, stacked: bool| unifyterm_plugin::manifest::Chart {
        kind: unifyterm_plugin::manifest::ChartKind::Line,
        x: unifyterm_plugin::manifest::XAxis::default(),
        y,
        stacked,
        ranges: Vec::new(),
    };
    let (low, high) = y_bounds(&chart, &shown, &places, &flat_spec(plain.clone(), false));
    assert!(low == 0. && (high - 4.2).abs() < 1e-9, "{low} {high}");
    let (_, high) = y_bounds(&chart, &shown, &places, &flat_spec(plain.clone(), true));
    assert!((high - 5.25).abs() < 1e-9, "the most sum is 5 (2+3, 4+1): {high}");
    let fixed = YAxis { min: Some(0.), max: Some(1.), ..YAxis::default() };
    assert_eq!(y_bounds(&chart, &shown, &places, &flat_spec(fixed, false)), (0., 1.));
    let below = chart_of(vec![series("n", &[[1., -3.], [2., 2.]])]);
    let (low, _) = y_bounds(&below, &[0], &[1., 2.], &flat_spec(plain.clone(), false));
    assert_eq!(low, -3., "a value under nought: from it");
    let flat = chart_of(vec![series("z", &[[1., 0.]])]);
    assert_eq!(
        y_bounds(&flat, &[0], &[1.], &flat_spec(plain.clone(), false)),
        (0., 1.),
        "all nought: a bound above all the same"
    );
    let far = chart_of(vec![series("far", &[[1., -1e300]])]);
    let (low, high) = y_bounds(&far, &[0], &[1.], &flat_spec(plain.clone(), false));
    assert!(high > low && (high - low).is_finite(), "so far from nought that one is lost: {low} {high}");
    assert_eq!(y_bounds(&Chart::default(), &[], &[], &flat_spec(plain, false)), (0., 1.), "nothing: nought to one");
}

#[test]
fn a_place_between_numbers_far_apart_is_a_number_and_the_drawing_of_them_too() {
    assert_eq!(place_in(5., (0., 10.)), 0.5);
    assert_eq!(place_in(-3., (-3., 1.)), 0.);
    assert_eq!(place_in(1e308, (-1e308, 1e308)), 1., "the length between them is past f64");
    assert_eq!(place_in(0., (-1e308, 1e308)), 0.5);
    assert_eq!(place_in(7., (7., 7.)), 0., "no length: at the start");
    let theme = Theme::default();
    let spec: unifyterm_plugin::manifest::Chart = serde_json::from_value(serde_json::json!({
        "type": "line", "x": {"kind": "number"}, "y": {"kind": "number"}
    }))
    .expect("a chart");
    let chart = chart_of(vec![series("far", &[[-1e308, -1e308], [1e308, 1e308]])]);
    let places = vec![-1e308, 1e308];
    let bounds = y_bounds(&chart, &[0], &places, &spec);
    let drawing =
        Drawing { spec: &spec, chart: &chart, shown: &[0], places: &places, span: (-1e308, 1e308), bounds, rule: None };
    let scene = scene_of(&theme, &drawing);
    let points: Vec<(f32, f32)> = scene.lines.iter().flat_map(|(line, _)| line.iter().copied()).collect();
    assert_eq!(points.len(), 2);
    assert!(points.iter().all(|(x, y)| x.is_finite() && y.is_finite()), "{points:?}");
}

#[test]
fn ticks_fall_on_round_steps_and_a_time_axis_on_round_times() {
    let fifths = ticks(0., 1., 5);
    assert_eq!(fifths.len(), 6);
    assert!(fifths.iter().zip([0., 0.2, 0.4, 0.6, 0.8, 1.]).all(|(got, want)| (got - want).abs() < 1e-9), "{fifths:?}");
    assert_eq!(ticks(0., 4200., 5), [0., 1000., 2000., 3000., 4000.]);
    assert_eq!(ticks(-3., 2., 5), [-3., -2., -1., 0., 1., 2.]);
    assert_eq!(ticks(5., 5., 5), [5.], "no span: the one value");
    let hour = 3_600_000;
    let from = 1_800_000_000_000_i64;
    let all = time_ticks(from, from + hour, 6);
    assert!(!all.is_empty() && all.len() <= 6, "{all:?}");
    let steps: Vec<i64> = all.windows(2).map(|pair| pair[1].0 - pair[0].0).collect();
    assert!(steps.iter().all(|step| *step == steps[0]), "an even step: {steps:?}");
    assert!(all.iter().all(|(tick, words)| *tick >= from && *tick <= from + hour && words.contains(':')));
    assert!(time_ticks(from, from, 6).is_empty() && time_ticks(from, from + hour, 0).is_empty());
    let week = time_ticks(from, from + 7 * 24 * hour, 6);
    assert!(week.iter().all(|(_, words)| words.contains('-')), "days, as dates: {week:?}");
}

#[test]
fn a_value_is_written_as_its_kind_says() {
    assert_eq!(value_text(YKind::Share, 0.183), "18%");
    assert_eq!(value_text(YKind::Bytes, 214. * 1024. * 1024.), "214 MiB");
    assert_eq!(value_text(YKind::Duration, 12.4), "12 ms");
    assert_eq!(value_text(YKind::Duration, 1500.), "1.5 s");
    assert_eq!(value_text(YKind::Duration, 150_000.), "2.5 m");
    assert_eq!(value_text(YKind::Number, 4210.), "4210");
    assert_eq!(value_text(YKind::Number, 42_100.), "42.1k");
    assert_eq!(value_text(YKind::Number, 3_400_000.), "3.4M");
    assert_eq!(value_text(YKind::Number, 0.126), "0.13");
    assert_eq!(value_text(YKind::Number, -12.5), "-12.5");
    assert_eq!(x_text(XKind::Category, 1., &["a".into(), "b".into()], 1.), "b");
    assert_eq!(x_text(XKind::Category, 7., &["a".into()], 1.), "", "no such category: nothing");
}

#[test]
fn many_points_are_sampled_keeping_the_first_the_last_and_the_peaks() {
    let few: Vec<[f64; 2]> = (0..10).map(|i| [f64::from(i), 0.]).collect();
    assert_eq!(sample(&few, DRAWN_MOST), few, "fewer than the most: all");
    let mut many: Vec<[f64; 2]> = (0..10_000).map(|i| [f64::from(i), (f64::from(i) / 50.).sin()]).collect();
    many[5_000][1] = 40.;
    let kept = sample(&many, DRAWN_MOST);
    assert_eq!(kept.len(), DRAWN_MOST);
    assert_eq!((kept[0], kept[kept.len() - 1]), (many[0], many[many.len() - 1]), "the first and the last");
    assert!(kept.contains(&[5000., 40.]), "the peak is kept");
    assert!(kept.windows(2).all(|pair| pair[0][0] < pair[1][0]), "in order of x");
    let exactly: Vec<[f64; 2]> = (0..DRAWN_MOST).map(|i| [f64::from(u32::try_from(i).expect("small")), 1.]).collect();
    assert_eq!(sample(&exactly, DRAWN_MOST).len(), DRAWN_MOST, "as many as the most: all");
    let one_more: Vec<[f64; 2]> = (0..=DRAWN_MOST).map(|i| [f64::from(u32::try_from(i).expect("small")), 1.]).collect();
    assert_eq!(sample(&one_more, DRAWN_MOST).len(), DRAWN_MOST, "one more: sampled to the most");
}

#[test]
fn the_table_the_copy_the_mark_near_and_the_side_s_line() {
    let mut chart = chart_of(vec![series("a", &[[1., 0.2], [2., 0.4]]), series("b", &[[2., 0.9]])]);
    chart.marks = vec![ChartMark { x: 2., text: "deploy".into(), color: None }];
    let shown = chart.shown("");
    let places = chart.places(XKind::Number, &shown);
    let rows = table_rows(&chart, &shown, &places);
    assert_eq!(rows[0], (2., vec![Some(0.4), Some(0.9)]), "the newest first");
    assert_eq!(rows[1], (1., vec![Some(0.2), Some(0.9)]), "b's nearest point");
    assert_eq!(copied(&chart, &shown, 2., (XKind::Number, YKind::Share), 1.), "2\ta-title=40%\tb-title=90%");
    assert_eq!(chart.mark_near(2.4, 1.).map(|mark| mark.text.as_str()), Some("deploy"));
    assert!(chart.mark_near(2.6, 1.).is_none(), "more than half a step away");
    assert_eq!(spark(&chart.series[0], 1), [0.4], "the newest");
    assert_eq!(spark(&chart.series[0], SPARK_POINTS), [0.2, 0.4], "fewer than asked: all");
}

#[test]
fn n_and_n_choose_a_series_within_those_listed_and_space_shows_or_hides_it() {
    let mut chart = chart_of(vec![series("a", &[]), series("b", &[]), series("c", &[])]);
    let listed = [0, 1, 2];
    chart.take(Asked::ToggleChosen, &[], &listed, 0);
    assert_eq!((chart.chosen.as_deref(), chart.hidden.contains("a")), (Some("a"), true), "none chosen: the first");
    chart.take(Asked::ToggleChosen, &[], &listed, 0);
    assert!(chart.hidden.is_empty(), "again: shown");
    chart.take(Asked::Choose(1), &[], &listed, 0);
    chart.take(Asked::Choose(1), &[], &listed, 0);
    chart.take(Asked::Choose(1), &[], &listed, 0);
    assert_eq!(chart.chosen.as_deref(), Some("c"), "the last stays the last");
    chart.take(Asked::ToggleChosen, &[], &listed, 0);
    assert!(chart.hidden.contains("c"));
    chart.take(Asked::Choose(-1), &[], &listed, 0);
    assert_eq!(chart.chosen.as_deref(), Some("b"));
    let mut none = chart_of(vec![series("a", &[]), series("b", &[])]);
    none.take(Asked::Choose(-1), &[], &[0, 1], 0);
    assert_eq!(none.chosen.as_deref(), Some("b"), "none chosen: N begins at the last");
    let mut empty = chart_of(vec![]);
    empty.take(Asked::Choose(1), &[], &[], 0);
    empty.take(Asked::ToggleChosen, &[], &[], 0);
    assert_eq!((empty.chosen, empty.hidden.len()), (None, 0), "no series: nothing");
    // Read again: the one chosen stays chosen while it is there, by its id.
    chart.read(SeriesList { series: vec![series("c", &[]), series("b", &[])], ..SeriesList::default() });
    assert_eq!(chart.chosen.as_deref(), Some("b"), "kept by its id, in another place");
    chart.read(SeriesList { series: vec![series("c", &[])], ..SeriesList::default() });
    assert_eq!(chart.chosen, None, "gone: none chosen");
}

#[test]
fn the_keys_ask_for_what_the_chart_does_and_leave_the_rest() {
    let key = |name: &str, typed: Option<char>| Key { name: name.into(), typed, ctrl: false, shift: false };
    assert_eq!(asked_of(&key("h", Some('h'))), Some(Asked::By(-1)));
    assert_eq!(asked_of(&key("l", Some('L'))), Some(Asked::By(10)));
    assert_eq!(asked_of(&key("g", Some('G'))), Some(Asked::Last));
    assert_eq!(asked_of(&key("n", Some('n'))), Some(Asked::Choose(1)));
    assert_eq!(asked_of(&key("n", Some('N'))), Some(Asked::Choose(-1)));
    assert_eq!(asked_of(&key("space", Some(' '))), Some(Asked::ToggleChosen));
    assert_eq!(asked_of(&key("equal", Some('='))), Some(Asked::Range(1)));
    assert_eq!(asked_of(&key("minus", Some('-'))), Some(Asked::Range(-1)));
    // The digits are the parts' (1 the views, 2 the chart), as in every part (0.37).
    for (name, typed) in [
        ("slash", Some('/')),
        ("q", Some('q')),
        ("escape", None),
        ("tab", None),
        ("0", Some('0')),
        ("1", Some('1')),
        ("3", Some('3')),
    ] {
        assert_eq!(asked_of(&key(name, typed)), None, "{name}: another's");
    }
    let fresh = Chart { asked: 5, range: 2, ..Chart::default() }.fresh();
    assert_eq!((fresh.asked, fresh.range), (5, 0), "another view: the count goes on, nothing else");
}

#[test]
fn bytes_tick_at_a_round_step_of_one_unit_and_are_written_in_it() {
    const MIB: f64 = 1_048_576.;
    let words: Vec<String> =
        value_ticks(YKind::Bytes, 0., 1050. * MIB, 5).into_iter().map(|(_, words)| words).collect();
    assert_eq!(words, ["0 MiB", "200 MiB", "400 MiB", "600 MiB", "800 MiB", "1000 MiB"]);
    let places: Vec<f64> = value_ticks(YKind::Bytes, 0., 1050. * MIB, 5).into_iter().map(|(at, _)| at).collect();
    assert_eq!(places[1], 200. * MIB, "where it is drawn is what it says");
    let small: Vec<String> = value_ticks(YKind::Bytes, 0., 900., 3).into_iter().map(|(_, words)| words).collect();
    assert_eq!(small, ["0 B", "200 B", "400 B", "600 B", "800 B"], "under a KiB: bytes");
    let half: Vec<String> = value_ticks(YKind::Bytes, 0., 3. * MIB, 6).into_iter().map(|(_, words)| words).collect();
    assert_eq!(half, ["0 KiB", "500 KiB", "1000 KiB", "1500 KiB", "2000 KiB", "2500 KiB", "3000 KiB"]);
    let shares: Vec<String> = value_ticks(YKind::Share, 0., 1., 5).into_iter().map(|(_, words)| words).collect();
    assert_eq!(shares, ["0%", "20%", "40%", "60%", "80%", "100%"]);
}

#[test]
fn no_two_ticks_read_the_same_whatever_the_kind_and_the_span() {
    let words = |kind: YKind, high: f64| -> Vec<String> {
        value_ticks(kind, 0., high, 5).into_iter().map(|(_, words)| words).collect()
    };
    assert_eq!(words(YKind::Duration, 1.), ["0.0 ms", "0.2 ms", "0.4 ms", "0.6 ms", "0.8 ms", "1.0 ms"]);
    assert_eq!(words(YKind::Duration, 210.), ["0 ms", "50 ms", "100 ms", "150 ms", "200 ms"]);
    assert_eq!(words(YKind::Duration, 5000.), ["0 s", "1 s", "2 s", "3 s", "4 s", "5 s"]);
    assert_eq!(
        words(YKind::Duration, 2600.),
        ["0 ms", "500 ms", "1000 ms", "1500 ms", "2000 ms", "2500 ms"],
        "a step under a second: ms"
    );
    assert_eq!(words(YKind::Share, 0.01), ["0.0%", "0.2%", "0.4%", "0.6%", "0.8%", "1.0%"]);
    assert_eq!(words(YKind::Number, 9500.), ["0", "2k", "4k", "6k", "8k"]);
    assert_eq!(words(YKind::Number, 0.005), ["0", "0.001", "0.002", "0.003", "0.004", "0.005"]);
    for (kind, high) in [(YKind::Number, 1e-7), (YKind::Bytes, 3.), (YKind::Duration, 7e6), (YKind::Share, 3e-5)] {
        let all = words(kind, high);
        let mut once = all.clone();
        once.dedup();
        assert_eq!(once, all, "{kind:?} to {high}: each tick its own words");
    }
}

#[test]
fn points_that_keep_coming_with_no_range_stop_at_the_most_the_oldest_going() {
    let mut chart = chart_of(vec![series("a", &[[0., 0.]])]);
    let came: Vec<[f64; 2]> = (1..=KEPT_MOST).map(|at| [f64::from(u32::try_from(at).expect("small")), 1.]).collect();
    chart.push(&[SeriesPoints { id: "a".into(), points: came }], None);
    let points = &chart.series[0].points;
    assert_eq!(points.len(), KEPT_MOST, "the most");
    assert_eq!(points[0][0], 1., "the oldest went");
    assert_eq!(points[KEPT_MOST - 1][0], f64::from(u32::try_from(KEPT_MOST).expect("small")), "the newest stayed");
}

#[test]
fn other_series_drop_what_was_read_and_keep_the_range_and_the_look() {
    let mut chart = chart_of(vec![series("a", &[[1., 1.], [2., 2.]])]);
    chart.hidden.insert("a".into());
    chart.cursor = Some(1.);
    (chart.range, chart.look, chart.asked) = (2, Look::Table, 7);
    let other = chart.other_series(Some("b9".into()));
    assert!(other.series.is_empty() && other.marks.is_empty(), "nothing of the item before");
    assert_eq!((other.item.as_deref(), other.range, other.look, other.asked), (Some("b9"), 2, Look::Table, 7));
    assert_eq!((other.cursor, other.hidden.len()), (None, 0), "the newest followed, nothing hidden");
}

#[test]
fn places_closer_than_their_words_are_written_finer() {
    use chrono::TimeZone as _;
    let at = chrono::Local.with_ymd_and_hms(2026, 12, 1, 11, 43, 36).single().expect("a time");
    let x = from_millis(at.timestamp_millis() + 250);
    assert_eq!(x_text(XKind::Time, x, &[], 5000.), "12-01 11:43:36", "seconds apart: to the second");
    assert_eq!(x_text(XKind::Time, x, &[], 600.), "12-01 11:43:36.250", "within a second: to the millisecond");
    assert_eq!(x_text(XKind::Number, 909.125, &[], 1.), "909");
    assert_eq!(x_text(XKind::Number, 909.125, &[], 0.005), "909.125");
    assert_eq!(x_text(XKind::Number, 909.125, &[], f64::INFINITY), "909.1", "one place: as a value is written");
    assert_eq!(least_step(&[1., 1.5, 4.]), 0.5);
    assert!(least_step(&[3.]).is_infinite());
}

#[test]
fn y_s_rule_draws_a_line_and_a_faint_band_at_each_step_within_y_and_dots_over_the_first() {
    let theme = Theme::default();
    let rule: unifyterm_plugin::manifest::Rule = serde_json::from_value(serde_json::json!({
        "base": "green",
        "steps": [{"from": 50, "color": "yellow"}, {"from": 80, "color": "red"}, {"from": 500, "color": "magenta"}]
    }))
    .expect("a rule");
    let mut scene = Scene::default();
    steps(&theme, &rule, (0., 100.), &mut scene);
    let yellow = crate::accent_of(Some(unifyterm_plugin::types::Color::Yellow), &theme).expect("a color");
    let red = crate::accent_of(Some(unifyterm_plugin::types::Color::Red), &theme).expect("a color");
    assert_eq!(scene.levels, [(0.5, yellow.opacity(0.7)), (0.2, red.opacity(0.7))], "500 is over y: not drawn");
    let edges: Vec<(f32, f32)> = scene.bands.iter().map(|(upper, lower, _)| (upper[0].1, lower[0].1)).collect();
    assert_eq!(edges, [(0.2, 0.5), (0., 0.2)], "yellow to red, red to the top; the base none");
    // A step under y's least: its band from the bottom, no line.
    let mut low = Scene::default();
    steps(&theme, &rule, (60., 100.), &mut low);
    assert_eq!(low.levels.len(), 1, "only red's line");
    assert_eq!(low.bands[0].1[0].1, 1., "yellow's band from the bottom");
    // A line's points at or over the first step are dots in their step's color.
    let spec: unifyterm_plugin::manifest::Chart = serde_json::from_value(serde_json::json!({
        "type": "line", "x": {"kind": "number"}, "y": {"kind": "number", "rule": "load"}
    }))
    .expect("a chart");
    // 50 is the first step's own from: a dot.
    let chart = chart_of(vec![series("cpu", &[[0., 10.], [1., 50.], [2., 90.]])]);
    let places = vec![0., 1., 2.];
    let drawing = Drawing {
        spec: &spec,
        chart: &chart,
        shown: &[0],
        places: &places,
        span: (0., 2.),
        bounds: (0., 100.),
        rule: Some(&rule),
    };
    let dots: Vec<Hsla> = scene_of(&theme, &drawing).dots.iter().map(|(_, color, _)| *color).collect();
    assert_eq!(dots, [yellow, red]);
    let plain = Drawing { rule: None, ..drawing };
    let bare = scene_of(&theme, &plain);
    assert!(bare.dots.is_empty() && bare.levels.is_empty() && bare.bands.is_empty(), "no rule: as before");
}

fn scene_of(theme: &Theme, drawing: &Drawing<'_>) -> Scene {
    scene(theme, drawing, None)
}
