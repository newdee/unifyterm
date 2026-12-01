use serde_json::json;
use unifyterm_plugin::manifest::{Column, ColumnKind};
use unifyterm_plugin::types::{Color, Row, RowTone, RowsList};

use super::*;

const NOW: i64 = 1_800_000_000_000;

fn column(id: &str, kind: ColumnKind) -> Column {
    Column { id: id.into(), title: id.into(), kind, grow: false }
}

fn columns() -> Vec<Column> {
    vec![
        column("name", ColumnKind::Text),
        column("restarts", ColumnKind::Number),
        column("age", ColumnKind::Time),
        column("status", ColumnKind::Tag),
    ]
}

fn row(id: &str, restarts: i64, age_s: i64, status: &str) -> Row {
    let mut cells = std::collections::BTreeMap::new();
    cells.insert("name".to_owned(), json!(id));
    cells.insert("restarts".to_owned(), json!(restarts));
    cells.insert("age".to_owned(), json!(NOW - age_s * 1000));
    cells.insert("status".to_owned(), json!({"text": status, "color": "green"}));
    Row { id: id.into(), cells, tone: None }
}

fn table_of(rows: Vec<Row>) -> Table {
    let mut table = Table::default();
    table.read(RowsList { rows, next: None }, Page::First);
    table
}

fn ids(table: &Table, shown: &[usize]) -> Vec<String> {
    shown.iter().map(|at| table.rows[*at].id.clone()).collect()
}

#[test]
fn each_kind_of_cell_is_shown_as_its_kind_says_and_what_cannot_be_read_is_nothing() {
    assert_eq!(cell_text(ColumnKind::Text, &json!("api"), NOW), "api");
    assert_eq!(cell_text(ColumnKind::Text, &json!(3), NOW), "3", "a number in a text column");
    assert_eq!(cell_text(ColumnKind::Number, &json!(2.0), NOW), "2", "a whole number without a point");
    assert_eq!(cell_text(ColumnKind::Number, &json!(2.5), NOW), "2.5");
    assert_eq!(cell_text(ColumnKind::Number, &json!(" 7 "), NOW), "7", "words that are a number");
    assert_eq!(cell_text(ColumnKind::Number, &json!("many"), NOW), "", "words that are not");
    assert_eq!(cell_text(ColumnKind::Time, &json!(NOW - 12_000), NOW), "12s");
    assert_eq!(cell_text(ColumnKind::Time, &json!(NOW - 3 * 60_000), NOW), "3m");
    assert_eq!(cell_text(ColumnKind::Time, &json!(NOW - 5 * 3_600_000), NOW), "5h");
    assert_eq!(cell_text(ColumnKind::Time, &json!(NOW - 4 * 86_400_000), NOW), "4d");
    assert_eq!(cell_text(ColumnKind::Time, &json!(NOW + 60_000), NOW), "0s", "a time to come");
    assert_eq!(cell_text(ColumnKind::Bytes, &json!(512), NOW), "512 B");
    assert_eq!(cell_text(ColumnKind::Bytes, &json!(1536), NOW), "1.5 KiB");
    assert_eq!(cell_text(ColumnKind::Bytes, &json!(214 * 1024 * 1024), NOW), "214 MiB");
    assert_eq!(cell_text(ColumnKind::Share, &json!(0.183), NOW), "18%");
    assert_eq!(cell_text(ColumnKind::Share, &json!(3), NOW), "100%", "kept within 0 and 1");
    assert_eq!(cell_text(ColumnKind::Tag, &json!("Running"), NOW), "Running");
    assert_eq!(cell_text(ColumnKind::Tag, &json!({"text": "Failed", "color": "red"}), NOW), "Failed");
    assert_eq!(cell_text(ColumnKind::Unknown, &json!("as words"), NOW), "as words");
    for kind in [ColumnKind::Text, ColumnKind::Number, ColumnKind::Time, ColumnKind::Bytes, ColumnKind::Tag] {
        assert_eq!(cell_text(kind, &json!(null), NOW), "", "{kind:?}: no cell");
        assert_eq!(cell_text(kind, &json!([1, 2]), NOW), "", "{kind:?}: a list");
    }
}

