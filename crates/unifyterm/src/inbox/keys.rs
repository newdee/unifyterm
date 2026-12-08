//! An inbox by keys, as keepane's dashboard: four zones ([1] the side: mailboxes, a plugin's views
//! and filters; [2] the list; [3] the conversation; [4] what is being written), taken with 1 to 4,
//! Tab, h and l. NORMAL takes keys as commands; INSERT, only where text is typed (what is being
//! written, the search); VISUAL selects words of a message to copy or quote.
//!
//! The keys are taken here and nothing else is done: [`take`] changes where the keys are ([`Nav`])
//! and says what is to be done ([`Step`]). The view that owns the inbox does it (it has the data,
//! the scroll and the clipboard), and a key that is the source's own (the mail's `e` archives, a
//! plugin's actions have keys of their own) comes to it as [`Step::Source`].

use std::path::PathBuf;

/// How many items Ctrl+d and Ctrl+u move by in the list (in a conversation: half a page).
pub(crate) const PAGE: usize = 5;

/// A key, as the inbox reads it: its name (`j`, `enter`, `down`), what it types when no Ctrl, Cmd
/// or Alt is held, and whether Ctrl (or Cmd) or Shift is held.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Key {
    pub(crate) name: String,
    pub(crate) typed: Option<char>,
    pub(crate) ctrl: bool,
    pub(crate) shift: bool,
}

impl Key {
    /// GPUI's key, as the inbox reads it.
    pub(crate) fn of(keys: &gpui::Keystroke) -> Self {
        let held = keys.modifiers.control || keys.modifiers.platform || keys.modifiers.alt;
        let typed = keys.key_char.as_deref().filter(|_| !held).and_then(|text| {
            let mut chars = text.chars();
            let first = chars.next()?;
            chars.next().is_none().then_some(first)
        });
        Self {
            name: keys.key.clone(),
            typed,
            ctrl: keys.modifiers.control || keys.modifiers.platform,
            shift: keys.modifiers.shift,
        }
    }

    fn is(&self, name: &str) -> bool {
        self.name == name
    }
}

/// Whether the key types text, its text then coming as text through the input handler (only when
/// the key is let go: a key taken stops the system making its text; on Windows no character
/// message comes at all): a key with characters and no Ctrl, Alt or Cmd held, or Space, which is a
/// named key on Windows with no character in the key itself.
pub(crate) fn types_text(keys: &gpui::Keystroke) -> bool {
    let held = keys.modifiers.control || keys.modifiers.alt || keys.modifiers.platform;
    let characters =
        keys.key_char.as_deref().is_some_and(|text| !text.is_empty() && !text.chars().any(char::is_control));
    !held && (keys.key == "space" || characters)
}

/// The zones, in the order 1 to 4.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Zone {
    Side,
    List,
    Conversation,
    Compose,
}

impl Zone {
    pub(crate) const ALL: [Self; 4] = [Self::Side, Self::List, Self::Conversation, Self::Compose];

    pub(crate) fn number(self) -> usize {
        Self::ALL.iter().position(|zone| *zone == self).unwrap_or(0) + 1
    }

    /// The zone `by` from this one, round, among the zones there are.
    pub(crate) fn turned(self, by: isize, zones: Zones) -> Self {
        let there = zones.all();
        let at = there.iter().position(|zone| *zone == self).unwrap_or(0);
        there[(at.cast_signed() + by).rem_euclid(there.len().cast_signed()).cast_unsigned()]
    }
}

/// Which zones there are: the mail, and a view that takes something written, have all four; a view
/// that takes nothing written (a feed's articles) has no [4], and its conversation the whole height.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Zones {
    Four,
    Three,
}

impl Zones {
    pub(crate) fn all(self) -> &'static [Zone] {
        match self {
            Self::Four => &Zone::ALL,
            Self::Three => &[Zone::Side, Zone::List, Zone::Conversation],
        }
    }
}

/// How keys are taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Mode {
    #[default]
    Normal,
    Insert,
    Visual,
}

/// Which way a key goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Direction {
    Forward,
    Back,
}

/// Words of a message selected in VISUAL: character positions in its text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Visual {
    pub(crate) message: usize,
    pub(crate) anchor: usize,
    pub(crate) caret: usize,
}

