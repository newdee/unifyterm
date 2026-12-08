//! The keys of an inbox, as the mail has taken them (its foot line and its `?` list them), and the
//! edges found before: a key acts only on what is in sight; the keys of the list start at the first
//! when none in sight is chosen.

use super::*;

/// What a confirmation does, in these tests.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Then {
    Send,
}

fn key(name: &str) -> Key {
    let typed = (name.chars().count() == 1).then(|| name.chars().next()).flatten();
    Key { name: name.to_lowercase(), typed, ctrl: false, shift: false }
}

fn ctrl(name: &str) -> Key {
    Key { name: name.into(), typed: None, ctrl: true, shift: false }
}

fn shift_tab() -> Key {
    Key { name: "tab".into(), typed: None, ctrl: false, shift: true }
}

/// A list of three, the second chosen; a conversation of two messages, the second with two files.
fn facts<'a>(listed: &'a [i64], chosen: Option<&'a i64>, messages: &'a [&'a str]) -> Facts<'a, i64> {
    Facts {
        side: Side { count: 3, first: 0, shown: 0, shape: Shape::Column },
        listed,
        chosen,
        messages,
        files: 2,
        zones: Zones::Four,
    }
}

fn nav(zone: Zone) -> Nav<Then> {
    Nav { zone, ..Nav::default() }
}

const LISTED: [i64; 3] = [10, 20, 30];
const MESSAGES: [&str; 2] = ["The release was Friday.", "Can it be Thursday?\nThe tests are green."];

#[test]
fn zones_are_taken_with_numbers_tab_h_and_l() {
    let facts = facts(&LISTED, Some(&20), &MESSAGES);
    let mut keys = nav(Zone::List);
    assert_eq!(take(&mut keys, &key("3"), &facts), Outcome::Done);
    assert_eq!(keys.zone, Zone::Conversation);
    take(&mut keys, &key("tab"), &facts);
    assert_eq!(keys.zone, Zone::Compose);
    take(&mut keys, &key("tab"), &facts);
    assert_eq!(keys.zone, Zone::Side, "round from 4 to 1");
    take(&mut keys, &shift_tab(), &facts);
    assert_eq!(keys.zone, Zone::Compose, "and back");
    take(&mut keys, &key("h"), &facts);
    assert_eq!(keys.zone, Zone::List, "h: left, to the list");
    // On the list nothing is to its left: h goes on to the list's keys, a plugin's action on it (0.36).
    assert_eq!(take(&mut keys, &key("h"), &facts), Outcome::Do(Step::Source(Zone::List, key("h"))));
    assert_eq!(keys.zone, Zone::List, "and the keys stay on the list");
    take(&mut keys, &key("1"), &facts);
    take(&mut keys, &key("h"), &facts);
    assert_eq!(keys.zone, Zone::Side, "h stays at the side");
    take(&mut keys, &key("l"), &facts);
    assert_eq!(keys.zone, Zone::Conversation, "l: from the side or the list to the conversation");
    take(&mut keys, &key("4"), &facts);
    take(&mut keys, &key("l"), &facts);
    assert_eq!(keys.zone, Zone::Compose, "l does not leave [4]");
}

#[test]
fn everywhere_keys_say_what_is_to_be_done() {
    let facts = facts(&LISTED, Some(&20), &MESSAGES);
    for zone in Zone::ALL {
        let mut keys = nav(zone);
        assert_eq!(take(&mut keys, &key("q"), &facts), Outcome::Do(Step::Leave), "{zone:?}");
        // Esc never leaves: in NORMAL with nothing to take away, it does nothing, in every zone.
        assert_eq!(take(&mut keys, &key("escape"), &facts), Outcome::Done, "{zone:?}");
        assert_eq!((keys.zone, keys.mode), (zone, Mode::Normal), "Esc moves nothing: {zone:?}");
        assert_eq!(take(&mut keys, &key("c"), &facts), Outcome::Do(Step::New));
        assert_eq!(take(&mut keys, &key("f"), &facts), Outcome::Do(Step::Filter(1)));
        assert_eq!(take(&mut keys, &key("F"), &facts), Outcome::Do(Step::Filter(-1)));
        assert_eq!(take(&mut keys, &key("?"), &facts), Outcome::Done);
        assert_eq!(keys.overlay, Some(Overlay::Help));
        assert_eq!(take(&mut keys, &key("j"), &facts), Outcome::Do(Step::CardBy(1)), "j scrolls the help");
        assert_eq!(take(&mut keys, &key("up"), &facts), Outcome::Do(Step::CardBy(-1)), "up scrolls it back");
        assert_eq!(take(&mut keys, &key("x"), &facts), Outcome::Done, "the help takes every other key");
        assert_eq!(keys.overlay, Some(Overlay::Help), "scrolling leaves it open");
        take(&mut keys, &key("?"), &facts);
        assert_eq!(keys.overlay, None, "? again closes it");
    }
}

#[test]
fn the_list_moves_by_j_k_g_and_shift_g_from_the_one_chosen() {
    let mut keys = nav(Zone::List);
    let chosen = facts(&LISTED, Some(&20), &MESSAGES);
    assert_eq!(take(&mut keys, &key("j"), &chosen), Outcome::Do(Step::Choose(30)));
    assert_eq!(take(&mut keys, &key("down"), &chosen), Outcome::Do(Step::Choose(30)));
    assert_eq!(take(&mut keys, &key("k"), &chosen), Outcome::Do(Step::Choose(10)));
    assert_eq!(take(&mut keys, &key("g"), &chosen), Outcome::Do(Step::Choose(10)));
    assert_eq!(take(&mut keys, &key("G"), &chosen), Outcome::Do(Step::Choose(30)));
    let last = facts(&LISTED, Some(&30), &MESSAGES);
    assert_eq!(take(&mut keys, &key("j"), &last), Outcome::Do(Step::Choose(30)), "not past the last");
}

#[test]
fn with_none_in_sight_chosen_the_list_keys_start_at_the_first() {
    let mut keys = nav(Zone::List);
    // The one chosen is not in the list now (a search, a filter): j chooses the first, not the second.
    let hidden = facts(&LISTED, Some(&99), &MESSAGES);
    assert_eq!(take(&mut keys, &key("j"), &hidden), Outcome::Do(Step::Choose(10)));
    assert_eq!(take(&mut keys, &key("G"), &hidden), Outcome::Do(Step::Choose(30)), "G at the last");
    assert_eq!(take(&mut keys, &key("enter"), &hidden), Outcome::Do(Step::Open(10)), "Enter opens the first");
    let none = facts(&LISTED, None, &MESSAGES);
    assert_eq!(take(&mut keys, &key("k"), &none), Outcome::Do(Step::Choose(10)));
    let empty = facts(&[], None, &MESSAGES);
    assert_eq!(take(&mut keys, &key("j"), &empty), Outcome::Done, "nothing to choose: taken, nothing done");
    assert_eq!(take(&mut keys, &key("enter"), &empty), Outcome::Done);
}

#[test]
fn enter_opens_the_one_chosen_and_the_source_s_keys_go_to_the_source() {
    let mut keys = nav(Zone::List);
    let chosen = facts(&LISTED, Some(&20), &MESSAGES);
    assert_eq!(take(&mut keys, &key("enter"), &chosen), Outcome::Do(Step::Open(20)));
    for own in ["e", "U", "r", "u"] {
        assert_eq!(take(&mut keys, &key(own), &chosen), Outcome::Do(Step::Source(Zone::List, key(own))), "{own}");
    }
}

#[test]
fn ctrl_d_and_u_move_the_list_by_a_page_and_the_conversation_by_half_a_page() {
    let many: Vec<i64> = (0..12).collect();
    let mut keys = nav(Zone::List);
    let at_one = facts(&many, Some(&1), &MESSAGES);
    assert_eq!(take(&mut keys, &ctrl("d"), &at_one), Outcome::Do(Step::Choose(6)));
    assert_eq!(take(&mut keys, &ctrl("u"), &at_one), Outcome::Do(Step::Choose(0)), "not before the first");
    let at_ten = facts(&many, Some(&10), &MESSAGES);
    assert_eq!(take(&mut keys, &ctrl("d"), &at_ten), Outcome::Do(Step::Choose(11)), "not past the last");
    let hidden = facts(&many, Some(&99), &MESSAGES);
    assert_eq!(take(&mut keys, &ctrl("d"), &hidden), Outcome::Do(Step::Choose(0)), "none in sight: from the first");
    keys.zone = Zone::Conversation;
    assert_eq!(take(&mut keys, &ctrl("d"), &at_one), Outcome::Do(Step::HalfPage(Direction::Forward)));
    assert_eq!(take(&mut keys, &ctrl("u"), &at_one), Outcome::Do(Step::HalfPage(Direction::Back)));
    keys.zone = Zone::Side;
    assert_eq!(take(&mut keys, &ctrl("d"), &at_one), Outcome::Done, "nothing there to page");
}

#[test]
fn the_conversation_moves_message_by_message_and_its_keys_act_on_the_one_at() {
    let facts = facts(&LISTED, Some(&20), &MESSAGES);
    let mut keys = nav(Zone::Conversation);
    assert_eq!(take(&mut keys, &key("j"), &facts), Outcome::Do(Step::Scrolled(1)));
    assert_eq!(keys.message_at, 1);
    assert_eq!(take(&mut keys, &key("y"), &facts), Outcome::Do(Step::Copy(MESSAGES[1].into())));
    assert_eq!(take(&mut keys, &key(">"), &facts), Outcome::Do(Step::Quote(MESSAGES[1].into())));
    assert_eq!(take(&mut keys, &key("o"), &facts), Outcome::Do(Step::ToggleQuoted(1)));
    assert_eq!(take(&mut keys, &key("g"), &facts), Outcome::Do(Step::Scrolled(0)));
    for own in ["r", "R", "S", "E", "D", "u"] {
        let taken = take(&mut keys, &key(own), &facts);
        assert_eq!(taken, Outcome::Do(Step::Source(Zone::Conversation, key(own))), "{own}");
    }
    let empty = super::Facts { messages: &[], ..facts };
    assert_eq!(take(&mut keys, &key("j"), &empty), Outcome::NotMine, "no conversation: not the inbox's");
}

#[test]
fn files_show_over_the_inbox_and_are_chosen_opened_saved_shown() {
    let facts = facts(&LISTED, Some(&20), &MESSAGES);
    let mut keys = nav(Zone::Conversation);
    assert_eq!(take(&mut keys, &key("t"), &facts), Outcome::Done);
    assert_eq!(keys.overlay, Some(Overlay::Files { cursor: 0 }));
    assert_eq!(take(&mut keys, &key("j"), &facts), Outcome::Do(Step::FileAt(1)));
    assert_eq!(take(&mut keys, &key("j"), &facts), Outcome::Do(Step::FileAt(1)), "two files: not past the last");
    assert_eq!(take(&mut keys, &key("enter"), &facts), Outcome::Do(Step::File(1, Use::Open)));
    assert_eq!(take(&mut keys, &key("s"), &facts), Outcome::Do(Step::File(1, Use::Save)));
    assert_eq!(take(&mut keys, &key("p"), &facts), Outcome::Do(Step::File(1, Use::Preview)));
    assert_eq!(take(&mut keys, &key("x"), &facts), Outcome::NotMine);
    keys.overlay =
        Some(Overlay::Preview { name: "plan.txt".into(), path: PathBuf::from("plan.txt"), size: None, cursor: 1 });
    take(&mut keys, &key("escape"), &facts);
    assert_eq!(keys.overlay, Some(Overlay::Files { cursor: 1 }), "Esc on a preview: back to the files");
    take(&mut keys, &key("escape"), &facts);
    assert_eq!(keys.overlay, None);
    let none = super::Facts { files: 0, ..facts };
    assert_eq!(take(&mut keys, &key("t"), &none), Outcome::Do(Step::NoFiles));
}

#[test]
fn a_confirmation_is_yes_only_on_y() {
    let facts = facts(&LISTED, Some(&20), &MESSAGES);
    let mut keys = nav(Zone::Compose);
    keys.overlay = Some(Overlay::Confirm { text: "Send?".into(), then: Then::Send });
    assert_eq!(take(&mut keys, &key("y"), &facts), Outcome::Do(Step::Confirmed(Then::Send)));
    assert_eq!(keys.overlay, None);
    keys.overlay = Some(Overlay::Confirm { text: "Send?".into(), then: Then::Send });
    assert_eq!(take(&mut keys, &key("Y"), &facts), Outcome::Do(Step::NotDone), "Y is not y");
    assert_eq!(keys.overlay, None);
}

#[test]
fn visual_selects_words_and_lines_and_copies_or_quotes_them() {
    let facts = facts(&LISTED, Some(&20), &MESSAGES);
    let mut keys = nav(Zone::Conversation);
    keys.message_at = 1;
    take(&mut keys, &key("v"), &facts);
    assert_eq!((keys.mode, keys.visual), (Mode::Visual, Some(Visual { message: 1, anchor: 0, caret: 0 })));
    take(&mut keys, &key("w"), &facts);
    take(&mut keys, &key("l"), &facts);
    assert_eq!(take(&mut keys, &key("y"), &facts), Outcome::Do(Step::Copy("Can i".into())));
    assert_eq!((keys.mode, keys.visual), (Mode::Normal, None));
    take(&mut keys, &key("V"), &facts);
    assert_eq!(
        take(&mut keys, &key(">"), &facts),
        Outcome::Do(Step::Quote("Can it be Thursday?".into())),
        "V: the line"
    );
    take(&mut keys, &key("v"), &facts);
    take(&mut keys, &key("escape"), &facts);
    assert_eq!((keys.mode, keys.visual), (Mode::Normal, None));
}

#[test]
fn slash_searches_until_enter_or_esc_and_esc_in_normal_clears_it_first() {
    let facts = facts(&LISTED, Some(&20), &MESSAGES);
    let mut keys = nav(Zone::Conversation);
    take(&mut keys, &key("/"), &facts);
    assert!(keys.typing_search() && keys.zone == Zone::List);
    assert_eq!(take(&mut keys, &key("a"), &facts), Outcome::NotMine, "typed: the input method's");
    keys.searching = Some("rel".into());
    assert_eq!(take(&mut keys, &key("backspace"), &facts), Outcome::Do(Step::Searched));
    assert_eq!(keys.searching.as_deref(), Some("re"));
    assert_eq!(take(&mut keys, &key("enter"), &facts), Outcome::Do(Step::Searched));
    assert!(!keys.typing_search() && keys.searching.is_some(), "Enter: the search stays, keys are commands again");
    assert_eq!(take(&mut keys, &key("escape"), &facts), Outcome::Do(Step::Searched), "Esc clears the search first");
    assert_eq!(keys.searching, None);
    assert_eq!(take(&mut keys, &key("escape"), &facts), Outcome::Done, "then nothing: Esc never leaves");
    take(&mut keys, &key("/"), &facts);
    take(&mut keys, &key("escape"), &facts);
    assert_eq!((keys.mode, keys.searching.clone()), (Mode::Normal, None), "Esc while typing: no search");
}

#[test]
fn writing_begins_with_enter_or_i_in_4_and_its_keys_go_to_the_writing() {
    let facts = facts(&LISTED, Some(&20), &MESSAGES);
    let mut keys = nav(Zone::Compose);
    assert_eq!(take(&mut keys, &key("i"), &facts), Outcome::Do(Step::Write));
    assert_eq!(keys.mode, Mode::Insert);
    assert_eq!(take(&mut keys, &key("tab"), &facts), Outcome::Do(Step::Compose(key("tab"))));
    keys.mode = Mode::Normal;
    assert_eq!(take(&mut keys, &key("enter"), &facts), Outcome::Do(Step::Write));
    keys.mode = Mode::Normal;
    assert_eq!(take(&mut keys, &key("x"), &facts), Outcome::NotMine);
}

#[test]
fn the_side_moves_within_its_entries_and_enter_shows_one() {
    let mut keys = nav(Zone::Side);
    let three = facts(&LISTED, None, &MESSAGES);
    take(&mut keys, &key("j"), &three);
    take(&mut keys, &key("j"), &three);
    take(&mut keys, &key("j"), &three);
    assert_eq!(keys.side_cursor, 2, "not past the last");
    assert_eq!(take(&mut keys, &key("enter"), &three), Outcome::Do(Step::SideEnter(2)));
    assert_eq!(keys.zone, Zone::List, "Enter: to the list");
    keys.zone = Zone::Side;
    assert_eq!(take(&mut keys, &key("a"), &three), Outcome::Do(Step::Source(Zone::Side, key("a"))));
    // One mailbox: its All is not there, so the keys are never on it.
    let one = Facts { side: Side { count: 2, first: 1, shown: 1, shape: Shape::Column }, ..three };
    keys.side_cursor = 0;
    assert_eq!(keys.side_at(one.side), 1);
    take(&mut keys, &key("k"), &one);
    assert_eq!(keys.side_at(one.side), 1);
    // An entry gone (a mailbox removed): the cursor is on the last there is.
    keys.side_cursor = 7;
    assert_eq!(keys.side_at(three.side), 2);
}

/// Three views in a row, the second shown.
fn row(shown: usize) -> Side {
    Side { count: 3, first: 0, shown, shape: Shape::Row }
}

#[test]
fn along_a_row_h_and_l_show_the_entry_beside_at_once_and_j_goes_down() {
    let mut keys = nav(Zone::Side);
    let at = |shown| Facts { side: row(shown), ..facts(&LISTED, None, &MESSAGES) };
    assert_eq!(take(&mut keys, &key("l"), &at(1)), Outcome::Do(Step::SideEnter(2)));
    assert_eq!(take(&mut keys, &key("right"), &at(1)), Outcome::Do(Step::SideEnter(2)), "the arrow too");
    assert_eq!(take(&mut keys, &key("h"), &at(1)), Outcome::Do(Step::SideEnter(0)));
    assert_eq!(take(&mut keys, &key("left"), &at(1)), Outcome::Do(Step::SideEnter(0)));
    assert_eq!(take(&mut keys, &key("l"), &at(2)), Outcome::Done, "not past the last, not round");
    assert_eq!(take(&mut keys, &key("h"), &at(0)), Outcome::Done, "not before the first");
    assert_eq!(take(&mut keys, &key("G"), &at(0)), Outcome::Do(Step::SideEnter(2)));
    assert_eq!(take(&mut keys, &key("g"), &at(2)), Outcome::Do(Step::SideEnter(0)));
    assert_eq!(keys.zone, Zone::Side, "showing another, the keys stay on the row");
    assert_eq!(keys.side_at(row(1)), 1, "along a row the keys are on the one shown");
    assert_eq!(take(&mut keys, &key("k"), &at(1)), Outcome::Done, "up: nowhere");
    assert_eq!(keys.zone, Zone::Side);
    assert_eq!(take(&mut keys, &key("j"), &at(1)), Outcome::Done);
    assert_eq!(keys.zone, Zone::List, "j: down to the list");
    keys.zone = Zone::Side;
    assert_eq!(take(&mut keys, &key("enter"), &at(1)), Outcome::Done);
    assert_eq!(keys.zone, Zone::List, "Enter: the list too, the view already shown");
    keys.zone = Zone::Side;
    assert_eq!(take(&mut keys, &key("c"), &at(1)), Outcome::Do(Step::New), "the others as anywhere");
    assert_eq!(take(&mut keys, &key("a"), &at(1)), Outcome::Do(Step::Source(Zone::Side, key("a"))));
}

#[test]
fn brackets_turn_the_side_wherever_the_keys_are() {
    let mut keys = nav(Zone::List);
    let at = |shown| Facts { side: row(shown), ..facts(&LISTED, Some(&20), &MESSAGES) };
    assert_eq!(take(&mut keys, &key("]"), &at(1)), Outcome::Do(Step::SideEnter(2)));
    assert_eq!(take(&mut keys, &key("]"), &at(2)), Outcome::Do(Step::SideEnter(0)), "round, as f");
    assert_eq!(take(&mut keys, &key("["), &at(0)), Outcome::Do(Step::SideEnter(2)), "round back");
    assert_eq!(keys.zone, Zone::List, "the list stays where the keys are");
    keys.zone = Zone::Conversation;
    assert_eq!(take(&mut keys, &key("["), &at(1)), Outcome::Do(Step::SideEnter(0)));
    assert_eq!(keys.zone, Zone::List, "the conversation goes with the view: to the list");
    keys.zone = Zone::Side;
    assert_eq!(take(&mut keys, &key("]"), &at(1)), Outcome::Do(Step::SideEnter(2)));
    assert_eq!(keys.zone, Zone::Side);
    let one = Facts { side: Side { count: 1, first: 0, shown: 0, shape: Shape::Row }, ..at(0) };
    assert_eq!(take(&mut keys, &key("]"), &one), Outcome::Done, "one view: nothing read again");
    // The mail's mailboxes, a column: All is not there with one mailbox, so there is no other.
    let mailbox = Facts { side: Side { count: 2, first: 1, shown: 1, shape: Shape::Column }, ..at(0) };
    assert_eq!(take(&mut keys, &key("]"), &mailbox), Outcome::Done);
    let mail = Facts { side: Side { count: 3, first: 0, shown: 0, shape: Shape::Column }, ..at(0) };
    assert_eq!(take(&mut keys, &key("]"), &mail), Outcome::Do(Step::SideEnter(1)), "from All to the first mailbox");
    keys.mode = Mode::Insert;
    keys.zone = Zone::Compose;
    assert_eq!(take(&mut keys, &key("]"), &mail), Outcome::Do(Step::Compose(key("]"))), "written, when writing");
}

#[test]
fn zones_turn_round_and_a_selection_is_bytes_of_its_text() {
    assert_eq!(Zone::Compose.turned(1, Zones::Four), Zone::Side);
    assert_eq!(Zone::Side.turned(-1, Zones::Four), Zone::Compose);
    assert_eq!(Zone::List.number(), 2);
    let text = "周四 10 点";
    let visual = Visual { message: 0, anchor: 3, caret: 0 };
    assert_eq!(&text[visual.bytes(text)], "周四 1");
    let chars: Vec<char> = "可以，周四\nok then".chars().collect();
    assert_eq!(line_step(&chars, 1, Direction::Forward), 7, "a line down, the same column");
    assert_eq!(line_step(&chars, 7, Direction::Back), 1);
    let words: Vec<char> = "hello big world".chars().collect();
    assert_eq!(word_step(&words, 0, Direction::Forward), 5);
    assert_eq!(word_step(&words, 6, Direction::Back), 5);
}

#[test]
fn half_a_page_down_and_up_stays_within_the_conversation() {
    assert!((half_page(0., 600., 2000., Direction::Forward) + 300.).abs() < 0.01, "down half a page");
    assert!((half_page(-300., 600., 2000., Direction::Back)).abs() < 0.01, "and up again");
    assert!((half_page(-1900., 600., 2000., Direction::Forward) + 2000.).abs() < 0.01, "never past the end");
    assert!((half_page(-100., 600., 2000., Direction::Back)).abs() < 0.01, "never above the top");
    assert!((half_page(0., 600., 0., Direction::Forward)).abs() < 0.01, "nothing to scroll: stays");
}

#[test]
fn degenerate_facts_change_nothing_they_should_not() {
    // One entry at the side, an empty message, a list of none, no files.
    let empty_text = [""];
    let none: [i64; 0] = [];
    let facts = Facts {
        side: Side { count: 1, first: 0, shown: 0, shape: Shape::Column },
        listed: &none,
        chosen: None,
        messages: &empty_text,
        files: 0,
        zones: Zones::Four,
    };
    let mut keys = nav(Zone::Side);
    take(&mut keys, &key("j"), &facts);
    take(&mut keys, &key("G"), &facts);
    assert_eq!(keys.side_at(facts.side), 0, "one entry: the keys stay on it");
    keys.zone = Zone::List;
    assert_eq!(take(&mut keys, &ctrl("d"), &facts), Outcome::Done, "an empty list: nothing chosen");
    keys.zone = Zone::Conversation;
    take(&mut keys, &key("V"), &facts);
    assert_eq!(keys.visual, Some(Visual { message: 0, anchor: 0, caret: 0 }), "V on an empty message");
    take(&mut keys, &key("l"), &facts);
    take(&mut keys, &key("w"), &facts);
    take(&mut keys, &key("j"), &facts);
    assert_eq!(take(&mut keys, &key("y"), &facts), Outcome::Do(Step::Copy(String::new())), "nothing to copy, no panic");
    keys.overlay = Some(Overlay::Files { cursor: 0 });
    assert_eq!(take(&mut keys, &key("j"), &facts), Outcome::Do(Step::FileAt(0)), "no files: the cursor stays at 0");
    // The message the keys were on is gone (a shorter conversation now): visual reads nothing, no panic.
    keys.overlay = None;
    keys.visual = Some(Visual { message: 5, anchor: 0, caret: 0 });
    keys.mode = Mode::Visual;
    assert_eq!(take(&mut keys, &key("y"), &facts), Outcome::NotMine);
}

#[test]
fn a_view_that_takes_nothing_written_has_no_fourth_zone() {
    let three = Facts { zones: Zones::Three, ..facts(&LISTED, Some(&20), &MESSAGES) };
    let mut keys = nav(Zone::Conversation);
    assert_eq!(take(&mut keys, &key("4"), &three), Outcome::Done);
    assert_eq!(keys.zone, Zone::Conversation, "4 goes nowhere");
    take(&mut keys, &key("tab"), &three);
    assert_eq!(keys.zone, Zone::Side, "Tab turns round the three");
    take(&mut keys, &shift_tab(), &three);
    assert_eq!(keys.zone, Zone::Conversation, "and back, past no [4]");
    assert_eq!(Zone::Conversation.turned(1, Zones::Three), Zone::Side);
    assert_eq!(Zone::Side.turned(-1, Zones::Three), Zone::Conversation);
    // On [4] when it went (the plugin's manifest changed): the keys are on the conversation.
    let mut writing = nav(Zone::Compose);
    writing.mode = Mode::Insert;
    take(&mut writing, &key("j"), &three);
    assert_eq!((writing.zone, writing.mode), (Zone::Conversation, Mode::Normal));
    // With the four, as before.
    let four = facts(&LISTED, Some(&20), &MESSAGES);
    let mut keys = nav(Zone::List);
    take(&mut keys, &key("4"), &four);
    assert_eq!(keys.zone, Zone::Compose);
}