#[test]
fn numbers_sort_by_number_words_case_aside_and_empty_cells_last_both_ways() {
    let mut table = table_of(vec![row("b", 10, 5, "x"), row("A", 9, 50, "x"), row("c", 100, 1, "x")]);
    let mut odd = row("d", 0, 0, "x");
    odd.cells.insert("restarts".into(), json!("n/a"));
    odd.cells.insert("name".into(), json!(null));
    table.rows.push(odd);
    let columns = columns();
    assert_eq!(ids(&table, &table.shown(&columns, "", NOW)), ["b", "A", "c", "d"], "the plugin's order at first");
    table.sort_next(columns.len());
    assert_eq!(ids(&table, &table.shown(&columns, "", NOW)), ["A", "b", "c", "d"], "by name, case aside, empty last");
    table.sort_next(columns.len());
    assert_eq!(ids(&table, &table.shown(&columns, "", NOW)), ["A", "b", "c", "d"], "9 before 10 before 100, n/a last");
    table.reverse();
    assert_eq!(table.sort, Some((1, Order::Down)));
    assert_eq!(ids(&table, &table.shown(&columns, "", NOW)), ["d", "c", "b", "A"], "the other way: the empty first");
    table.sort_next(columns.len());
    table.sort_next(columns.len());
    table.sort_next(columns.len());
    assert_eq!(table.sort, None, "after the last column, the plugin's order again");
    table.reverse();
    assert_eq!(table.sort, Some((0, Order::Down)), "reversed with no sort: the first column, down");
    let mut empty = Table::default();
    empty.sort_next(0);
    assert_eq!(empty.sort, None, "no columns: nothing to sort by");
}

#[test]
fn a_number_comes_before_words_and_both_before_an_empty_cell_either_way_round() {
    let (number, text, empty) = (SortKey::Number(1.), SortKey::Text("a".into()), SortKey::Empty);
    for (a, b) in [(&number, &text), (&number, &empty), (&text, &empty)] {
        assert_eq!(a.cmp(b), Ordering::Less, "{a:?} before {b:?}");
        assert_eq!(b.cmp(a), Ordering::Greater, "{b:?} after {a:?}");
    }
    assert_eq!(empty.cmp(&SortKey::Empty), Ordering::Equal);
}

#[test]
fn a_search_keeps_the_rows_with_it_in_any_cell_as_shown() {
    let table =
        table_of(vec![row("api-1", 0, 5, "Running"), row("worker", 14, 60, "CrashLoop"), row("web", 0, 3, "run")]);
    let columns = columns();
    assert_eq!(ids(&table, &table.shown(&columns, "API", NOW)), ["api-1"], "case aside");
    assert_eq!(ids(&table, &table.shown(&columns, "crash", NOW)), ["worker"], "a tag's words");
    assert_eq!(ids(&table, &table.shown(&columns, "14", NOW)), ["worker"], "a number as shown");
    assert_eq!(ids(&table, &table.shown(&columns, "1m", NOW)), ["worker"], "a time as shown");
    assert_eq!(ids(&table, &table.shown(&columns, "  ", NOW)).len(), 3, "spaces alone: every row");
    assert!(table.shown(&columns, "nothing", NOW).is_empty());
}

#[test]
fn the_cursor_stays_on_its_row_as_rows_are_read_again_and_sorted_and_keeps_its_place_when_it_goes() {
    let columns = columns();
    let mut table = table_of(vec![row("a", 3, 0, "x"), row("b", 1, 0, "x"), row("c", 2, 0, "x")]);
    let shown = table.shown(&columns, "", NOW);
    assert_eq!(table.current(&shown).map(|row| row.id.as_str()), Some("a"), "the first at first");
    table.step(Move::By(1), &shown);
    table.step(Move::By(5), &shown);
    assert_eq!(table.current(&shown).map(|row| row.id.as_str()), Some("c"), "not past the last");
    table.step(Move::By(-1), &shown);
    table.sort = Some((1, Order::Up));
    let sorted = table.shown(&columns, "", NOW);
    assert_eq!(table.current(&sorted).map(|row| row.id.as_str()), Some("b"), "sorted: still on b");
    assert_eq!(table.at(&sorted), 0, "now first");
    table.read(
        RowsList { rows: vec![row("c", 2, 0, "x"), row("b", 9, 0, "x"), row("d", 0, 0, "x")], next: None },
        Page::First,
    );
    let again = table.shown(&columns, "", NOW);
    assert_eq!(table.current(&again).map(|row| row.id.as_str()), Some("b"), "read again: still on b");
    table.read(RowsList { rows: vec![row("c", 2, 0, "x"), row("d", 0, 0, "x")], next: None }, Page::First);
    let gone = table.shown(&columns, "", NOW);
    assert_eq!(table.at(&gone), 1, "b gone: the place it was at, within the rows");
    table.read(RowsList::default(), Page::First);
    let none = table.shown(&columns, "", NOW);
    assert_eq!((table.at(&none), table.current(&none)), (0, None), "no rows: nothing at the cursor");
    table.step(Move::Last, &none);
    table.mark(&none);
    assert!(table.marked.is_empty(), "nothing to mark");
}