impl Visual {
    /// The selection as a byte range of `text`.
    pub(crate) fn bytes(self, text: &str) -> std::ops::Range<usize> {
        let (low, high) = (self.anchor.min(self.caret), self.anchor.max(self.caret));
        let at = |chars: usize| text.char_indices().nth(chars).map_or(text.len(), |(byte, _)| byte);
        at(low)..at(high + 1)
    }
}

/// What is over the inbox. `P`: what a confirmation does on `y` (the source's own).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Overlay<P> {
    Help,
    Files {
        cursor: usize,
    },
    /// A file shown; `size` is a picture's, in pixels, read when it opened.
    Preview {
        name: String,
        path: PathBuf,
        size: Option<(u32, u32)>,
        cursor: usize,
    },
    Confirm {
        text: String,
        then: P,
    },
}

/// What is done with a message's file once it is on this machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Use {
    Open,
    Save,
    Preview,
}

/// Where the keys are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Nav<P> {
    pub(crate) zone: Zone,
    pub(crate) mode: Mode,
    /// The message of the conversation the keys of [3] are on.
    pub(crate) message_at: usize,
    /// What of the side the keys of [1] are on (see [`Nav::side_at`]).
    pub(crate) side_cursor: usize,
    pub(crate) visual: Option<Visual>,
    pub(crate) overlay: Option<Overlay<P>>,
    /// What the search has, while there is one.
    pub(crate) searching: Option<String>,
}

impl<P> Default for Nav<P> {
    fn default() -> Self {
        Self {
            zone: Zone::List,
            mode: Mode::Normal,
            message_at: 0,
            side_cursor: 0,
            visual: None,
            overlay: None,
            searching: None,
        }
    }
}

/// The side's entries: how many, the first the keys may be on (the mail's All is not there with
/// one mailbox), the one shown now, and which way they are laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Side {
    pub(crate) count: usize,
    pub(crate) first: usize,
    pub(crate) shown: usize,
    pub(crate) shape: Shape,
}

/// Which way the side's entries are laid out: the keys of [1] go the same way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shape {
    /// Down a column (the mail's mailboxes): `j` and `k` go through them, Enter shows one.
    Column,
    /// Along a row (a plugin's views): `h` and `l` show the one beside, `j` goes down to the list.
    Row,
}

impl Side {
    /// The place of the last entry the keys may be on.
    fn last(self) -> usize {
        self.count.saturating_sub(1).max(self.first)
    }

    /// The entry `by` from the one shown, round from the last to the first (`[` and `]`, as `f`
    /// turns the filters).
    fn turned(self, by: isize) -> usize {
        let places = (self.last() + 1 - self.first).cast_signed();
        let from = (self.shown.clamp(self.first, self.last()) - self.first).cast_signed();
        self.first + (from + by).rem_euclid(places.max(1)).cast_unsigned()
    }
}

impl<P> Nav<P> {
    /// The entry of the side the keys of [1] are on: never before its first, never past its last
    /// (one may have gone). Along a row it is the one shown: moving there shows another.
    pub(crate) fn side_at(&self, side: Side) -> usize {
        let at = if side.shape == Shape::Row { side.shown } else { self.side_cursor };
        at.clamp(side.first, side.last())
    }

    /// Whether typing goes into the search: `/` was pressed, and Enter or Esc not yet.
    pub(crate) fn typing_search(&self) -> bool {
        self.mode == Mode::Insert && self.zone == Zone::List && self.searching.is_some()
    }
}

/// What the inbox shows now, as the keys need it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Facts<'a, Id> {
    pub(crate) side: Side,
    /// The items of the list in sight, in order.
    pub(crate) listed: &'a [Id],
    /// The item chosen, shown or not.
    pub(crate) chosen: Option<&'a Id>,
    /// The texts of the conversation's messages, in order; none with no conversation.
    pub(crate) messages: &'a [&'a str],
    /// How many files the message the keys of [3] are on has.
    pub(crate) files: usize,
    pub(crate) zones: Zones,
}

impl<Id: PartialEq> Facts<'_, Id> {
    /// Where the item chosen is in the list in sight: a search or a filter may show others, and no
    /// key acts on an item that is not in sight.
    pub(crate) fn chosen_at(&self) -> Option<usize> {
        self.chosen.and_then(|chosen| self.listed.iter().position(|one| one == chosen))
    }
}

