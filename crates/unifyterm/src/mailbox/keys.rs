//! The mail by keys: the inbox's keys (`crate::inbox::keys`), with the mail's own. Four zones: [1]
//! the mailboxes and filters, [2] the conversations, [3] the conversation, [4] the mail being
//! written, taken with 1 to 4, Tab, h and l. NORMAL takes keys as commands; INSERT, only where text
//! is typed (the mail being written, the search); VISUAL selects words of a mail to copy or quote.
//! The line at the foot says the mode, the zone and its keys; `?` shows them all.

use std::path::PathBuf;

use gpui::{ClipboardItem, Context, FontWeight, Keystroke, SharedString, Window, div, img, prelude::*, px};
use unifyterm_mail::{Draft, Plan};

use super::compose::Part;
use super::{MailView, Read, Shown, Tone};
use crate::inbox::keys::{self as inbox, Facts, Key, Outcome, Side, Step};
pub(super) use crate::inbox::keys::{Direction, Mode, Use, Zone};

/// Where the mail's keys are: the inbox's; what a confirmation does is the mail's.
pub(super) type Nav = inbox::Nav<Pending>;
pub(super) type Overlay = inbox::Overlay<Pending>;

/// A zone's name in the foot line: the mail's side is its mailboxes.
fn zone_name(zone: Zone) -> &'static str {
    match zone {
        Zone::Side => "Mailboxes",
        Zone::List => "Conversations",
        Zone::Conversation => "Conversation",
        Zone::Compose => "Writing",
    }
}

/// Whom an answer goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Everyone {
    One,
    All,
}

/// What a confirmation does on `y`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Pending {
    SendCompose,
    SendDraft,
    Remove(String),
}

/// What `u` undoes.
#[derive(Debug, Clone)]
pub(super) enum Undo {
    Archived(i64),
    Dropped(Draft),
}

/// An overlay's share of the window, and the widest it is drawn: the keys, and the rest.
const CARD_SHARE: f32 = 0.92;
const HELP_WIDEST: f32 = 1100.;
const CARD_WIDEST: f32 = 720.;
/// A group of keys in the help: its width, a key's column and the gap after it.
const HELP_GROUP: f32 = 320.;
const HELP_KEY: f32 = 130.;
const HELP_GAP: f32 = 12.;

/// An overlay's width in a window `window` wide.
fn card_width(window: f32, widest: f32) -> f32 {
    (window * CARD_SHARE).min(widest).max(0.)
}

/// How many files of the same name Downloads may have before saving gives up.
const SAME_NAMES: usize = 1000;
/// The longest a text attachment's preview reads.
const PREVIEW_CHARS: usize = 6000;

impl MailView {
    /// A key in the mail view; whether it was the view's. The inbox takes it; what it says is
    /// done here.
    pub(super) fn take_key(&mut self, keys: &Keystroke, window: &mut Window, cx: &mut Context<'_, Self>) -> bool {
        let key = Key::of(keys);
        let listed: Vec<i64> = self.listed().iter().map(|summary| summary.id).collect();
        let texts: Vec<String> = self
            .thread
            .as_ref()
            .map(|thread| thread.mails.iter().map(|mail| mail.text.clone()).collect())
            .unwrap_or_default();
        let messages: Vec<&str> = texts.iter().map(String::as_str).collect();
        let files = self.current_mail().map_or(0, |mail| mail.attachments.len());
        let chosen = self.chosen;
        let facts = Facts { side: self.side(), listed: &listed, chosen: chosen.as_ref(), messages: &messages, files };
        match inbox::take(&mut self.nav, &key, &facts) {
            Outcome::NotMine => false,
            Outcome::Done => true,
            Outcome::Do(step) => self.run_step(step, window, cx),
        }
    }

    /// The mailboxes as the side: All first, which is not there with one mailbox.
    pub(super) fn side(&self) -> Side {
        Side { count: self.plans.len() + 1, first: usize::from(self.plans.len() == 1) }
    }

