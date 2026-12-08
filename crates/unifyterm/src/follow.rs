//! A list that keeps the row its cursor is on in sight. The keys move the cursor; the list scrolls
//! as little as it takes to show the row the cursor came to, as the mail's list does. The wheel
//! still scrolls the list freely: it scrolls back only when the cursor moves again, or when the
//! list gets higher or lower (the window resized), so that a smaller window does not hide the row.
//!
//! The row the cursor is on carries a [`Follow::mark`]. Where the mark is drawn is where the row
//! is, wherever it is in the list (a row of a section, a field in a box, a block in a grid of
//! hours); the list scrolls by what it takes and is drawn again on the next frame.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{Bounds, IntoElement, Pixels, ScrollHandle, Styled, canvas, px};

/// What the list shows of the row the cursor is on: the first row shows the list from its top,
/// with what is above the row (a heading, a form's title); another row shows itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reach {
    Top,
    Row,
}

impl Reach {
    /// For the row `at`, counted from 0.
    pub(crate) fn of(at: usize) -> Self {
        if at == 0 { Self::Top } else { Self::Row }
    }
}

/// A list's scroll, the row its cursor was on last (`K` says which row it is), whether that row is
/// still to be brought into sight, and how high the list was when the row was last drawn.
#[derive(Debug)]
pub(crate) struct Follow<K> {
    scroll: ScrollHandle,
    chosen: Option<K>,
    due: Rc<Cell<bool>>,
    high: Rc<Cell<Pixels>>,
}

impl<K> Default for Follow<K> {
    fn default() -> Self {
        Self {
            scroll: ScrollHandle::new(),
            chosen: None,
            due: Rc::new(Cell::new(false)),
            high: Rc::new(Cell::new(px(0.))),
        }
    }
}

impl<K: PartialEq> Follow<K> {
    /// The list's scroll: the list tracks it (`track_scroll`).
    pub(crate) fn scroll(&self) -> &ScrollHandle {
        &self.scroll
    }

    /// The cursor is on the row `chosen` now: another row than before is brought into sight
    /// where it is next drawn. The same row again changes nothing, so that the wheel's scroll
    /// stays while the list is drawn anew (a plugin's answer, a new snapshot).
    pub(crate) fn choose(&mut self, chosen: K) {
        if self.chosen.as_ref() != Some(&chosen) {
            self.chosen = Some(chosen);
            self.due.set(true);
        }
    }

    /// The list is gone (a form closed): the next one starts at its top, nothing chosen.
    pub(crate) fn forget(&mut self) {
        if self.chosen.take().is_some() {
            self.scroll.set_offset(gpui::Point::default());
            self.due.set(false);
        }
    }

    /// Whether a row is still to be brought into sight.
    #[cfg(test)]
    fn is_due(&self) -> bool {
        self.due.get()
    }