/// What a key comes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Outcome<Id, P> {
    /// Not the inbox's: typed where text is typed, or the window's.
    NotMine,
    /// Taken: where the keys are changed, if anything.
    Done,
    /// Taken, and this is to be done.
    Do(Step<Id, P>),
}

/// What the owner of the inbox does for a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Step<Id, P> {
    /// Back to the terminal.
    Leave,
    /// The search changed, or ended: the list is read again.
    Searched,
    /// This item is chosen (it shows in the conversation).
    Choose(Id),
    /// Enter in the list: this item is chosen, and the keys go to its last message.
    Open(Id),
    /// The keys are on this message now: the conversation follows.
    Scrolled(usize),
    /// Half a page of the conversation, as in vim.
    HalfPage(Direction),
    /// The next filter (1) or the one before (-1).
    Filter(isize),
    /// A new message is written (`c`).
    New,
    /// Enter or `i` in [4]: writing (an answer, when nothing is begun yet).
    Write,
    Copy(String),
    Quote(String),
    /// The quoted part of this message shows, or no longer does.
    ToggleQuoted(usize),
    /// `t` on a message with no files.
    NoFiles,
    /// The file of the message at the cursor, chosen in the files.
    File(usize, Use),
    /// The keys are on this file now: the card follows.
    FileAt(usize),
    /// The keys' card scrolled by lines: down (more than 0) or up.
    CardBy(i32),
    /// `y` on a confirmation.
    Confirmed(P),
    /// Any other key on a confirmation.
    NotDone,
    /// Enter on the side's entry at.
    SideEnter(usize),
    /// A key of the source's own, in this zone.
    Source(Zone, Key),
    /// A key while writing.
    Compose(Key),
}

/// `j` `k` `g` `G` and the arrows: the new position in a list of `count`.
pub(crate) fn moved(key: &Key, at: usize, count: usize) -> Option<usize> {
    let last = count.saturating_sub(1);
    match (key.name.as_str(), key.typed) {
        ("down", _) | (_, Some('j')) => Some((at + 1).min(last)),
        ("up", _) | (_, Some('k')) => Some(at.saturating_sub(1)),
        ("home", _) | (_, Some('g')) => Some(0),
        ("end", _) | (_, Some('G')) => Some(last),
        _ => None,
    }
}

/// Takes `key`: where the keys are changes in `nav`, and what is to be done is said.
pub(crate) fn take<Id: Clone + PartialEq, P: Clone>(
    nav: &mut Nav<P>,
    key: &Key,
    facts: &Facts<'_, Id>,
) -> Outcome<Id, P> {
    // The zone the keys were on went (the view takes nothing written now): the conversation.
    if !facts.zones.all().contains(&nav.zone) {
        nav.zone = Zone::Conversation;
        nav.mode = Mode::Normal;
    }
    if nav.overlay.is_some() {
        return overlay_key(nav, key, facts);
    }
    match nav.mode {
        Mode::Insert => insert_key(nav, key),
        Mode::Visual => visual_key(nav, key, facts),
        Mode::Normal => normal_key(nav, key, facts),
    }
}