    /// Does what a key said; whether the key was the view's (a key of the mail's own may not be).
    fn run_step(&mut self, step: Step<i64, Pending>, window: &mut Window, cx: &mut Context<'_, Self>) -> bool {
        match step {
            Step::Leave => cx.emit(super::MailEvent::Leave),
            Step::Searched => self.refresh(Read::Always),
            Step::Choose(id) => self.choose(id, cx),
            Step::Open(id) => {
                self.choose(id, cx);
                self.nav.zone = Zone::Conversation;
                self.nav.message_at = self.thread.as_ref().map_or(0, |thread| thread.mails.len().saturating_sub(1));
            }
            // The conversation follows the mail the keys are on.
            Step::Scrolled(at) => self.stream.scroll_to_item(at),
            Step::HalfPage(way) => self.half_page(way),
            Step::Filter(by) => self.turn_filter(by, cx),
            Step::New => self.start_new(),
            Step::Write => {
                if self.compose.to.is_empty() && self.compose.kind == super::compose::Kind::Reply {
                    self.start_reply(Everyone::One);
                }
            }
            Step::Copy(text) => self.copy(&text, cx),
            Step::Quote(text) => self.quote(&text),
            Step::ToggleQuoted(at) => {
                if let Some(id) = self.thread.as_ref().and_then(|thread| thread.mails.get(at)).map(|mail| mail.id)
                    && !self.quotes_open.remove(&id)
                {
                    self.quotes_open.insert(id);
                }
            }
            Step::NoFiles => self.note = Some(("this mail has no files".into(), Tone::Fine)),
            Step::File(index, then) => self.attachment(index, then, cx),
            // The card's first child is its title, the files after it: at the first, the title shows too.
            Step::FileAt(at) => self.overlay_scroll.scroll_to_item(if at == 0 { 0 } else { at + 1 }),
            Step::Confirmed(then) => match then {
                Pending::SendCompose => self.send_compose(cx),
                Pending::SendDraft => self.send_draft(cx),
                Pending::Remove(name) => self.remove_mailbox(&name, cx),
            },
            Step::NotDone => self.note = Some(("not done".into(), Tone::Fine)),
            Step::SideEnter(at) => {
                // 0 is All; the others are the mailboxes in the settings' order.
                let chosen =
                    at.checked_sub(1).and_then(|at| self.plans.get(at)).map(|(mailbox, _)| mailbox.address.clone());
                self.show_mailbox(chosen, cx);
            }
            Step::Source(zone, key) => return self.source_key(zone, &key, window, cx),
            Step::Compose(key) => return self.compose_key(&key),
        }
        true
    }

    /// A key of the mail's own in `zone`; whether it was one.
    fn source_key(&mut self, zone: Zone, key: &Key, window: &mut Window, cx: &mut Context<'_, Self>) -> bool {
        match zone {
            Zone::Side => self.mailboxes_key(key, window, cx),
            Zone::List => self.list_key(key, cx),
            Zone::Conversation => self.conversation_key(key, cx),
            Zone::Compose => false,
        }
    }

    fn mailboxes_key(&mut self, key: &Key, window: &mut Window, cx: &mut Context<'_, Self>) -> bool {
        // 0 is All; the others are the mailboxes in the settings' order.
        let chosen = self.box_at().checked_sub(1).and_then(|at| self.plans.get(at)).map(|(mailbox, _)| mailbox.clone());
        match key.typed {
            Some('a') => self.open_form(super::Purpose::Add, window, cx),
            Some('s') => {
                if let Some(mailbox) = chosen {
                    self.open_form(super::Purpose::SignIn(mailbox.name), window, cx);
                }
            }
            Some('m') => {
                if let Some(mailbox) = chosen {
                    self.open_form(super::Purpose::Change(mailbox.name), window, cx);
                }
            }
            Some('x') => {
                if let Some(mailbox) = chosen {
                    self.nav.overlay = Some(Overlay::Confirm {
                        text: format!(
                            "Remove {}? Its settings, its kept password and the mail kept here go. The server keeps its mail.",
                            mailbox.name
                        ),
                        then: Pending::Remove(mailbox.name),
                    });
                }
            }
            _ => return false,
        }
        true
    }

