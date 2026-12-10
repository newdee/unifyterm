use serde_json::json;
use unifyterm_plugin::manifest::{Column, ColumnKind};
use unifyterm_plugin::types::{Color, Row, RowTone, RowsList, TextCell};

use super::*;

const NOW: i64 = 1_800_000_000_000;

fn column(id: &str, kind: ColumnKind) -> Column {
    Column { id: id.into(), title: id.into(), kind, grow: false, rule: None }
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
    Row { id: id.into(), cells, tone: None, parent: None }
}

fn table_of(rows: Vec<Row>) -> Table {
    let mut table = Table::default();
    table.read(RowsList { rows, next: None, ..RowsList::default() }, Page::First);
    table
}

fn ids(table: &Table, shown: &[usize]) -> Vec<String> {
    shown.iter().map(|at| table.rows[*at].id.clone()).collect()
}

#[test]
fn a_text_cell_with_an_icon_is_its_words_to_sort_search_and_copy() {
    let folder = json!({"text": "src", "icon": "\u{f07b}", "iconColor": "blue"});
    assert_eq!(cell_text(ColumnKind::Text, &folder, NOW), "src", "the words, not the icon");
    assert_eq!(
        text_cell_of(&folder),
        Some(TextCell { text: "src".into(), icon: Some("\u{f07b}".into()), icon_color: Some(Color::Blue) })
    );
    let odd = json!({"text": "a.rs", "icon": "x", "iconColor": "teal"});
    assert_eq!(cell_text(ColumnKind::Text, &odd, NOW), "a.rs", "a color not known: still the words");
    assert_eq!(text_cell_of(&odd).and_then(|cell| cell.icon_color), Some(Color::Unknown));
    assert_eq!(cell_text(ColumnKind::Text, &json!({"icon": "x"}), NOW), "", "no text: nothing");
    assert_eq!(cell_text(ColumnKind::Number, &folder, NOW), "", "only a text column reads it");
    assert_eq!(sort_key(ColumnKind::Text, &folder), SortKey::Text("src".into()));
    assert_eq!(sort_key(ColumnKind::Text, &json!({"text": "", "icon": "x"})), SortKey::Empty);
    assert_eq!(text_cell_of(&json!("plain")), None, "a string is words without an icon");
    // Sorted and searched by the words: the icons would put z first and find "\u{f07b}".
    let named = |id: &str, icon: &str| {
        let mut row = row(id, 0, 0, "Running");
        row.cells.insert("name".into(), json!({"text": id, "icon": icon}));
        row
    };
    let table = table_of(vec![named("zeta", "\u{e7a8}"), named("alpha", "\u{f07b}")]);
    let columns = columns();
    let mut sorted = table.clone();
    sorted.sort = Some((0, Order::Up));
    assert_eq!(ids(&sorted, &sorted.shown(&columns, "", NOW, Rows::Flat)), ["alpha", "zeta"]);
    assert_eq!(ids(&table, &table.shown(&columns, "ZET", NOW, Rows::Flat)), ["zeta"]);
    assert!(table.shown(&columns, "\u{f07b}", NOW, Rows::Flat).is_empty(), "the icon is not searched");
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
    assert_eq!(
        ids(&table, &table.shown(&columns, "", NOW, Rows::Flat)),
        ["b", "A", "c", "d"],
        "the plugin's order at first"
    );
    table.sort_next(columns.len());
    assert_eq!(
        ids(&table, &table.shown(&columns, "", NOW, Rows::Flat)),
        ["A", "b", "c", "d"],
        "by name, case aside, empty last"
    );
    table.sort_next(columns.len());
    assert_eq!(
        ids(&table, &table.shown(&columns, "", NOW, Rows::Flat)),
        ["A", "b", "c", "d"],
        "9 before 10 before 100, n/a last"
    );
    table.reverse();
    assert_eq!(table.sort, Some((1, Order::Down)));
    assert_eq!(
        ids(&table, &table.shown(&columns, "", NOW, Rows::Flat)),
        ["d", "c", "b", "A"],
        "the other way: the empty first"
    );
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
    assert_eq!(ids(&table, &table.shown(&columns, "API", NOW, Rows::Flat)), ["api-1"], "case aside");
    assert_eq!(ids(&table, &table.shown(&columns, "crash", NOW, Rows::Flat)), ["worker"], "a tag's words");
    assert_eq!(ids(&table, &table.shown(&columns, "14", NOW, Rows::Flat)), ["worker"], "a number as shown");
    assert_eq!(ids(&table, &table.shown(&columns, "1m", NOW, Rows::Flat)), ["worker"], "a time as shown");
    assert_eq!(ids(&table, &table.shown(&columns, "  ", NOW, Rows::Flat)).len(), 3, "spaces alone: every row");
    assert_eq!(table.shown(&columns, "nothing", NOW, Rows::Flat), Vec::<usize>::new());
}

