//! A view's line of numbers (`docs/plan-plugins.md` 19.2): what the plugin gives (`stats/get`),
//! of the whole view or of the row at the cursor, drawn in one line over the view. It is no part:
//! it has no keys, and Tab passes it by.

use std::time::{Duration, Instant};

use gpui::{SharedString, div, prelude::*, px};
use unifyterm_plugin::manifest::Follows;
use unifyterm_plugin::types::{STATS_MOST, Stat};

use super::table::cell_text;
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
}

impl Stats {
    /// None for another view; the count of what was asked goes on, so that an answer to the view
    /// before is never taken for this one's.
    pub(crate) fn fresh(&self) -> Self {
        Self { asked: self.asked, ..Self::default() }
    }

    /// The numbers come: no more than [`STATS_MOST`] kept.
    pub(crate) fn read(&mut self, mut list: Vec<Stat>, item: Option<String>) {
        list.truncate(STATS_MOST);
        (self.list, self.item) = (list, item);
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

/// The line: each label, then its value (in its color), one after another; what does not fit is
/// cut. None when there are no numbers.
pub(crate) fn line(theme: &Theme, list: &[Stat], now_ms: i64) -> Option<gpui::Div> {
    if list.is_empty() {
        return None;
    }
    let colors = Colors::of(theme);
    let items = list.iter().zip(words(list, now_ms)).map(|(stat, (label, value))| {
        let ink = crate::accent_of(stat.tone, theme).unwrap_or(colors.ink);
        div()
            .flex_none()
            .flex()
            .gap_1()
            .child(div().text_color(colors.muted).child(SharedString::from(label)))
            .child(div().text_color(ink).child(SharedString::from(value)))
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
    use unifyterm_plugin::manifest::ColumnKind;

    use super::*;

    fn stat(label: &str, value: serde_json::Value, kind: ColumnKind) -> Stat {
        Stat { label: label.into(), value, kind, tone: None }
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
        assert!(line(&Theme::default(), &[], now).is_none(), "no numbers: no line");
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
}