    fn list_key(&mut self, key: &Key, cx: &mut Context<'_, Self>) -> bool {
        let listed: Vec<i64> = self.listed().iter().map(|summary| summary.id).collect();
        // The conversation chosen, when the list shows it: no key acts on one that is not in sight.
        let current = self.chosen.filter(|id| listed.contains(id));
        match key.typed {
            Some('u') => self.undo(cx),
            Some(what @ ('e' | 'U' | 'r')) => {
                let Some(id) = current else {
                    self.note =
                        Some(("no conversation chosen in the list: j or Enter chooses one".into(), Tone::Wrong));
                    return true;
                };
                match what {
                    'e' => {
                        self.archive(cx);
                        self.undo = Some(Undo::Archived(id));
                        self.note = Some(("archived · u brings it back".into(), Tone::Fine));
                    }
                    'U' => {
                        let Some(store) = &self.store else { return true };
                        let done = store.mark_unread(id);
                        self.refresh(Read::Always);
                        self.note = Some(match done {
                            Ok(()) => ("unread again: the server is told at the next sync".into(), Tone::Fine),
                            Err(error) => (format!("{error:#}"), Tone::Wrong),
                        });
                    }
                    _ => self.start_reply(Everyone::One),
                }
            }
            _ => return false,
        }
        true
    }

    fn conversation_key(&mut self, key: &Key, cx: &mut Context<'_, Self>) -> bool {
        let Some(thread) = self.thread.clone() else { return false };
        match key.typed {
            Some('r') => self.start_reply(Everyone::One),
            Some('R') => self.start_reply(Everyone::All),
            Some('S') if thread.draft.is_some() => self.ask_send_draft(),
            Some('E') if thread.draft.is_some() => self.edit_draft(cx),
            Some('D') => {
                if let Some(draft) = thread.draft {
                    self.drop_draft(cx);
                    self.undo = Some(Undo::Dropped(draft));
                    self.note = Some(("draft dropped · u brings it back".into(), Tone::Fine));
                }
            }
            Some('u') => self.undo(cx),
            _ => return false,
        }
        true
    }

    /// A key while the mail is written; whether it was one.
    fn compose_key(&mut self, key: &Key) -> bool {
        let part = self.compose.part;
        match key.name.as_str() {
            "escape" => {
                self.nav.mode = Mode::Normal;
                self.composing.clear();
            }
            "enter" if key.ctrl => self.ask_send(),
            "enter" if matches!(part, Part::To | Part::Cc) => {
                if !self.compose.take(&self.contacts) {
                    self.compose.next_part(Direction::Forward);
                }
            }
            "enter" if part == Part::Subject => self.compose.next_part(Direction::Forward),
            "enter" => self.compose.body.push('\n'),
            "tab" => {
                if matches!(part, Part::To | Part::Cc) && !self.compose.typed.trim().is_empty() {
                    self.compose.take(&self.contacts);
                }
                self.compose.next_part(if key.shift { Direction::Back } else { Direction::Forward });
            }
            "down" if matches!(part, Part::To | Part::Cc) => {
                let count = self.compose.suggestions(&self.contacts).len();
                self.compose.suggestion = (self.compose.suggestion + 1).min(count.saturating_sub(1));
            }
            "up" if matches!(part, Part::To | Part::Cc) => {
                self.compose.suggestion = self.compose.suggestion.saturating_sub(1);
            }
            "backspace" => self.compose.backspace(),
            _ => return false,
        }
        true
    }

    /// The mailbox the keys of [1] are on: 0 is All, which is not there with one mailbox; never
    /// past the last (one may have been removed).
    pub(super) fn box_at(&self) -> usize {
        self.nav.side_at(self.side())
    }

    /// Asks before an agent's draft is sent, as before anything is: by S and by its Send alike.
    pub(super) fn ask_send_draft(&mut self) {
        let Some(thread) = &self.thread else { return };
        let Some(draft) = &thread.draft else { return };
        let text = format!("Send {}'s draft to {}?", draft.author, thread.summary.with);
        self.nav.overlay = Some(Overlay::Confirm { text, then: Pending::SendDraft });
    }

    /// Whether typing goes into the search: `/` was pressed, and Enter or Esc not yet.
    pub(super) fn typing_search(&self) -> bool {
        self.nav.typing_search()
    }

    fn current_mail(&self) -> Option<&unifyterm_mail::Mail> {
        self.thread.as_ref().and_then(|thread| thread.mails.get(self.nav.message_at))
    }

    /// Half a page of the conversation, as in vim: a mail longer than the window is read by this;
    /// the keys are then on the mail at the top.
    fn half_page(&mut self, way: Direction) {
        let at = self.stream.offset();
        let view = f32::from(self.stream.bounds().size.height);
        let most = f32::from(self.stream.max_offset().height);
        let y = inbox::half_page(f32::from(at.y), view, most, way);
        self.stream.set_offset(gpui::point(at.x, px(y)));
        let count = self.thread.as_ref().map_or(0, |thread| thread.mails.len());
        self.nav.message_at = self.stream.top_item().min(count.saturating_sub(1));
    }