#[test]
fn the_cursor_stays_on_its_row_as_rows_are_read_again_and_sorted_and_keeps_its_place_when_it_goes() {
    let columns = columns();
    let mut table = table_of(vec![row("a", 3, 0, "x"), row("b", 1, 0, "x"), row("c", 2, 0, "x")]);
    let shown = table.shown(&columns, "", NOW, Rows::Flat);
    assert_eq!(table.current(&shown).map(|row| row.id.as_str()), Some("a"), "the first at first");
    table.step(Move::By(1), &shown);
    table.step(Move::By(5), &shown);
    assert_eq!(table.current(&shown).map(|row| row.id.as_str()), Some("c"), "not past the last");
    table.step(Move::By(-1), &shown);
    table.sort = Some((1, Order::Up));
    let sorted = table.shown(&columns, "", NOW, Rows::Flat);
    assert_eq!(table.current(&sorted).map(|row| row.id.as_str()), Some("b"), "sorted: still on b");
    assert_eq!(table.at(&sorted), 0, "now first");
    table.read(
        RowsList {
            rows: vec![row("c", 2, 0, "x"), row("b", 9, 0, "x"), row("d", 0, 0, "x")],
            next: None,
            ..RowsList::default()
        },
        Page::First,
    );
    let again = table.shown(&columns, "", NOW, Rows::Flat);
    assert_eq!(table.current(&again).map(|row| row.id.as_str()), Some("b"), "read again: still on b");
    table.read(
        RowsList { rows: vec![row("c", 2, 0, "x"), row("d", 0, 0, "x")], next: None, ..RowsList::default() },
        Page::First,
    );
    let gone = table.shown(&columns, "", NOW, Rows::Flat);
    assert_eq!(table.at(&gone), 1, "b gone: the place it was at, within the rows");
    table.read(RowsList::default(), Page::First);
    let none = table.shown(&columns, "", NOW, Rows::Flat);
    assert_eq!((table.at(&none), table.current(&none)), (0, None), "no rows: nothing at the cursor");
    table.step(Move::Last, &none);
    table.mark(&none);
    assert!(table.marked.is_empty(), "nothing to mark");
}

#[test]
fn marks_follow_the_cursor_down_go_with_their_rows_and_a_page_more_adds_only_new_rows() {
    let columns = columns();
    let mut table = table_of(vec![row("a", 0, 0, "x"), row("b", 0, 0, "x"), row("c", 0, 0, "x")]);
    let shown = table.shown(&columns, "", NOW, Rows::Flat);
    table.mark(&shown);
    table.mark(&shown);
    assert_eq!(table.marked.iter().map(String::as_str).collect::<Vec<_>>(), ["a", "b"]);
    assert_eq!(table.current(&shown).map(|row| row.id.as_str()), Some("c"), "the cursor down after each");
    table.step(Move::First, &shown);
    table.mark(&shown);
    assert_eq!(table.marked.len(), 1, "marked again: no longer");
    table.read(
        RowsList {
            rows: vec![row("a", 0, 0, "x"), row("c", 0, 0, "x")],
            next: Some("2".into()),
            ..RowsList::default()
        },
        Page::First,
    );
    assert!(table.marked.is_empty(), "b's mark went with b");
    table.read(
        RowsList { rows: vec![row("c", 9, 0, "x"), row("d", 0, 0, "x")], next: None, ..RowsList::default() },
        Page::More,
    );
    assert_eq!(ids(&table, &table.shown(&columns, "", NOW, Rows::Flat)), ["a", "c", "d"], "c once; d added");
    assert_eq!(table.next, None);
}