fn normal_key<Id: Clone + PartialEq, P: Clone>(nav: &mut Nav<P>, key: &Key, facts: &Facts<'_, Id>) -> Outcome<Id, P> {
    if key.ctrl && (key.is("d") || key.is("u")) {
        return page(nav, if key.is("d") { Direction::Forward } else { Direction::Back }, facts);
    }
    if nav.zone == Zone::Side
        && facts.side.shape == Shape::Row
        && let Some(outcome) = row_key(nav, key, facts.side)
    {
        return outcome;
    }
    match (key.name.as_str(), key.typed) {
        // The next entry of the side shown, or the one before, wherever the keys are (a
        // conversation of the one before goes with it).
        (_, Some(turn @ ('[' | ']'))) => {
            let at = facts.side.turned(if turn == ']' { 1 } else { -1 });
            nav.side_cursor = at;
            // One entry only: it stays shown, nothing is read again.
            if at == facts.side.shown {
                return Outcome::Done;
            }
            if matches!(nav.zone, Zone::Conversation | Zone::Compose) {
                nav.zone = Zone::List;
            }
            return Outcome::Do(Step::SideEnter(at));
        }
        ("tab", _) => nav.zone = nav.zone.turned(if key.shift { -1 } else { 1 }, facts.zones),
        // Esc takes the search away; else nothing: the keys are in NORMAL already, and Esc never
        // leaves (pressed out of habit, after writing or selecting, it would). `q` is the terminal.
        ("escape", _) if nav.searching.is_some() => {
            nav.searching = None;
            return Outcome::Do(Step::Searched);
        }
        ("escape", _) => return Outcome::Done,
        (_, Some('q')) => return Outcome::Do(Step::Leave),
        // A zone by its number; 4 where there is no [4] goes nowhere.
        (_, Some(digit @ '1'..='4')) => {
            let zone = Zone::ALL[usize::from(u8::try_from(digit).unwrap_or(b'1') - b'1')];
            if facts.zones.all().contains(&zone) {
                nav.zone = zone;
            }
        }
        // Left: to the list. On the list nothing is to its left, and `h` goes on to the list's
        // keys, where a plugin's action on it runs (`unifyterm_plugin::keys`, 0.36).
        (_, Some('h')) if nav.zone != Zone::List => {
            nav.zone = if nav.zone == Zone::Side { Zone::Side } else { Zone::List };
        }
        (_, Some('l')) => {
            if matches!(nav.zone, Zone::Side | Zone::List) {
                nav.zone = Zone::Conversation;
            }
        }
        (_, Some('?')) => nav.overlay = Some(Overlay::Help),
        (_, Some('/')) => {
            nav.searching = Some(String::new());
            nav.mode = Mode::Insert;
            nav.zone = Zone::List;
        }
        (_, Some('c')) => return Outcome::Do(Step::New),
        (_, Some(f @ ('f' | 'F'))) => return Outcome::Do(Step::Filter(if f == 'f' { 1 } else { -1 })),
        _ => return zone_key(nav, key, facts),
    }
    Outcome::Done
}

/// A key in [1] when its entries are a row: `h` `l` (and the arrows) show the one beside, `g` `G`
/// the first and the last, at once; `j` and Enter go down to the list; `k` goes nowhere. Others
/// are as anywhere.
fn row_key<Id, P>(nav: &mut Nav<P>, key: &Key, side: Side) -> Option<Outcome<Id, P>> {
    let shown = side.shown.clamp(side.first, side.last());
    let at = match (key.name.as_str(), key.typed) {
        ("left", _) | (_, Some('h')) => shown.saturating_sub(1).max(side.first),
        ("right", _) | (_, Some('l')) => (shown + 1).min(side.last()),
        ("home", _) | (_, Some('g')) => side.first,
        ("end", _) | (_, Some('G')) => side.last(),
        ("down" | "enter", _) | (_, Some('j')) => {
            nav.zone = Zone::List;
            return Some(Outcome::Done);
        }
        ("up", _) | (_, Some('k')) => return Some(Outcome::Done),
        _ => return None,
    };
    nav.side_cursor = at;
    Some(if at == shown { Outcome::Done } else { Outcome::Do(Step::SideEnter(at)) })
}

fn zone_key<Id: Clone + PartialEq, P: Clone>(nav: &mut Nav<P>, key: &Key, facts: &Facts<'_, Id>) -> Outcome<Id, P> {
    match nav.zone {
        Zone::Side => {
            if let Some(at) = moved(key, nav.side_at(facts.side), facts.side.count) {
                nav.side_cursor = at;
                return Outcome::Done;
            }
            if key.is("enter") {
                nav.zone = Zone::List;
                return Outcome::Do(Step::SideEnter(nav.side_at(facts.side)));
            }
            Outcome::Do(Step::Source(Zone::Side, key.clone()))
        }
        Zone::List => list_key(key, facts),
        Zone::Conversation => conversation_key(nav, key, facts),
        Zone::Compose => {
            if key.is("enter") || key.typed == Some('i') {
                nav.mode = Mode::Insert;
                return Outcome::Do(Step::Write);
            }
            Outcome::NotMine
        }
    }
}

fn list_key<Id: Clone + PartialEq, P>(key: &Key, facts: &Facts<'_, Id>) -> Outcome<Id, P> {
    let listed = facts.listed;
    let next = match facts.chosen_at() {
        Some(at) => moved(key, at, listed.len()),
        // None in sight: the keys start at the first (G at the last).
        None => moved(key, 0, listed.len()).map(|_| match (key.name.as_str(), key.typed) {
            ("end", _) | (_, Some('G')) => listed.len().saturating_sub(1),
            _ => 0,
        }),
    };
    if let Some(next) = next {
        return listed.get(next).map_or(Outcome::Done, |id| Outcome::Do(Step::Choose(id.clone())));
    }
    if key.is("enter") {
        let current = facts.chosen_at().and_then(|at| listed.get(at));
        return current.or_else(|| listed.first()).map_or(Outcome::Done, |id| Outcome::Do(Step::Open(id.clone())));
    }
    Outcome::Do(Step::Source(Zone::List, key.clone()))
}

