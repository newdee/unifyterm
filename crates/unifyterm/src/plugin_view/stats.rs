//! A view's line of numbers (`docs/plan-plugins.md` 19.2): what the plugin gives (`stats/get`),
//! of the whole view or of the row at the cursor, drawn in one line over the view. It is no part:
//! it has no keys, and Tab passes it by. A number may be colored by a rule, and show its last
//! values as a small line (20.3), which the host keeps.

use std::collections::{BTreeMap, VecDeque};
use std::time::{Duration, Instant};

use gpui::{SharedString, div, prelude::*, px};
use unifyterm_plugin::manifest::{ColumnKind, Follows, Rule};
use unifyterm_plugin::types::{STATS_MOST, Stat};

use super::table::{cell_text, number_of};
use crate::inbox::look::Colors;
use crate::theme::Theme;

/// The numbers shown, and what was asked for them.
#[derive(Debug, Clone, Default)]
pub(crate) struct Stats {
    pub(crate) list: Vec<Stat>,
    /// The row they are of, when they follow the row: read again only when it is another.
    pub(crate) item: Option<String>,
    /// How many times they were asked for: an answer to one asked before the last is let go.
    pub(crate) asked: u64,
    pub(crate) asked_at: Option<Instant>,
    /// The last values of each number that shows its trend, by its label: no more than
    /// [`TREND_KEPT`]; they go when the view, the filter or the row followed changes.
    pub(crate) trends: BTreeMap<String, VecDeque<f64>>,
}

/// How many of a number's values its small line shows.
pub(crate) const TREND_KEPT: usize = 30;
/// The small line's width and height.
const TREND_WIDTH: f32 = 56.;
const TREND_HEIGHT: f32 = 14.;

impl Stats {
    /// None for another view; the count of what was asked goes on, so that an answer to the view
    /// before is never taken for this one's.
    pub(crate) fn fresh(&self) -> Self {
        Self { asked: self.asked, ..Self::default() }
    }

    /// The numbers come: no more than [`STATS_MOST`] kept. Each that shows its trend (a number,
    /// share, size or time) adds its value to its line; numbers of another row start their lines
    /// anew, and a number no longer given (or no longer a number) loses its line.
    pub(crate) fn read(&mut self, mut list: Vec<Stat>, item: Option<String>) {
        list.truncate(STATS_MOST);
        if item != self.item {
            self.trends.clear();
        }
        let mut trends = BTreeMap::new();
        // Only what is a number of its kind: a text that reads as one is a text (20.3).
        let counted = |kind: ColumnKind| {
            matches!(kind, ColumnKind::Number | ColumnKind::Share | ColumnKind::Bytes | ColumnKind::Time)
        };
        for stat in list.iter().filter(|stat| stat.trend && counted(stat.kind)) {
            let Some(value) = number_of(&stat.value).filter(|value| value.is_finite()) else { continue };
            let mut line = self.trends.remove(&stat.label).unwrap_or_default();
            line.push_back(value);
            while line.len() > TREND_KEPT {
                line.pop_front();
            }
            trends.insert(stat.label.clone(), line);
        }
        (self.list, self.item, self.trends) = (list, item, trends);
    }

    /// Another filter: the numbers' lines start anew.
    pub(crate) fn other_filter(&mut self) {
        self.trends.clear();
    }

    /// The numbers to draw: when they follow the row, only those of `current`, the row at the
    /// cursor (an answer for a row before, still coming, is never shown as this one's).
    pub(crate) fn shown(&self, follows: Option<Follows>, current: Option<&str>) -> &[Stat] {
        match follows {
            Some(Follows::Row) if self.item.as_deref() != current || current.is_none() => &[],
            _ => &self.list,
        }
    }

    /// Whether numbers read again each `refresh` seconds are to be read now.
    pub(crate) fn due(&self, refresh: Option<u32>, now: Instant) -> bool {
        let Some(every) = refresh else { return false };
        self.asked_at.is_none_or(|at| now.saturating_duration_since(at) >= Duration::from_secs(u64::from(every)))
    }
}