#[test]
fn marks_follow_the_cursor_down_go_with_their_rows_and_a_page_more_adds_only_new_rows() {
    let columns = columns();
    let mut table = table_of(vec![row("a", 0, 0, "x"), row("b", 0, 0, "x"), row("c", 0, 0, "x")]);
    let shown = table.shown(&columns, "", NOW);
    table.mark(&shown);
    table.mark(&shown);
    assert_eq!(table.marked.iter().map(String::as_str).collect::<Vec<_>>(), ["a", "b"]);
    assert_eq!(table.current(&shown).map(|row| row.id.as_str()), Some("c"), "the cursor down after each");
    table.step(Move::First, &shown);
    table.mark(&shown);
    assert_eq!(table.marked.len(), 1, "marked again: no longer");
    table.read(RowsList { rows: vec![row("a", 0, 0, "x"), row("c", 0, 0, "x")], next: Some("2".into()) }, Page::First);
    assert!(table.marked.is_empty(), "b's mark went with b");
    table.read(RowsList { rows: vec![row("c", 9, 0, "x"), row("d", 0, 0, "x")], next: None }, Page::More);
    assert_eq!(ids(&table, &table.shown(&columns, "", NOW)), ["a", "c", "d"], "c once; d added");
    assert_eq!(table.next, None);
}

#[test]
fn more_rows_are_wanted_at_the_last_row_only_and_a_table_is_read_again_after_its_wait() {
    let columns = columns();
    let mut table = Table::default();
    table.read(RowsList { rows: vec![row("a", 0, 0, "x"), row("b", 0, 0, "x")], next: Some("2".into()) }, Page::First);
    let shown = table.shown(&columns, "", NOW);
    assert!(!table.wants_more(&shown));
    table.step(Move::Last, &shown);
    assert!(table.wants_more(&shown));
    assert!(!table.wants_more(&[]), "no rows shown: none wanted");
    let start = Instant::now();
    assert!(!table.due(None, start), "no refresh: never by itself");
    assert!(table.due(Some(5), start), "never asked: now");
    table.asked_at = Some(start);
    assert!(!table.due(Some(5), start + Duration::from_secs(4)));
    assert!(table.due(Some(5), start + Duration::from_secs(5)));
}

#[test]
fn the_keys_ask_for_what_the_table_does_and_leave_the_rest() {
    let key = |name: &str, typed: Option<char>| Key { name: name.into(), typed, ctrl: false, shift: false };
    assert_eq!(asked_of(&key("j", Some('j')), 0), Some(Asked::Move(Move::By(1))));
    assert_eq!(asked_of(&key("up", None), 0), Some(Asked::Move(Move::By(-1))));
    assert_eq!(asked_of(&key("g", Some('G')), 0), Some(Asked::Move(Move::Last)));
    assert_eq!(asked_of(&key("s", Some('s')), 0), Some(Asked::Sort));
    assert_eq!(asked_of(&key("s", Some('S')), 0), Some(Asked::Reverse));
    assert_eq!(asked_of(&key("space", Some(' ')), 0), Some(Asked::Mark));
    assert_eq!(asked_of(&key("enter", None), 0), Some(Asked::Details));
    assert_eq!(asked_of(&key("escape", None), 2), Some(Asked::Unmark), "Esc clears the marks first");
    assert_eq!(asked_of(&key("escape", None), 0), None, "and with none, leaves (the inbox's)");
    for (name, typed) in [("slash", Some('/')), ("f", Some('f')), ("r", Some('r')), ("q", Some('q')), ("tab", None)] {
        assert_eq!(asked_of(&key(name, typed), 0), None, "{name}: another's");
    }
    let ctrl = Key { name: "j".into(), typed: Some('j'), ctrl: true, shift: false };
    assert_eq!(asked_of(&ctrl, 0), None);
}