#[test]
fn more_rows_are_wanted_at_the_last_row_only_and_a_table_is_read_again_after_its_wait() {
    let columns = columns();
    let mut table = Table::default();
    table.read(
        RowsList {
            rows: vec![row("a", 0, 0, "x"), row("b", 0, 0, "x")],
            next: Some("2".into()),
            ..RowsList::default()
        },
        Page::First,
    );
    let shown = table.shown(&columns, "", NOW, Rows::Flat);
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
    assert_eq!(asked_of(&key("escape", None), 0), None, "and with none, the inbox's (which does not leave)");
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
    table.read(
        RowsList {
            rows: vec![row("a", 0, 0, "x"), row("b", 0, 0, "x")],
            next: Some("2".into()),
            ..RowsList::default()
        },
        Page::First,
    );
    table.read(
        RowsList {
            rows: vec![row("c", 0, 0, "x"), row("d", 0, 0, "x")],
            next: Some("3".into()),
            ..RowsList::default()
        },
        Page::More,
    );
    let shown = table.shown(&columns, "", NOW, Rows::Flat);
    table.step(Move::Last, &shown);
    table.read(
        RowsList {
            rows: vec![row("a", 5, 0, "x"), row("c", 1, 0, "x")],
            next: Some("2".into()),
            ..RowsList::default()
        },
        Page::Again,
    );
    assert_eq!(
        ids(&table, &table.shown(&columns, "", NOW, Rows::Flat)),
        ["a", "c", "d"],
        "b gone; c now on the first page; d kept"
    );
    assert_eq!(table.next.as_deref(), Some("3"), "the next page is still the one after those read");
    assert_eq!(
        table.current(&table.shown(&columns, "", NOW, Rows::Flat)).map(|row| row.id.as_str()),
        Some("d"),
        "on its row"
    );
    let mut one_page = Table::default();
    one_page
        .read(RowsList { rows: vec![row("a", 0, 0, "x")], next: Some("2".into()), ..RowsList::default() }, Page::First);
    one_page.read(RowsList { rows: vec![row("a", 0, 0, "x")], next: None, ..RowsList::default() }, Page::Again);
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

#[test]
fn a_filter_s_count_comes_with_a_first_page_and_stays_until_the_next_first_page() {
    let counts = |pairs: &[(&str, u64)]| -> BTreeMap<String, u64> {
        pairs.iter().map(|(name, count)| ((*name).to_owned(), *count)).collect()
    };
    let page = |id: &str, next: Option<&str>, given: &[(&str, u64)]| RowsList {
        rows: vec![row(id, 0, 0, "x")],
        next: next.map(str::to_owned),
        counts: counts(given),
    };
    let mut table = Table::default();
    table.read(page("a", Some("2"), &[("All", 6), ("Online", 4)]), Page::First);
    assert_eq!(table.counts, counts(&[("All", 6), ("Online", 4)]));
    table.read(page("b", None, &[]), Page::More);
    assert_eq!(table.counts, counts(&[("All", 6), ("Online", 4)]), "a later page leaves them");
    table.read(page("a", None, &[("All", 7), ("Online", 5)]), Page::Again);
    assert_eq!(table.counts, counts(&[("All", 7), ("Online", 5)]), "a refresh says them anew");
    let other = table.other_rows();
    assert_eq!(other.counts, table.counts, "another filter's rows coming: the chips keep their numbers");
    table.read(page("a", None, &[]), Page::Again);
    assert!(table.counts.is_empty(), "a first page with none: the plugin no longer counts");
    table.read(page("a", None, &[("All", 1)]), Page::First);
    assert!(table.fresh().counts.is_empty(), "another view: none");
}

/// A row of a tree: its name, its CPU, the row it is under.
fn node(id: &str, cpu: i64, parent: Option<&str>) -> Row {
    let mut cells = std::collections::BTreeMap::new();
    cells.insert("name".to_owned(), json!(id));
    cells.insert("restarts".to_owned(), json!(cpu));
    Row { id: id.into(), cells, tone: None, parent: parent.map(str::to_owned) }
}

#[test]
fn a_tree_shows_each_row_under_its_parent_sorted_among_its_siblings() {
    let columns = columns();
    // The child before its parent, a parent not read, and a cycle: no row is lost.
    let mut table = table_of(vec![
        node("bash", 1, Some("init")),
        node("init", 0, None),
        node("vim", 9, Some("bash")),
        node("cargo", 50, Some("bash")),
        node("orphan", 3, Some("gone")),
        node("a", 0, Some("b")),
        node("b", 0, Some("a")),
    ]);
    let shown = table.shown(&columns, "", NOW, Rows::Tree);
    assert_eq!(
        ids(&table, &shown),
        ["init", "bash", "vim", "cargo", "orphan", "a", "b"],
        "the plugin's order under each"
    );
    let depths: Vec<usize> = table.outline(&shown, "").iter().map(|outline| outline.depth).collect();
    assert_eq!(depths, [0, 1, 2, 2, 0, 0, 1], "the cycle cut at its first row");
    // Sorted by CPU, down: among siblings only; a parent stays over its rows.
    table.sort = Some((1, Order::Down));
    assert_eq!(
        ids(&table, &table.shown(&columns, "", NOW, Rows::Tree)),
        ["orphan", "init", "bash", "cargo", "vim", "a", "b"]
    );
    // Flat as before: the view says no tree, or `t` laid it flat.
    assert_eq!(ids(&table, &table.shown(&columns, "", NOW, Rows::Flat))[..2], ["cargo", "vim"]);
    table.shape = Some(Shape::Flat);
    assert_eq!(ids(&table, &table.shown(&columns, "", NOW, Rows::Tree))[..2], ["cargo", "vim"]);
    assert!(table.fresh().shape.is_none() && table.fresh().folded.is_empty(), "another view: afresh");
    // A tree that opens flat: flat until `t` makes it one; `t` laid flat stays flat either way.
    let mut opened = table.fresh();
    opened.rows.clone_from(&table.rows);
    opened.sort = table.sort;
    assert_eq!(opened.shape(Rows::TreeOpenedFlat), Shape::Flat);
    assert_eq!(ids(&opened, &opened.shown(&columns, "", NOW, Rows::TreeOpenedFlat))[..2], ["cargo", "vim"]);
    assert_eq!((opened.shape(Rows::Tree), opened.shape(Rows::Flat)), (Shape::Tree, Shape::Tree));
    opened.shape = Some(Shape::Tree);
    assert_eq!(ids(&opened, &opened.shown(&columns, "", NOW, Rows::TreeOpenedFlat))[..2], ["orphan", "init"]);
    opened.shape = Some(Shape::Flat);
    assert!(!opened.as_tree(Rows::Tree) && !opened.as_tree(Rows::TreeOpenedFlat) && !opened.as_tree(Rows::Flat));
}

#[test]
fn folding_hides_the_rows_under_and_survives_a_refresh_and_a_search_opens_it() {
    let columns = columns();
    let mut table = table_of(vec![
        node("init", 0, None),
        node("bash", 1, Some("init")),
        node("vim", 9, Some("bash")),
        node("sshd", 2, Some("init")),
    ]);
    // On vim, with none under it: bash, above it, folds and the cursor goes there (not to sshd,
    // now where vim was).
    let shown = table.shown(&columns, "", NOW, Rows::Tree);
    table.put(&shown, 2);
    table.fold(&shown);
    let shown = table.shown(&columns, "", NOW, Rows::Tree);
    assert_eq!(ids(&table, &shown), ["init", "bash", "sshd"]);
    assert_eq!(table.current(&shown).map(|row| row.id.as_str()), Some("bash"));
    assert_eq!(table.outline(&shown, "")[1].fold, Fold::Folded(1), "bash: folded, one row under it");
    // On bash: open, then folded again.
    table.fold(&shown);
    let shown = table.shown(&columns, "", NOW, Rows::Tree);
    assert_eq!(shown.len(), 4);
    table.fold(&shown);
    let shown = table.shown(&columns, "", NOW, Rows::Tree);
    assert_eq!(ids(&table, &shown), ["init", "bash", "sshd"]);
    // On a row with none under it, its parent folds and the cursor goes there.
    table.put(&shown, 2);
    table.fold(&shown);
    let shown = table.shown(&columns, "", NOW, Rows::Tree);
    assert_eq!(ids(&table, &shown), ["init"]);
    assert_eq!(table.current(&shown).map(|row| row.id.as_str()), Some("init"));
    assert_eq!(table.outline(&shown, "")[0].fold, Fold::Folded(3));
    // Read again: still folded. A search: the rows found and those above, none folded.
    table.read(RowsList { rows: table.rows.clone(), next: None, ..RowsList::default() }, Page::Again);
    assert_eq!(ids(&table, &table.shown(&columns, "", NOW, Rows::Tree)), ["init"]);
    let found = table.shown(&columns, "vim", NOW, Rows::Tree);
    assert_eq!(ids(&table, &found), ["init", "bash", "vim"]);
    assert!(table.outline(&found, "vim").iter().all(|outline| !matches!(outline.fold, Fold::Folded(_))));
    // O: all open (every parent was folded); again: all folded, the cursor on its tree's top.
    table.fold_all(&table.shown(&columns, "", NOW, Rows::Tree));
    let shown = table.shown(&columns, "", NOW, Rows::Tree);
    assert_eq!(shown.len(), 4);
    table.put(&shown, 2);
    table.fold_all(&shown);
    let shown = table.shown(&columns, "", NOW, Rows::Tree);
    assert_eq!(ids(&table, &shown), ["init"]);
    assert_eq!(table.current(&shown).map(|row| row.id.as_str()), Some("init"));
    // No row has rows under it: folding does nothing, and nothing breaks.
    let mut flat = table_of(vec![node("x", 0, None), node("y", 0, None)]);
    let shown = flat.shown(&columns, "", NOW, Rows::Tree);
    flat.fold(&shown);
    flat.fold_all(&shown);
    assert_eq!(flat.shown(&columns, "", NOW, Rows::Tree).len(), 2);
    let none = table_of(Vec::new());
    assert_eq!(none.shown(&columns, "", NOW, Rows::Tree), Vec::<usize>::new());
}

#[test]
fn a_deep_tree_is_set_in_no_further_than_the_most() {
    let rows: Vec<Row> =
        (0..100).map(|at| node(&format!("r{at}"), 0, (at > 0).then(|| format!("r{}", at - 1)).as_deref())).collect();
    let table = table_of(rows);
    let shown = table.shown(&columns(), "", NOW, Rows::Tree);
    assert_eq!(shown.len(), 100);
    assert_eq!(table.outline(&shown, "").last().map(|outline| outline.depth), Some(DEPTH_MOST));
    let key = |typed: char| Key { name: typed.to_string(), typed: Some(typed), ctrl: false, shift: false };
    assert_eq!(folding_of(&key('o')), Some(Folding::Row));
    assert_eq!(folding_of(&key('t')), Some(Folding::Shape));
    assert_eq!(folding_of(&key('x')), None);
}

#[test]
fn a_cycle_a_row_leads_into_is_cut_at_its_row_read_first_and_a_long_chain_is_whole() {
    let columns = columns();
    // x is under a; a, b, c are a cycle (a under b under c under a): cut at a, read first of them.
    let table = table_of(vec![
        node("x", 0, Some("a")),
        node("a", 0, Some("b")),
        node("b", 0, Some("c")),
        node("c", 0, Some("a")),
    ]);
    let shown = table.shown(&columns, "", NOW, Rows::Tree);
    assert_eq!(ids(&table, &shown), ["a", "x", "c", "b"]);
    let depths: Vec<usize> = table.outline(&shown, "").iter().map(|outline| outline.depth).collect();
    assert_eq!(depths, [0, 1, 1, 2]);
    // 5000 rows, each under the one before (walked up once each: 1.2 ms in a debug build, was 58).
    let chain = table_of(
        (0..5000).map(|at| node(&format!("r{at}"), 0, (at > 0).then(|| format!("r{}", at - 1)).as_deref())).collect(),
    );
    let shown = chain.shown(&columns, "", NOW, Rows::Tree);
    assert_eq!(shown, (0..5000).collect::<Vec<usize>>());
    let outline = chain.outline(&shown, "");
    assert_eq!((outline[0].depth, outline[31].depth, outline[4999].depth), (0, 31, DEPTH_MOST));
}

#[test]
fn a_trend_is_its_numbers_shown_as_a_line_sorted_and_read_by_its_last_and_colored_by_its_rule() {
    let many: Vec<f64> = (0..200).map(f64::from).collect();
    let numbers = trend_of(&json!(many)).expect("numbers");
    assert_eq!(numbers.len(), TREND_MOST, "the last kept");
    assert_eq!(numbers.last(), Some(&199.));
    assert_eq!(trend_of(&json!([1])), None, "one number is no line");
    assert_eq!(trend_of(&json!([1, "x", 3])), None, "not all numbers");
    assert_eq!(trend_of(&json!("1,2")), None);
    assert_eq!(cell_text(ColumnKind::Trend, &json!([3, 9.5]), NOW), "9.5", "words: the last number");
    assert_eq!(cell_text(ColumnKind::Trend, &json!(4), NOW), "");
    assert_eq!(sort_key(ColumnKind::Trend, &json!([90, 2])), SortKey::Number(2.), "sorted by the last");
    assert_eq!(sort_key(ColumnKind::Trend, &json!(null)), SortKey::Empty);
    // A column's rule colors it by its number (a trend's last); no rule, a rule not had, or no
    // number: none.
    let theme = crate::theme::Theme::default();
    let rule: unifyterm_plugin::manifest::Rule =
        serde_json::from_value(json!({"steps": [{"from": 0.5, "color": "yellow"}, {"from": 0.8, "color": "red"}]}))
            .expect("a rule");
    let rules = BTreeMap::from([("load".to_owned(), rule)]);
    let marked = BTreeSet::new();
    let look = Look {
        columns: &[],
        shown: &[],
        query: "",
        now_ms: NOW,
        width: 800.,
        focused: false,
        marked: &marked,
        note: None,
        outline: None,
        rules: &rules,
    };
    let colored = |kind: ColumnKind, rule: Option<&str>, cell: serde_json::Value| {
        let spec = Column { rule: rule.map(str::to_owned), ..column("cpu", kind) };
        look.ruled(&theme, &spec, &cell)
    };
    let red = crate::accent_of(Some(Color::Red), &theme);
    let yellow = crate::accent_of(Some(Color::Yellow), &theme);
    assert_eq!(colored(ColumnKind::Share, Some("load"), json!(0.9)), red);
    assert_eq!(colored(ColumnKind::Number, Some("load"), json!(0.6)), yellow);
    assert_eq!(colored(ColumnKind::Trend, Some("load"), json!([0.9, 0.6])), yellow, "a trend by its last");
    assert_eq!(colored(ColumnKind::Share, Some("load"), json!(0.1)), None, "below every step, no base: plain");
    assert_eq!(colored(ColumnKind::Share, None, json!(0.9)), None);
    assert_eq!(colored(ColumnKind::Share, Some("gone"), json!(0.9)), None);
    assert_eq!(colored(ColumnKind::Share, Some("load"), json!("high")), None);
}

#[test]
fn the_list_draws_only_the_lines_asked_for_and_after_the_rows_one_that_says_more_can_be_read() {
    let theme = crate::theme::Theme::default();
    let mut table = table_of((0..5000).map(|at| row(&format!("r{at}"), 0, 1, "up")).collect());
    let frame = Frame {
        columns: columns(),
        shown: (0..5000).collect(),
        query: String::new(),
        outline: None,
        now_ms: NOW,
        width: 800.,
        focused: true,
    };
    let (marked, rules) = (BTreeSet::new(), BTreeMap::new());
    let click = |_: usize| -> Click { Box::new(|_, _, _| {}) };
    let look = frame.look(&marked, &rules, None);
    assert_eq!(line_count(&table, &look), 5000);
    assert_eq!(lines(&theme, &table, &look, 4990..5000, &click).len(), 10, "ten of 5000 asked, ten drawn");
    table.next = Some("page 2".into());
    assert_eq!(line_count(&table, &look), 5001, "and the line that says more");
    assert_eq!(lines(&theme, &table, &look, 4995..5001, &click).len(), 6);
    // A place among those shown that the rows no longer have: an empty line, not a panic.
    let gone = Frame { shown: vec![0, 9999], ..frame };
    let look = gone.look(&marked, &rules, None);
    assert_eq!(lines(&theme, &table, &look, 0..3, &click).len(), 3);
}

#[test]
fn the_details_take_at_most_their_width_and_at_most_half_the_room() {
    // No share given or chosen: as before 0.40.
    assert!((details_width(1200., None) - DETAILS_WIDTH).abs() < f32::EPSILON, "a wide window: as before");
    assert!((details_width(600., None) - DETAILS_WIDTH).abs() < f32::EPSILON, "half is exactly the width");
    assert!((details_width(360., None) - 180.).abs() < f32::EPSILON, "a narrow window: half for the table");
    assert!(details_width(0., None).abs() < f32::EPSILON);
    assert!(details_width(-50., None).abs() < f32::EPSILON, "no room: none, not less");
}

#[test]
fn a_share_of_the_room_is_kept_within_bounds() {
    let close = |got: f32, want: f32| (got - want).abs() < 0.01;
    assert!(close(details_width(1200., Some(0.5)), 600.), "half: wider than 300 px");
    assert!(close(details_width(1000., Some(0.95)), 800.), "the table keeps a fifth");
    assert!(close(details_width(1000., Some(0.01)), 200.), "the details keep a fifth");
    assert!(close(details_width(1000., Some(f64::NAN)), 200.), "not a number: the least");
    assert!(details_width(-5., Some(0.5)).abs() < f32::EPSILON, "no room: none");
}

#[test]
fn the_line_moves_by_round_steps_within_bounds() {
    let close = |got: f64, want: f64| (got - want).abs() < 1e-9;
    // 300 of 1000: `<` (details wider) to 0.35, `>` to 0.25.
    assert!(close(share_moved(300., 1000., 1), 0.35), "{}", share_moved(300., 1000., 1));
    assert!(close(share_moved(300., 1000., -1), 0.25), "{}", share_moved(300., 1000., -1));
    // Between steps (0.47, as dragged): the next round share that way.
    assert!(close(share_moved(470., 1000., 1), 0.5), "up to the next step");
    assert!(close(share_moved(470., 1000., -1), 0.45), "down to the next step");
    assert!(close(share_moved(800., 1000., 1), 0.8), "no wider than the most");
    assert!(close(share_moved(200., 1000., -1), 0.2), "no narrower than the least");
    // 0.1 + 0.2 is not 0.3 in floats: a step from a share made of steps still lands on the next.
    assert!(close(share_moved(550., 1000., 1), 0.6), "{}", share_moved(550., 1000., 1));
    assert!(close(share_moved(0., 0., 1), 0.55), "no room: from half");
}

#[test]
fn the_line_dragged_leaves_the_details_the_room_right_of_the_pointer() {
    let close = |got: Option<f64>, want: f64| got.is_some_and(|got| (got - want).abs() < 1e-6);
    assert!(close(share_at(700., 100., 1000.), 0.4), "{:?}", share_at(700., 100., 1000.));
    assert!(close(share_at(100., 100., 1000.), 0.8), "far left: the most");
    assert!(close(share_at(2000., 100., 1000.), 0.2), "past the right: the least");
    assert_eq!(share_at(500., 0., 0.), None, "no room");
}

#[test]
fn the_line_keys_are_the_table_s() {
    let key = |typed: char| Key { name: typed.to_string(), typed: Some(typed), ctrl: false, shift: true };
    assert_eq!(asked_of(&key('<'), 0), Some(Asked::Line(1)), "< widens the details");
    assert_eq!(asked_of(&key('>'), 0), Some(Asked::Line(-1)), "> narrows them");
}