/// Each number as shown: its label, and its value as a table's cell of its kind.
pub(crate) fn words(list: &[Stat], now_ms: i64) -> Vec<(String, String)> {
    list.iter().map(|stat| (stat.label.clone(), cell_text(stat.kind, &stat.value, now_ms))).collect()
}

/// What a number is colored by: the rule it names (when it has a number), else its tone; none,
/// the plain ink.
pub(crate) fn ink_of(stat: &Stat, rules: &BTreeMap<String, Rule>, theme: &Theme) -> Option<gpui::Hsla> {
    let by_rule = stat.rule.as_ref().and_then(|name| rules.get(name)).zip(number_of(&stat.value));
    match by_rule {
        Some((rule, value)) => crate::ruled(Some(rule), value, theme),
        None => crate::accent_of(stat.tone, theme),
    }
}

/// The line: each label, then its value (in its color) and its small line, one after another;
/// what does not fit is cut. None when there are no numbers.
pub(crate) fn line(
    theme: &Theme,
    list: &[Stat],
    now_ms: i64,
    rules: &BTreeMap<String, Rule>,
    trends: &BTreeMap<String, VecDeque<f64>>,
) -> Option<gpui::Div> {
    if list.is_empty() {
        return None;
    }
    let colors = Colors::of(theme);
    let items = list.iter().zip(words(list, now_ms)).map(|(stat, (label, value))| {
        let ink = ink_of(stat, rules, theme).unwrap_or(colors.ink);
        let trend = trends.get(&stat.label).filter(|line| stat.trend && line.len() >= 2).map(|line| {
            super::chart::spark_line(&line.iter().copied().collect::<Vec<f64>>(), ink, TREND_WIDTH, TREND_HEIGHT)
        });
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap_1()
            .child(div().text_color(colors.muted).child(SharedString::from(label)))
            .child(div().text_color(ink).child(SharedString::from(value)))
            .children(trend)
    });
    Some(
        div()
            .flex()
            .flex_none()
            .gap_4()
            .px_3()
            .py(px(5.))
            .overflow_hidden()
            .whitespace_nowrap()
            .text_size(px(12.5))
            .border_b_1()
            .border_color(colors.rule)
            .children(items),
    )
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn stat(label: &str, value: serde_json::Value, kind: ColumnKind) -> Stat {
        Stat { label: label.into(), value, kind, ..Stat::default() }
    }

    #[test]
    fn each_number_is_shown_as_a_cell_of_its_kind_and_no_more_than_the_most_are_kept() {
        let now = 1_800_000_000_000;
        let list = vec![
            stat("CPU", json!(0.42), ColumnKind::Share),
            stat("Memory", json!(3_221_225_472_u64), ColumnKind::Bytes),
            stat("Processes", json!(312), ColumnKind::Number),
            stat("Up", json!(now - 3 * 3_600_000), ColumnKind::Time),
            stat("State", json!("fine"), ColumnKind::Text),
            stat("Odd", json!({"a": 1}), ColumnKind::Number),
        ];
        let shown = words(&list, now);
        let values: Vec<&str> = shown.iter().map(|(_, value)| value.as_str()).collect();
        assert_eq!(values, ["42%", "3.0 GiB", "312", "3h", "fine", ""], "what cannot be read: nothing");
        let mut stats = Stats::default();
        stats.read((0..20).map(|at| stat(&at.to_string(), json!(at), ColumnKind::Number)).collect(), None);
        assert_eq!(stats.list.len(), STATS_MOST);
        stats.asked = 5;
        let fresh = stats.fresh();
        assert!(fresh.list.is_empty() && fresh.item.is_none() && fresh.asked == 5);
        let start = Instant::now();
        assert!(!stats.due(None, start), "no refresh: never by itself");
        assert!(stats.due(Some(5), start), "never asked: now");
        stats.asked_at = Some(start);
        assert!(!stats.due(Some(5), start + Duration::from_secs(4)));
        assert!(stats.due(Some(5), start + Duration::from_secs(5)));
        assert!(line(&Theme::default(), &[], now, &BTreeMap::new(), &BTreeMap::new()).is_none(), "no numbers: no line");
        // Of the row at the cursor only, when they follow the row.
        let mut of_row = Stats::default();
        of_row.read(vec![stat("CPU", json!(0.4), ColumnKind::Share)], Some("a".to_owned()));
        assert_eq!(of_row.shown(Some(Follows::Row), Some("a")).len(), 1);
        assert!(of_row.shown(Some(Follows::Row), Some("b")).is_empty(), "another row: not its numbers");
        assert!(of_row.shown(Some(Follows::Row), None).is_empty(), "no row: none");
        assert_eq!(of_row.shown(Some(Follows::View), Some("b")).len(), 1, "of the view: whatever the row");
        assert_eq!(of_row.shown(None, None).len(), 1);
        // The view's numbers, the view now saying they follow the row, and no row: none.
        let mut of_view = Stats::default();
        of_view.read(vec![stat("Running", json!(4), ColumnKind::Number)], None);
        assert!(of_view.shown(Some(Follows::Row), None).is_empty(), "not a row's numbers");
    }

    #[test]
    fn a_number_keeps_its_last_values_while_the_same_row_is_followed_and_a_rule_beats_its_tone() {
        let trend =
            |label: &str, value: serde_json::Value| Stat { trend: true, ..stat(label, value, ColumnKind::Number) };
        let mut stats = Stats::default();
        for at in 0..40 {
            stats.read(vec![trend("CPU", json!(at)), stat("Plain", json!(at), ColumnKind::Number)], Some("a".into()));
        }
        let cpu: Vec<f64> = stats.trends["CPU"].iter().copied().collect();
        assert_eq!(cpu.len(), TREND_KEPT);
        assert_eq!((cpu[0], cpu[TREND_KEPT - 1]), (10., 39.), "the last kept, oldest first");
        assert!(!stats.trends.contains_key("Plain"), "no trend asked: none kept");
        stats.read(vec![Stat { trend: true, ..stat("Words", json!("42"), ColumnKind::Text) }], Some("a".into()));
        assert!(stats.trends.is_empty(), "a text, though it reads as a number: none kept");
        let kinds = [ColumnKind::Number, ColumnKind::Share, ColumnKind::Bytes, ColumnKind::Time];
        stats.read(
            kinds.iter().map(|kind| Stat { trend: true, ..stat(&format!("{kind:?}"), json!(7), *kind) }).collect(),
            None,
        );
        assert_eq!(stats.trends.len(), 4, "a number, share, size and time each keep theirs: {:?}", stats.trends.keys());
        stats.read(vec![trend("CPU", json!("busy"))], Some("a".into()));
        assert!(stats.trends.is_empty(), "no longer a number: its line goes");
        stats.read(vec![trend("CPU", json!(1))], Some("a".into()));
        stats.read(vec![trend("CPU", json!(2))], Some("b".into()));
        assert_eq!(stats.trends["CPU"].len(), 1, "another row: anew");
        stats.other_filter();
        assert!(stats.trends.is_empty(), "another filter: anew");
        assert!(stats.fresh().trends.is_empty(), "another view: anew");
        // A rule beats the tone; a rule not had, or no number, leaves the tone.
        let theme = Theme::default();
        let rule: Rule =
            serde_json::from_value(json!({"base": "green", "steps": [{"from": 80, "color": "red"}]})).expect("a rule");
        let rules = BTreeMap::from([("load".to_owned(), rule)]);
        let toned = |value: serde_json::Value, rule: &str| Stat {
            rule: Some(rule.into()),
            tone: Some(unifyterm_plugin::types::Color::Blue),
            ..stat("CPU", value, ColumnKind::Number)
        };
        let red = crate::accent_of(Some(unifyterm_plugin::types::Color::Red), &theme);
        let green = crate::accent_of(Some(unifyterm_plugin::types::Color::Green), &theme);
        let blue = crate::accent_of(Some(unifyterm_plugin::types::Color::Blue), &theme);
        assert_eq!(ink_of(&toned(json!(91), "load"), &rules, &theme), red);
        assert_eq!(ink_of(&toned(json!(12), "load"), &rules, &theme), green);
        assert_eq!(ink_of(&toned(json!(91), "other"), &rules, &theme), blue);
        assert_eq!(ink_of(&toned(json!("x"), "load"), &rules, &theme), blue);
    }
}