#[test]
fn columns_go_from_the_right_when_narrow_never_the_first_nor_the_growing_one() {
    let mut all = columns();
    all.push(column("node", ColumnKind::Text));
    all[3].grow = true;
    let (kept, hidden) = fitting(&all, 10_000.);
    assert_eq!((kept.len(), hidden), (5, 0), "room for all");
    let (kept, hidden) = fitting(&all, 420.);
    assert!(kept.contains(&0) && kept.contains(&3), "{kept:?}");
    assert_eq!(kept.len() + hidden, 5);
    assert!(hidden > 0);
    assert!(kept.windows(2).all(|pair| pair[0] < pair[1]), "in order: {kept:?}");
    let (kept, _) = fitting(&all, 10.);
    assert_eq!(kept, [0, 3], "too narrow for any: the first and the growing one stay");
    assert_eq!(growing(&columns()), 0, "none says it grows: the first");
}

#[test]
fn the_side_column_shows_the_first_cell_and_the_first_tag_those_marked_with_a_color_first() {
    let mut rows = vec![row("api", 0, 0, "Running"), row("worker", 14, 0, "CrashLoop"), row("migrate", 0, 0, "Done")];
    rows[1].tone = Some(RowTone::Color(Color::Red));
    rows[2].tone = Some(RowTone::Faint);
    rows.insert(0, row("old", 0, 0, "Done"));
    rows[0].tone = Some(RowTone::Faint);
    let side = side_rows(&rows, &columns(), NOW);
    let order: Vec<&str> = side.iter().map(|row| row.first.as_str()).collect();
    assert_eq!(order, ["worker", "api", "old", "migrate"], "red first, faint last, the rest as given");
    assert_eq!(side[0].tag.as_ref().map(|tag| tag.text.as_str()), Some("CrashLoop"));
    let no_tag = side_rows(&rows, &columns()[..1], NOW);
    assert!(no_tag.iter().all(|row| row.tag.is_none()), "no tag column: no tag");
}

#[test]
fn a_table_for_another_view_keeps_the_counts_of_what_was_asked_and_nothing_else() {
    let mut table = table_of(vec![row("a", 0, 0, "x")]);
    (table.asked, table.details_asked) = (7, 3);
    table.marked.insert("a".into());
    let fresh = table.fresh();
    assert_eq!((fresh.asked, fresh.details_asked), (7, 3), "an answer to the view before is never this one's");
    assert!(fresh.rows.is_empty() && fresh.marked.is_empty() && fresh.sort.is_none());
}

#[test]
fn a_refresh_reads_the_first_page_anew_and_keeps_the_pages_read_after_it() {
    let columns = columns();
    let mut table = Table::default();
    table.read(RowsList { rows: vec![row("a", 0, 0, "x"), row("b", 0, 0, "x")], next: Some("2".into()) }, Page::First);
    table.read(RowsList { rows: vec![row("c", 0, 0, "x"), row("d", 0, 0, "x")], next: Some("3".into()) }, Page::More);
    let shown = table.shown(&columns, "", NOW);
    table.step(Move::Last, &shown);
    table.read(RowsList { rows: vec![row("a", 5, 0, "x"), row("c", 1, 0, "x")], next: Some("2".into()) }, Page::Again);
    assert_eq!(
        ids(&table, &table.shown(&columns, "", NOW)),
        ["a", "c", "d"],
        "b gone; c now on the first page; d kept"
    );
    assert_eq!(table.next.as_deref(), Some("3"), "the next page is still the one after those read");
    assert_eq!(table.current(&table.shown(&columns, "", NOW)).map(|row| row.id.as_str()), Some("d"), "on its row");
    let mut one_page = Table::default();
    one_page.read(RowsList { rows: vec![row("a", 0, 0, "x")], next: Some("2".into()) }, Page::First);
    one_page.read(RowsList { rows: vec![row("a", 0, 0, "x")], next: None }, Page::Again);
    assert_eq!(one_page.next, None, "no page read after the first: the first's answer says");
}

#[test]
fn other_rows_drop_what_was_read_and_keep_the_sort_the_marks_and_the_counts() {
    let mut table = table_of(vec![row("a", 1, 10, "running"), row("b", 2, 20, "exited")]);
    table.sort = Some((1, Order::Down));
    table.marked.insert("b".into());
    (table.asked, table.next) = (4, Some("page-2".into()));
    let other = table.other_rows();
    assert!(other.rows.is_empty() && other.next.is_none() && other.details.is_none(), "nothing of the filter before");
    assert_eq!((other.sort, other.asked), (Some((1, Order::Down)), 4), "the sort and the count stay");
    assert!(other.marked.contains("b"), "marks stay until the rows come");
}