    fn turn_filter(&mut self, by: isize, cx: &mut Context<'_, Self>) {
        let at = Shown::ALL.iter().position(|shown| *shown == self.shown).unwrap_or(0);
        let next = Shown::ALL[(at.cast_signed() + by).rem_euclid(4).cast_unsigned()];
        self.show(next, cx);
        self.note = Some((format!("showing: {}", next.label()), Tone::Fine));
    }

    fn copy(&mut self, text: &str, cx: &mut Context<'_, Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
        self.note = Some((format!("copied {} characters", text.chars().count()), Tone::Fine));
    }

    fn undo(&mut self, cx: &mut Context<'_, Self>) {
        let (Some(undo), Some(store)) = (self.undo.take(), &self.store) else { return };
        let done = match undo {
            Undo::Archived(id) => store.unarchive(id),
            Undo::Dropped(draft) => store.save_draft(draft.thread, &draft.author, &draft.text, draft.at_ms),
        };
        if let Err(error) = done {
            self.note = Some((format!("{error:#}"), Tone::Wrong));
        } else {
            self.note = Some(("undone".into(), Tone::Fine));
        }
        self.refresh(Read::Always);
        cx.notify();
    }

    /// The attachment `index` of the mail at the cursor: fetched (or found kept) in the
    /// background, then opened, saved to Downloads, or shown.
    fn attachment(&mut self, index: usize, then: Use, cx: &mut Context<'_, Self>) {
        let Some(mail) = self.current_mail() else { return };
        let (id, name) = (mail.id, mail.attachments.get(index).map(|file| file.name.clone()).unwrap_or_default());
        let plans: Vec<Plan> = self.plans.iter().filter_map(|(_, plan)| plan.as_ref().ok().cloned()).collect();
        self.note = Some((format!("fetching {name}…"), Tone::Fine));
        cx.spawn(async move |this, cx| {
            let file = cx.background_spawn(async move { unifyterm_mail::attachment_file(&plans, id, index) }).await;
            let _ = this.update(cx, |this, cx| {
                match (file, then) {
                    (Err(error), _) => this.note = Some((format!("{error:#}"), Tone::Wrong)),
                    (Ok(path), Use::Open) => {
                        cx.open_with_system(&path);
                        this.note = Some((format!("opened {name}"), Tone::Fine));
                    }
                    (Ok(path), Use::Save) => this.note = Some(save_to_downloads(&path, &name)),
                    (Ok(path), Use::Preview) => {
                        this.note = None;
                        this.nav.overlay = Some(Overlay::Preview { name, path, cursor: index });
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
    /// The line at the foot: the mode, where the keys go, and the keys there.
    pub(super) fn foot_line(&self, cx: &mut Context<'_, Self>) -> gpui::Div {
        let colors = self.colors();
        let theme = &self.settings.theme;
        let mode = if self.form.is_some() { Mode::Insert } else { self.nav.mode };
        let (word, back) = match mode {
            Mode::Normal => ("NORMAL", crate::solid(theme.ansi[4])),
            Mode::Insert => ("INSERT", crate::solid(theme.ansi[2])),
            Mode::Visual => ("VISUAL", crate::solid(theme.ansi[3])),
        };
        let place = match (&self.nav.overlay, &self.nav.searching, self.form.is_some()) {
            (Some(Overlay::Help), _, _) => "all keys".to_owned(),
            (Some(Overlay::Files { .. }), _, _) => "files".to_owned(),
            (Some(Overlay::Preview { name, .. }), _, _) => name.clone(),
            (Some(Overlay::Confirm { .. }), _, _) => "confirm".to_owned(),
            (None, _, true) => "add a mailbox".to_owned(),
            (None, Some(_), false) if self.typing_search() => "search".to_owned(),
            (None, _, false) => format!("[{}] {}", self.nav.zone.number(), zone_name(self.nav.zone)),
        };
        let hints: Vec<(&str, &str)> = self.hints();
        // The search, while it is typed and while it keeps the list to what it found; typed here.
        let typing = self.typing_search();
        let search = self.nav.searching.as_ref().filter(|text| typing || !text.is_empty()).map(|text| {
            let composing = if typing { self.composing.as_str() } else { "" };
            let shown = SharedString::from(format!("/ {text}{composing}"));
            let field = div().relative().min_w(px(120.)).text_color(colors.ink);
            if !typing {
                return field.child(shown);
            }
            let (view, painted, focus) = (cx.entity(), cx.entity(), self.focus.clone());
            field.child(super::compose::with_caret(shown, Some(colors.accent))).child(
                gpui::canvas(
                    move |bounds, _, cx| view.update(cx, |view, _| view.input_bounds = Some(bounds)),
                    move |bounds, (), window, cx| {
                        window.handle_input(&focus, gpui::ElementInputHandler::new(bounds, painted), cx);
                    },
                )
                .absolute()
                .size_full(),
            )
        });
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap_3()
            .px_3()
            .py(px(3.))
            .border_t_1()
            .border_color(colors.rule)
            .bg(crate::seen_through(theme.bar(), theme.opacity))
            .text_size(px(12.))
            .child(
                div()
                    .px_2()
                    .rounded(px(3.))
                    .bg(back)
                    .text_color(colors.back)
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(11.))
                    .child(word),
            )
            .child(div().text_color(colors.muted).child(SharedString::from(place)))
            .children(search)
            .child(div().flex().gap_3().overflow_hidden().children(hints.into_iter().map(|(key, what)| {
                div()
                    .flex()
                    .gap_1()
                    .child(div().text_color(crate::solid(theme.ansi[6])).font_weight(FontWeight::SEMIBOLD).child(key))
                    .child(div().text_color(colors.muted).child(what))
            })))
    }

    fn hints(&self) -> Vec<(&'static str, &'static str)> {
        if self.nav.overlay.is_some() {
            return match self.nav.overlay {
                Some(Overlay::Files { .. }) => {
                    vec![("j/k", "choose"), ("Enter", "open"), ("s", "save"), ("p", "preview"), ("Esc", "close")]
                }
                Some(Overlay::Confirm { .. }) => vec![("y", "yes"), ("any other", "no")],
                _ => vec![("Esc", "close")],
            };
        }
        if self.form.is_some() {
            return vec![("Tab", "next field"), ("Enter", "test"), ("Esc", "close")];
        }
        if self.typing_search() {
            return vec![("Enter", "done"), ("Esc", "clear")];
        }
        match (self.nav.mode, self.nav.zone) {
            (Mode::Insert, _) => {
                vec![("Tab", "next part"), ("↑/↓", "choose a person"), ("Ctrl+Enter", "send"), ("Esc", "NORMAL")]
            }
            (Mode::Visual, _) => vec![("h/l w/b j/k", "select"), ("y", "copy"), (">", "quote"), ("Esc", "out")],
            (Mode::Normal, Zone::Side) => {
                vec![
                    ("j/k", "choose"),
                    ("Enter", "show"),
                    ("f", "filter"),
                    ("a", "add"),
                    ("s", "sign in"),
                    ("x", "remove"),
                    ("?", "keys"),
                ]
            }
            (Mode::Normal, Zone::List) => vec![
                ("j/k", "move"),
                ("Enter", "open"),
                ("e", "archive"),
                ("U", "unread"),
                ("r", "answer"),
                ("c", "new"),
                ("/", "search"),
                ("f", "filter"),
                ("?", "keys"),
            ],
            (Mode::Normal, Zone::Conversation) => vec![
                ("j/k", "mail"),
                ("v", "select"),
                ("y", "copy"),
                (">", "quote"),
                ("r/R", "answer"),
                ("t", "files"),
                ("S/E/D", "draft"),
                ("?", "keys"),
            ],
            (Mode::Normal, Zone::Compose) => vec![("i", "write"), ("c", "new mail"), ("f", "filter"), ("?", "keys")],
        }
    }

    /// What is over the mail, when something is.
    pub(super) fn overlay_card(&self) -> Option<gpui::AnyElement> {
        let overlay = self.nav.overlay.as_ref()?;
        let colors = self.colors();
        let theme = &self.settings.theme;
        // A definite width (GPUI measures words that wrap on one line otherwise): the window's share, up to a
        // width that reads well; the keys take more.
        let widest = if matches!(overlay, Overlay::Help) { HELP_WIDEST } else { CARD_WIDEST };
        let card = div()
            .id("overlay-card")
            .w(px(card_width(self.widths.window, widest)))
            .max_h(gpui::relative(0.88))
            .overflow_y_scroll()
            .track_scroll(&self.overlay_scroll)
            .p_4()
            .rounded(px(theme.panel_rounding() + 2.))
            .border_1()
            .border_color(colors.edge)
            .bg(colors.panel)
            .flex()
            .flex_col()
            .gap_2();
        let card = match overlay {
            Overlay::Help => card.child(div().font_weight(FontWeight::SEMIBOLD).child("All keys")).child(self.help()),
            Overlay::Confirm { text, .. } => card
                .child(div().font_weight(FontWeight::SEMIBOLD).child("Sure?"))
                .child(div().child(SharedString::from(text.clone())))
                .child(div().text_size(px(12.)).text_color(colors.muted).child("y: yes · any other key: no")),
            Overlay::Files { cursor } => {
                let files = self.current_mail().map(|mail| mail.attachments.clone()).unwrap_or_default();
                card.child(div().font_weight(FontWeight::SEMIBOLD).child("Files"))
                    .children(files.into_iter().enumerate().map(|(at, file)| {
                        div()
                            .flex()
                            .justify_between()
                            .gap_6()
                            .px_2()
                            .py(px(3.))
                            .rounded(px(theme.button_rounding()))
                            .when(at == *cursor, |row| row.bg(crate::solid(theme.selection)))
                            .child(SharedString::from(file.name))
                            .child(div().text_color(colors.muted).child(SharedString::from(format!(
                                "{} KB",
                                file.bytes.div_ceil(1024)
                            ))))
                    }))
                    .child(div().text_size(px(12.)).text_color(colors.muted).child(
                        "Enter opens with the system's program · s saves to Downloads · p shows it here. Fetched from the server the first time, kept after.",
                    ))
            }
            Overlay::Preview { name, path, .. } => card
                .child(div().font_weight(FontWeight::SEMIBOLD).child(SharedString::from(name.clone())))
                .child(preview(path, colors.ink)),
        };
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui::black().opacity(0.45))
                .child(card)
                .into_any_element(),
        )
    }

    fn help(&self) -> gpui::Div {
        let colors = self.colors();
        let cyan = crate::solid(self.settings.theme.ansi[6]);
        let groups: [(&str, &[(&str, &str)]); 7] = [
            (
                "Everywhere (NORMAL)",
                &[
                    ("1 2 3 4, Tab, h l", "zones"),
                    ("j k, g G", "move"),
                    ("f F", "filter"),
                    ("/", "search"),
                    ("c", "new mail"),
                    ("q, Esc", "the terminal"),
                    ("?", "these keys"),
                ],
            ),
            (
                "[1] Mailboxes",
                &[("Enter", "show it"), ("a", "add"), ("s", "sign in again"), ("m", "change"), ("x", "remove")],
            ),
            (
                "[2] Conversations",
                &[("Enter", "open"), ("e", "archive (u undoes)"), ("U", "unread again"), ("r", "answer")],
            ),
            (
                "[3] Conversation",
                &[
                    ("j k", "mail by mail"),
                    ("o", "quoted mail"),
                    ("y", "copy the mail"),
                    ("v V", "select words, lines"),
                    ("r R", "answer, answer all"),
                    (">", "quote into the answer"),
                    ("t", "files"),
                    ("S E D", "draft: send, edit, drop"),
                ],
            ),
            ("VISUAL", &[("h l, w b, j k", "select"), ("y", "copy"), (">", "quote"), ("Esc", "out")]),
            (
                "[4] Writing (INSERT)",
                &[
                    ("i", "write"),
                    ("Tab", "To, Cc, words"),
                    ("typing in To, Cc", "the people listed"),
                    ("↑ ↓, Enter", "choose one"),
                    ("Backspace", "the last person, when nothing is typed"),
                    ("Ctrl+Enter", "send (asks first)"),
                    ("Esc", "NORMAL, the words kept"),
                ],
            ),
            ("Files", &[("j k", "choose"), ("Enter", "open"), ("s", "save to Downloads"), ("p", "preview")]),
        ];
        div().flex().flex_wrap().gap_x_8().gap_y_3().text_size(px(12.5)).children(groups.into_iter().map(
            |(title, keys)| {
                div()
                    .flex()
                    .flex_col()
                    .w(px(HELP_GROUP))
                    .child(div().text_color(colors.accent).font_weight(FontWeight::SEMIBOLD).child(title))
                    .children(keys.iter().map(|(key, what)| {
                        div()
                            .flex()
                            .gap(px(HELP_GAP))
                            .child(div().w(px(HELP_KEY)).flex_none().text_color(cyan).child(*key))
                            .child(div().w(px(HELP_GROUP - HELP_KEY - HELP_GAP)).text_color(colors.ink).child(*what))
                    }))
            },
        ))
    }
}

/// A file shown in the window: a picture as it is, text as text, anything else said.
fn preview(path: &std::path::Path, ink: gpui::Hsla) -> gpui::AnyElement {
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
    if matches!(extension.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg") {
        return img(path.to_path_buf()).max_w(px(760.)).max_h(px(460.)).into_any_element();
    }
    match std::fs::read(path) {
        Ok(bytes) if !bytes.contains(&0) => {
            let text: String = String::from_utf8_lossy(&bytes).chars().take(PREVIEW_CHARS).collect();
            div()
                .id("preview-text")
                .max_h(px(460.))
                .overflow_y_scroll()
                .text_size(px(12.5))
                .text_color(ink)
                .child(SharedString::from(text))
                .into_any_element()
        }
        Ok(_) => {
            div().child("This file cannot be shown here: Enter opens it with the system's program.").into_any_element()
        }
        Err(error) => div().child(SharedString::from(format!("{error}"))).into_any_element(),
    }
}

/// Copies a fetched attachment into the Downloads folder, under a name not taken there.
fn save_to_downloads(path: &std::path::Path, name: &str) -> (String, Tone) {
    let Some(folder) = dirs::download_dir() else {
        return ("this system names no Downloads folder".into(), Tone::Wrong);
    };
    match free_name(&folder, name).map(|target| std::fs::copy(path, &target).map(|_| target)) {
        Some(Ok(target)) => (format!("saved to {}", target.display()), Tone::Fine),
        Some(Err(error)) => (format!("not saved: {error}"), Tone::Wrong),
        None => ("not saved: too many files of that name".into(), Tone::Wrong),
    }
}

/// A file in `folder` for the attachment `name` that is not there yet: the name made safe (the
/// sender chose it: it may name another folder), then "name (1).ext" and on.
fn free_name(folder: &std::path::Path, name: &str) -> Option<PathBuf> {
    let name = unifyterm_mail::safe_name(name);
    let (stem, extension) =
        name.rsplit_once('.').map_or((name.as_str(), String::new()), |(stem, ext)| (stem, format!(".{ext}")));
    (0..SAME_NAMES)
        .map(|n| folder.join(if n == 0 { name.clone() } else { format!("{stem} ({n}){extension}") }))
        .find(|candidate| !candidate.exists())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_overlay_is_as_wide_as_the_window_allows_up_to_what_reads_well() {
        assert!((card_width(2560., CARD_WIDEST) - CARD_WIDEST).abs() < 0.01);
        assert!((card_width(2560., HELP_WIDEST) - HELP_WIDEST).abs() < 0.01, "the keys take more");
        assert!((card_width(600., CARD_WIDEST) - 600. * CARD_SHARE).abs() < 0.01, "a narrow window: its share");
        assert!(card_width(0., CARD_WIDEST) >= 0.);
        const { assert!(HELP_GROUP - HELP_KEY - HELP_GAP > 0., "room for what a key does") };
    }

    #[test]
    fn a_file_saved_stays_in_downloads_under_a_name_not_taken() {
        let folder = std::env::temp_dir().join(format!("unifyterm-free-name-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a temp folder");
        for evil in ["../out.txt", "/etc/out.txt", "C:\\out.txt", "..\\..\\out.txt"] {
            let target = free_name(&folder, evil).expect("a name");
            assert_eq!(target.parent(), Some(folder.as_path()), "{evil} stays in the folder");
        }
        let first = free_name(&folder, "notes.txt").expect("a name");
        assert_eq!(first, folder.join("notes.txt"));
        std::fs::write(&first, b"x").expect("written");
        assert_eq!(
            free_name(&folder, "notes.txt"),
            Some(folder.join("notes (1).txt")),
            "a name taken is not written over"
        );
        assert_eq!(free_name(&folder, ""), Some(folder.join("attachment")), "no name: still a file");
        std::fs::remove_dir_all(&folder).expect("cleaned");
    }
}