    /// Put in the row the cursor is on, as a child: it takes the row's place and is not seen.
    /// When the row is due, or the list is higher or lower than when the row was last drawn, the
    /// list scrolls by what it takes to show it (`reach`), and is drawn again.
    pub(crate) fn mark(&self, reach: Reach) -> impl IntoElement {
        let (scroll, due, high) = (self.scroll.clone(), Rc::clone(&self.due), Rc::clone(&self.high));
        canvas(
            move |row: Bounds<Pixels>, window, _| {
                let list = scroll.bounds();
                if !shows_now(&due, &high, list.size.height) {
                    return;
                }
                let mut offset = scroll.offset();
                let by = scrolled_by(
                    reach,
                    f32::from(offset.y),
                    (f32::from(list.top()), f32::from(list.bottom())),
                    (f32::from(row.top()), f32::from(row.bottom())),
                );
                if by != 0. {
                    offset.y += px(by);
                    scroll.set_offset(offset);
                    // Drawn again on the next frame: a refresh asked while drawing is let go.
                    window.request_animation_frame();
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }
}

/// Whether the row is brought into sight now: it is `due`, or the list's height `now` is not the
/// one kept in `high` when the row was last drawn. Either way it is due no more, and `now` is kept.
fn shows_now(due: &Cell<bool>, high: &Cell<Pixels>, now: Pixels) -> bool {
    let was_due = due.replace(false);
    let before = high.replace(now);
    was_due || before != now
}

/// How far a list scrolled `offset` (0 at its top, less further down) scrolls down to show what
/// `reach` says of a row `row` on it: its top, or the row.
fn scrolled_by(reach: Reach, offset: f32, list: (f32, f32), row: (f32, f32)) -> f32 {
    match reach {
        Reach::Top => -offset,
        Reach::Row => into_sight(list, row),
    }
}

/// How far a list `list` (its top and bottom on the screen) scrolls down so that a row `row` on
/// it shows: none when it shows, as little as it takes when it does not. A row higher than the
/// list shows its top.
fn into_sight(list: (f32, f32), row: (f32, f32)) -> f32 {
    let ((top, bottom), (row_top, row_bottom)) = (list, row);
    if row_top < top {
        top - row_top
    } else if row_bottom > bottom {
        (bottom - row_bottom).max(top - row_top)
    } else {
        0.
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_in_sight_moves_nothing_and_one_out_of_it_as_little_as_it_takes() {
        let list = (100., 400.);
        assert_eq!(into_sight(list, (150., 180.)), 0., "a row in sight");
        assert_eq!(into_sight(list, (100., 400.)), 0., "a row as high as the list, in it");
        assert_eq!(into_sight(list, (60., 90.)), 40., "a row above: its top at the list's top");
        assert_eq!(into_sight(list, (90., 120.)), 10., "a row half above");
        assert_eq!(into_sight(list, (420., 450.)), -50., "a row below: its bottom at the list's bottom");
        assert_eq!(into_sight(list, (390., 410.)), -10., "a row half below");
        assert_eq!(into_sight(list, (500., 900.)), -400., "a row higher than the list, below: its top");
        assert_eq!(into_sight(list, (0., 600.)), 100., "a row higher than the list, above: its top");
    }

    #[test]
    fn the_first_row_shows_the_list_from_its_top_and_another_only_itself() {
        let list = (100., 400.);
        assert_eq!(Reach::of(0), Reach::Top, "the first row");
        assert_eq!(Reach::of(1), Reach::Row, "another");
        assert_eq!(scrolled_by(Reach::Top, -250., list, (110., 140.)), 250., "back to the top, the heading above too");
        assert_eq!(scrolled_by(Reach::Top, 0., list, (110., 140.)), 0., "at the top already");
        assert_eq!(scrolled_by(Reach::Row, -250., list, (110., 140.)), 0., "a row in sight stays");
        assert_eq!(scrolled_by(Reach::Row, -250., list, (60., 90.)), 40., "a row above");
    }

    #[test]
    fn a_row_is_shown_again_when_the_list_gets_higher_or_lower() {
        let (due, high) = (Cell::new(true), Cell::new(px(300.)));
        assert!(shows_now(&due, &high, px(300.)), "due");
        assert!(!shows_now(&due, &high, px(300.)), "nothing changed: the wheel's scroll stays");
        assert!(shows_now(&due, &high, px(200.)), "the window lower");
        assert!(!shows_now(&due, &high, px(200.)), "and then as it is");
        assert!(shows_now(&due, &high, px(400.)), "the window higher");
    }

    #[test]
    fn only_another_row_is_brought_into_sight() {
        let mut follow = Follow::<usize>::default();
        assert!(!follow.is_due(), "nothing chosen yet");
        follow.choose(0);
        assert!(follow.is_due(), "the first row chosen");
        follow.due.set(false);
        follow.choose(0);
        assert!(!follow.is_due(), "the same row again: the wheel's scroll stays");
        follow.choose(7);
        assert!(follow.is_due(), "another row");
        follow.scroll.set_offset(gpui::point(px(0.), px(-120.)));
        follow.forget();
        assert_eq!((follow.is_due(), follow.scroll.offset().y), (false, px(0.)), "a list gone: the next at its top");
        follow.choose(7);
        assert!(follow.is_due(), "the same row in a list opened anew");
    }
}