fn conversation_key<Id, P: Clone>(nav: &mut Nav<P>, key: &Key, facts: &Facts<'_, Id>) -> Outcome<Id, P> {
    if facts.messages.is_empty() {
        return Outcome::NotMine;
    }
    if let Some(at) = moved(key, nav.message_at, facts.messages.len()) {
        nav.message_at = at;
        return Outcome::Do(Step::Scrolled(at));
    }
    let Some(text) = facts.messages.get(nav.message_at) else { return Outcome::NotMine };
    let step = match key.typed {
        Some('o') => Step::ToggleQuoted(nav.message_at),
        Some('y') => Step::Copy((*text).to_owned()),
        Some('v') => {
            nav.visual = Some(Visual { message: nav.message_at, anchor: 0, caret: 0 });
            nav.mode = Mode::Visual;
            return Outcome::Done;
        }
        Some('V') => {
            let line = text.lines().next().map_or(0, |line| line.chars().count());
            nav.visual = Some(Visual { message: nav.message_at, anchor: 0, caret: line.saturating_sub(1) });
            nav.mode = Mode::Visual;
            return Outcome::Done;
        }
        Some('>') => Step::Quote((*text).to_owned()),
        Some('t') if facts.files == 0 => Step::NoFiles,
        Some('t') => {
            nav.overlay = Some(Overlay::Files { cursor: 0 });
            return Outcome::Done;
        }
        _ => Step::Source(Zone::Conversation, key.clone()),
    };
    Outcome::Do(step)
}

fn insert_key<Id, P>(nav: &mut Nav<P>, key: &Key) -> Outcome<Id, P> {
    if !nav.typing_search() {
        return Outcome::Do(Step::Compose(key.clone()));
    }
    match key.name.as_str() {
        "escape" => {
            nav.searching = None;
            nav.mode = Mode::Normal;
        }
        "enter" => nav.mode = Mode::Normal,
        "backspace" => {
            nav.searching.get_or_insert_default().pop();
        }
        _ => return Outcome::NotMine,
    }
    Outcome::Do(Step::Searched)
}

fn visual_key<Id, P>(nav: &mut Nav<P>, key: &Key, facts: &Facts<'_, Id>) -> Outcome<Id, P> {
    let Some(mut visual) = nav.visual else {
        nav.mode = Mode::Normal;
        return Outcome::Done;
    };
    let Some(text) = facts.messages.get(visual.message) else { return Outcome::NotMine };
    let chars: Vec<char> = text.chars().collect();
    let last = chars.len().saturating_sub(1);
    match (key.name.as_str(), key.typed) {
        ("escape", _) => {
            nav.visual = None;
            nav.mode = Mode::Normal;
            return Outcome::Done;
        }
        ("left", _) | (_, Some('h')) => visual.caret = visual.caret.saturating_sub(1),
        ("right", _) | (_, Some('l')) => visual.caret = (visual.caret + 1).min(last),
        (_, Some('w')) => visual.caret = word_step(&chars, visual.caret, Direction::Forward),
        (_, Some('b')) => visual.caret = word_step(&chars, visual.caret, Direction::Back),
        ("down", _) | (_, Some('j')) => visual.caret = line_step(&chars, visual.caret, Direction::Forward),
        ("up", _) | (_, Some('k')) => visual.caret = line_step(&chars, visual.caret, Direction::Back),
        (_, Some(what @ ('y' | '>'))) => {
            let selected = text[visual.bytes(text)].to_owned();
            nav.visual = None;
            nav.mode = Mode::Normal;
            return Outcome::Do(if what == 'y' { Step::Copy(selected) } else { Step::Quote(selected) });
        }
        _ => return Outcome::NotMine,
    }
    nav.visual = Some(visual);
    Outcome::Done
}

fn overlay_key<Id, P: Clone>(nav: &mut Nav<P>, key: &Key, facts: &Facts<'_, Id>) -> Outcome<Id, P> {
    let Some(overlay) = nav.overlay.clone() else { return Outcome::NotMine };
    match overlay {
        Overlay::Confirm { then, .. } => {
            nav.overlay = None;
            return Outcome::Do(if key.typed == Some('y') { Step::Confirmed(then) } else { Step::NotDone });
        }
        Overlay::Help => {
            if key.is("escape") || key.typed == Some('?') {
                nav.overlay = None;
            } else if key.is("down") || key.typed == Some('j') {
                return Outcome::Do(Step::CardBy(1));
            } else if key.is("up") || key.typed == Some('k') {
                return Outcome::Do(Step::CardBy(-1));
            }
        }
        Overlay::Preview { cursor, .. } => {
            if key.is("escape") {
                nav.overlay = Some(Overlay::Files { cursor });
            }
        }
        Overlay::Files { cursor } => {
            if let Some(at) = moved(key, cursor, facts.files) {
                nav.overlay = Some(Overlay::Files { cursor: at });
                return Outcome::Do(Step::FileAt(at));
            }
            let step = match (key.name.as_str(), key.typed) {
                ("escape", _) => {
                    nav.overlay = None;
                    return Outcome::Done;
                }
                ("enter", _) => Step::File(cursor, Use::Open),
                (_, Some('s')) => Step::File(cursor, Use::Save),
                (_, Some('p')) => Step::File(cursor, Use::Preview),
                _ => return Outcome::NotMine,
            };
            return Outcome::Do(step);
        }
    }
    Outcome::Done
}

/// Ctrl+d and Ctrl+u: several items at once in the list, half a page of a conversation.
fn page<Id: Clone + PartialEq, P>(nav: &Nav<P>, way: Direction, facts: &Facts<'_, Id>) -> Outcome<Id, P> {
    match nav.zone {
        Zone::Conversation => Outcome::Do(Step::HalfPage(way)),
        Zone::List => {
            let count = facts.listed.len();
            // None in sight: from the first.
            let next = match facts.chosen_at() {
                Some(at) => match way {
                    Direction::Forward => (at + PAGE).min(count.saturating_sub(1)),
                    Direction::Back => at.saturating_sub(PAGE),
                },
                None => 0,
            };
            facts.listed.get(next).map_or(Outcome::Done, |id| Outcome::Do(Step::Choose(id.clone())))
        }
        Zone::Side | Zone::Compose => Outcome::Done,
    }
}

/// Where a list scrolled to `y` (0 at the top, down to `-most`) is after half a page `view` high.
pub(crate) fn half_page(y: f32, view: f32, most: f32, way: Direction) -> f32 {
    let half = view / 2.;
    let next = match way {
        Direction::Forward => y - half,
        Direction::Back => y + half,
    };
    next.clamp(-most.max(0.), 0.)
}

/// The start of the next word (or the one before), as `w` and `b` move.
pub(crate) fn word_step(chars: &[char], at: usize, way: Direction) -> usize {
    let word = |c: char| {
        c.is_alphanumeric() && !('\u{3000}'..='\u{303f}').contains(&c) && !('\u{ff00}'..='\u{ffef}').contains(&c)
    };
    let last = chars.len().saturating_sub(1);
    let mut i = at;
    let start = chars.get(at).copied().is_some_and(word);
    loop {
        let next = match way {
            Direction::Forward if i < last => i + 1,
            Direction::Back if i > 0 => i - 1,
            _ => return i,
        };
        i = next;
        if chars.get(i).copied().is_some_and(word) != start {
            return i;
        }
    }
}

/// The same column a line down (or up).
pub(crate) fn line_step(chars: &[char], at: usize, way: Direction) -> usize {
    let starts: Vec<usize> =
        std::iter::once(0).chain(chars.iter().enumerate().filter(|(_, c)| **c == '\n').map(|(i, _)| i + 1)).collect();
    let line = starts.iter().rposition(|start| *start <= at).unwrap_or(0);
    let column = at - starts[line];
    let next = match way {
        Direction::Forward if line + 1 < starts.len() => line + 1,
        Direction::Back if line > 0 => line - 1,
        _ => return at,
    };
    let end = starts.get(next + 1).map_or(chars.len(), |start| start - 1);
    (starts[next] + column).min(end.saturating_sub(1).max(starts[next]))
}

#[cfg(test)]
mod tests;
