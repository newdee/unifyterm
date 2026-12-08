//! A plugin's form (`docs/plan-plugins.md`, `form`), drawn over its view: a sign-in, a setting, a
//! new event. The plugin names the fields; UnifyTerm draws them, takes the keys, checks what is
//! needed, and gives the plugin what each field holds in `action/run`'s `form`. A secret field is
//! shown as dots and kept nowhere: it goes to the plugin, which keeps it (`secret/set`) or not.
//!
//! What the keys do is here, apart from the window, and tested.

use std::collections::BTreeMap;

use chrono::{Days, NaiveDate, NaiveTime};
use gpui::{FontWeight, Hsla, SharedString, div, prelude::*, px};
use unifyterm_plugin::manifest::{Field, FieldKind, Form};
use unifyterm_plugin::types::{ActionRunParams, FormValue, Person};

use crate::follow::{Follow, Reach};
use crate::inbox::keys::Key;
use crate::inbox::look::Colors;
use crate::theme::Theme;

/// The widest a form is drawn, and its share of a narrower window.
const CARD_WIDEST: f32 = 560.;
const CARD_SHARE: f32 = 0.9;
/// The most people offered as a name is typed.
pub(crate) const SUGGESTED_MOST: usize = 6;

/// What a field holds as it is filled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Held {
    Text(String),
    People(Vec<Person>),
}

/// A form being filled: the plugin's fields, what each holds, where the keys are.
#[derive(Debug, Clone)]
pub(crate) struct Filling {
    pub(crate) form: Form,
    /// Where it goes: the plugin's action, on what was chosen when the form opened.
    pub(crate) to: ActionRunParams,
    /// It sends something: asked first, in these words.
    pub(crate) ask: Option<String>,
    pub(crate) held: Vec<Held>,
    pub(crate) at: usize,
    /// The field at the cursor takes what is typed.
    pub(crate) editing: bool,
    /// What is typed in a `people` field, and the people offered for it.
    pub(crate) query: String,
    pub(crate) offered: Vec<Person>,
    pub(crate) offered_at: usize,
    pub(crate) asked: u64,
    /// The field that is wrong, and why: said under it.
    pub(crate) wrong: Option<(usize, String)>,
    /// An entry of a sources view it adds or changes, in place of an action.
    pub(crate) entry: Option<Box<super::sources::Entry>>,
    /// What the plugin said when it did not take it: said over the button.
    pub(crate) said: Option<String>,
    /// Given to the plugin, its answer not come yet: it is not given again.
    pub(crate) waiting: bool,
}

/// What a key asks of the window.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Asked {
    /// Nothing more: drawn again.
    Done,
    /// Close the form; nothing goes.
    Close,
    /// Find people with this typed (`people/suggest`).
    Suggest(String),
    /// Send it to the plugin, asking first when `ask` says.
    Submit(Box<ActionRunParams>),
}

impl Filling {
    /// The form `form` for the action `to`; a date with nothing in it begins at `day`.
    pub(crate) fn new(form: Form, to: ActionRunParams, ask: Option<String>, day: NaiveDate) -> Self {
        let held = form
            .fields
            .iter()
            .map(|field| match (&field.value, field.kind) {
                (Some(FormValue::Many(people)), _) => Held::People(
                    people
                        .iter()
                        .map(|address| Person { name: address.clone(), address: address.clone(), answer: None })
                        .collect(),
                ),
                (_, FieldKind::People) => Held::People(Vec::new()),
                (Some(FormValue::Text(text)), _) => Held::Text(text.clone()),
                (None, FieldKind::Date) => Held::Text(day.format("%Y-%m-%d").to_string()),
                (None, FieldKind::Choice) => Held::Text(field.choices.first().cloned().unwrap_or_default()),
                (None, _) => Held::Text(String::new()),
            })
            .collect();
        Self {
            form,
            to,
            ask,
            held,
            at: 0,
            editing: false,
            query: String::new(),
            offered: Vec::new(),
            offered_at: 0,
            asked: 0,
            wrong: None,
            entry: None,
            said: None,
            waiting: false,
        }
    }

    fn field(&self) -> Option<&Field> {
        self.form.fields.get(self.at)
    }

    fn kind(&self) -> FieldKind {
        self.field().map_or(FieldKind::Text, |field| field.kind)
    }

    /// Text typed (or pasted, or finished by an input method) into the field being filled.
    pub(crate) fn typed(&mut self, text: &str) -> Asked {
        if !self.editing {
            return Asked::Done;
        }
        let kind = self.kind();
        if kind == FieldKind::People {
            self.query.push_str(text);
            return Asked::Suggest(self.query.clone());
        }
        let text = if kind == FieldKind::Multiline { text.to_owned() } else { text.replace(['\r', '\n'], " ") };
        if let Some(Held::Text(held)) = self.held.get_mut(self.at) {
            held.push_str(&text);
        }
        if self.wrong.as_ref().is_some_and(|(at, _)| *at == self.at) {
            self.wrong = None;
        }
        Asked::Done
    }

    /// The people `query` found came: offered, when it is still what is typed.
    pub(crate) fn offer(&mut self, query: &str, people: Vec<Person>) {
        if self.editing && self.kind() == FieldKind::People && self.query == query {
            self.offered = people.into_iter().take(SUGGESTED_MOST).collect();
            self.offered_at = 0;
        }
    }

    /// Whether a key that types text ([`crate::inbox::keys::types_text`]) is let go, its text to come as
    /// text ([`Self::typed`]): while a field is written in, but for the keys that are the form's
    /// there.
    pub(crate) fn lets_text_through(&self, key: &Key) -> bool {
        self.editing && !matches!(key.name.as_str(), "enter" | "escape" | "tab" | "backspace")
    }

    /// A key; what it asks of the window, `None` when it is not the form's.
    pub(crate) fn key(&mut self, key: &Key) -> Option<Asked> {
        let name = key.name.as_str();
        if name == "enter" && key.ctrl {
            return Some(self.submit());
        }
        if name == "tab" {
            self.leave_field();
            let count = self.form.fields.len();
            self.at = if key.shift { (self.at + count - 1) % count } else { (self.at + 1) % count };
            return Some(Asked::Done);
        }
        if self.editing { self.editing_key(key) } else { self.normal_key(key) }
    }

    fn normal_key(&mut self, key: &Key) -> Option<Asked> {
        let last = self.form.fields.len().saturating_sub(1);
        match (key.name.as_str(), key.typed) {
            ("escape", _) => return Some(Asked::Close),
            ("down", _) | (_, Some('j')) => self.at = (self.at + 1).min(last),
            ("up", _) | (_, Some('k')) => self.at = self.at.saturating_sub(1),
            ("left", _) | (_, Some('h')) => self.turn(-1),
            ("right", _) | (_, Some('l')) => self.turn(1),
            ("enter", _) | (_, Some('i')) => match self.kind() {
                FieldKind::Choice => self.turn(1),
                _ => self.editing = true,
            },
            _ => return None,
        }
        Some(Asked::Done)
    }

    fn editing_key(&mut self, key: &Key) -> Option<Asked> {
        let kind = self.kind();
        match key.name.as_str() {
            "enter" if kind == FieldKind::Multiline => return Some(self.typed("\n")),
            "enter" if kind == FieldKind::People => self.take_offered(),
            "escape" | "enter" => self.leave_field(),
            "down" if kind == FieldKind::People => {
                self.offered_at = (self.offered_at + 1).min(self.offered.len().saturating_sub(1));
            }
            "up" if kind == FieldKind::People => self.offered_at = self.offered_at.saturating_sub(1),
            "backspace" => return Some(self.backspace()),
            // A key that types text is not the form's: see `lets_text_through`.
            _ => return None,
        }
        Some(Asked::Done)
    }

    fn backspace(&mut self) -> Asked {
        match self.held.get_mut(self.at) {
            Some(Held::People(people)) => {
                if self.query.pop().is_some() {
                    return if self.query.is_empty() {
                        self.offered.clear();
                        Asked::Done
                    } else {
                        Asked::Suggest(self.query.clone())
                    };
                }
                people.pop();
            }
            Some(Held::Text(text)) => {
                text.pop();
            }
            None => {}
        }
        Asked::Done
    }

    /// The person offered at the cursor goes in; none offered: what is typed, as an address.
    fn take_offered(&mut self) {
        let person = if let Some(person) = self.offered.get(self.offered_at) {
            Some(person.clone())
        } else {
            let typed = self.query.trim();
            (!typed.is_empty()).then(|| Person { name: typed.to_owned(), address: typed.to_owned(), answer: None })
        };
        if let (Some(person), Some(Held::People(people))) = (person, self.held.get_mut(self.at)) {
            if !people.iter().any(|known| known.address == person.address && known.name == person.name) {
                people.push(person);
            }
            self.query.clear();
            self.offered.clear();
        }
    }

    /// The cursor leaves the field: it no longer takes what is typed.
    fn leave_field(&mut self) {
        self.editing = false;
        self.query.clear();
        self.offered.clear();
    }

    /// `h`/`l` on a choice: the next one; on a date, the next day.
    fn turn(&mut self, by: i64) {
        let Some(field) = self.field().cloned() else { return };
        let Some(Held::Text(held)) = self.held.get_mut(self.at) else { return };
        match field.kind {
            FieldKind::Choice if !field.choices.is_empty() => {
                let count = field.choices.len();
                let now = field.choices.iter().position(|choice| choice == held).unwrap_or(0);
                let next = if by > 0 { (now + 1) % count } else { (now + count - 1) % count };
                held.clone_from(&field.choices[next]);
            }
            FieldKind::Date => {
                if let Ok(day) = NaiveDate::parse_from_str(held, "%Y-%m-%d") {
                    let moved =
                        if by > 0 { day.checked_add_days(Days::new(1)) } else { day.checked_sub_days(Days::new(1)) };
                    *held = moved.unwrap_or(day).format("%Y-%m-%d").to_string();
                }
            }
            _ => {}
        }
    }

    /// What goes, when every field holds what it must: else the first that does not, and why.
    fn submit(&mut self) -> Asked {
        self.leave_field();
        let mut values = BTreeMap::new();
        for (at, (field, held)) in self.form.fields.iter().zip(&self.held).enumerate() {
            if let Some(why) = wrong(field, held) {
                (self.at, self.wrong) = (at, Some((at, why)));
                return Asked::Done;
            }
            let value = match held {
                Held::Text(text) => FormValue::Text(text.trim_end_matches(['\r', '\n']).to_owned()),
                Held::People(people) => FormValue::Many(
                    people
                        .iter()
                        .map(
                            |person| {
                                if person.address.is_empty() { person.name.clone() } else { person.address.clone() }
                            },
                        )
                        .collect(),
                ),
            };
            values.insert(field.id.clone(), value);
        }
        self.wrong = None;
        Asked::Submit(Box::new(ActionRunParams { form: Some(values), ..self.to.clone() }))
    }
}

/// Why `held` is not what `field` takes, if it is not.
fn wrong(field: &Field, held: &Held) -> Option<String> {
    let text = match held {
        Held::People(people) => {
            return (field.required && people.is_empty()).then(|| format!("{} is needed", field.label));
        }
        Held::Text(text) => text.trim(),
    };
    if text.is_empty() {
        return field.required.then(|| format!("{} is needed", field.label));
    }
    match field.kind {
        FieldKind::Date if NaiveDate::parse_from_str(text, "%Y-%m-%d").is_err() => {
            Some(format!("{} is a day as 2026-12-03", field.label))
        }
        FieldKind::Time if NaiveTime::parse_from_str(text, "%H:%M").is_err() => {
            Some(format!("{} is a time as 14:30", field.label))
        }
        FieldKind::Choice if !field.choices.iter().any(|choice| choice == text) => {
            Some(format!("{} is one of {}", field.label, field.choices.join(", ")))
        }
        _ => None,
    }
}

/// A field's row: its label (a star when it is needed), what it holds, the people offered for it,
/// and what is wrong with it.
/// What a field holds, as drawn in its box: the choices, the people, or its text (a secret as dots),
/// with the caret and what an input method is composing when it is being filled.
fn field_inside(colors: &Colors, filling: &Filling, at: usize, composing: &str) -> gpui::AnyElement {
    let (field, held) = (&filling.form.fields[at], &filling.held[at]);
    let on = at == filling.at;
    let editing = on && filling.editing;
    let caret = editing.then(|| div().w(px(1.)).h(px(15.)).bg(colors.ink));
    let pending =
        (editing && !composing.is_empty()).then(|| div().underline().child(SharedString::from(composing.to_owned())));
    let inside: gpui::AnyElement = match (field.kind, held) {
        (FieldKind::Choice, Held::Text(chosen)) => div()
            .flex()
            .flex_wrap()
            .gap_1()
            .children(field.choices.iter().map(|choice| {
                let picked = choice == chosen;
                div()
                    .px_2()
                    .rounded_full()
                    .border_1()
                    .border_color(if picked { colors.muted } else { colors.rule })
                    .when(picked, |pill| pill.bg(colors.panel))
                    .text_size(px(12.))
                    .text_color(if picked { colors.ink } else { colors.muted })
                    .child(SharedString::from(choice.clone()))
            }))
            .into_any_element(),
        (_, Held::People(people)) => div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .children(people.iter().map(|person| {
                div()
                    .px_2()
                    .rounded_full()
                    .border_1()
                    .border_color(colors.rule)
                    .text_size(px(12.))
                    .child(SharedString::from(person.name.clone()))
            }))
            .child(SharedString::from(if editing { filling.query.clone() } else { String::new() }))
            .children(pending)
            .children(caret)
            .children((people.is_empty() && !editing).then(|| div().text_color(colors.muted).child("Type a name")))
            .into_any_element(),
        (kind, Held::Text(text)) => {
            let shown = if kind == FieldKind::Secret { "•".repeat(text.chars().count()) } else { text.clone() };
            let hint = (shown.is_empty() && !editing && !field.hint.is_empty())
                .then(|| div().text_color(colors.muted).child(SharedString::from(field.hint.clone())));
            let lines =
                shown.split('\n').map(|line| div().child(SharedString::from(line.to_owned()))).collect::<Vec<_>>();
            div()
                .flex()
                .flex_wrap()
                .items_end()
                .when(kind == FieldKind::Multiline, |text| text.flex_col().items_start())
                .children(lines)
                .children(pending)
                .children(caret)
                .children(hint)
                .when(kind == FieldKind::Date && on, |text| {
                    text.child(div().ml_2().text_color(colors.muted).text_size(px(11.)).child("h/l a day"))
                })
                .into_any_element()
        }
    };
    inside
}

fn field_row(
    colors: &Colors,
    filling: &Filling,
    at: usize,
    spot: &mut Option<gpui::AnyElement>,
    composing: &str,
) -> gpui::Div {
    let field = &filling.form.fields[at];

    let on = at == filling.at;
    let editing = on && filling.editing;
    let inside = field_inside(colors, filling, at, composing);
    let offered = (editing && !filling.offered.is_empty()).then(|| {
        div()
            .mt_1()
            .p_1()
            .rounded(px(6.))
            .border_1()
            .border_color(colors.rule)
            .bg(colors.panel)
            .flex()
            .flex_col()
            .children(filling.offered.iter().enumerate().map(|(index, person)| {
                div()
                    .px_2()
                    .py(px(2.))
                    .rounded(px(4.))
                    .flex()
                    .justify_between()
                    .gap_3()
                    .when(index == filling.offered_at, |row| row.bg(colors.well))
                    .text_size(px(12.))
                    .child(SharedString::from(person.name.clone()))
                    .child(div().text_color(colors.muted).child(SharedString::from(person.address.clone())))
            }))
    });
    let wrong = filling
        .wrong
        .as_ref()
        .filter(|(where_, _)| *where_ == at)
        .map(|(_, why)| div().text_size(px(11.5)).text_color(colors.wrong).child(SharedString::from(why.clone())));
    let mut field_box = div()
        .min_h(px(30.))
        .px_2()
        .py_1()
        .rounded(px(6.))
        .bg(colors.well)
        .border_1()
        .border_color(if on { colors.accent } else { gpui::transparent_black() })
        .when(field.kind == FieldKind::Multiline, |area| area.min_h(px(58.)))
        .child(inside);
    if editing && let Some(spot) = spot.take() {
        field_box = field_box.child(spot);
    }
    div()
        .flex()
        .gap_3()
        .items_start()
        .child(
            div()
                .w(px(96.))
                .flex_none()
                .flex()
                .gap(px(2.))
                .pt_1()
                .text_size(px(12.))
                .text_color(colors.muted)
                .child(SharedString::from(field.label.clone()))
                .children(field.required.then(|| div().text_color(colors.wrong).child("*"))),
        )
        .child(div().flex_1().min_w_0().flex().flex_col().child(field_box).children(offered).children(wrong))
}
/// The form over the view: its title, a row for each field, what is wrong, the button, the keys.
/// `spot` is where an input method's list goes, put in the field being filled. The form keeps the
/// field at the cursor in sight (`follow`).
pub(crate) fn card(
    theme: &Theme,
    window: f32,
    filling: &Filling,
    mark: (&str, Hsla),
    spot: Option<gpui::AnyElement>,
    composing: &str,
    follow: &Follow<usize>,
) -> gpui::Div {
    let colors = Colors::of(theme);
    let width = (window * CARD_SHARE).min(CARD_WIDEST);
    let mut spot = spot;
    let rows: Vec<gpui::Div> = (0..filling.form.fields.len())
        .map(|at| {
            field_row(&colors, filling, at, &mut spot, composing)
                .when(at == filling.at, |row| row.child(follow.mark(Reach::of(at))))
        })
        .collect();
    let submit = filling.form.submit.clone().unwrap_or_else(|| "Send".to_owned());
    let said = match &filling.ask {
        _ if filling.waiting => "the plugin is reading it…",
        Some(_) => "Ctrl+Enter sends it: asks first.",
        None => "Ctrl+Enter gives it to the plugin.",
    };
    let refused = filling
        .said
        .as_ref()
        .map(|why| div().text_size(px(12.)).text_color(colors.wrong).child(SharedString::from(why.clone())));
    div().absolute().inset_0().flex().items_center().justify_center().bg(gpui::black().opacity(0.4)).child(
        div()
            .id("form")
            .track_scroll(follow.scroll())
            .w(px(width))
            .max_h_full()
            .overflow_y_scroll()
            .p_4()
            .rounded(px(10.))
            .border_1()
            .border_color(colors.rule)
            .bg(colors.panel)
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .gap_2()
                    .items_center()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(div().text_color(mark.1).child(SharedString::from(mark.0.to_owned())))
                    .child(SharedString::from(filling.form.title.clone())),
            )
            .children(rows)
            .children(refused)
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .pt_1()
                    .text_size(px(11.5))
                    .text_color(colors.muted)
                    .child(said)
                    .child(
                        div()
                            .px_3()
                            .py_1()
                            .rounded(px(6.))
                            .bg(colors.accent)
                            .text_color(colors.back)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(SharedString::from(submit)),
                    ),
            ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form() -> Form {
        serde_json::from_value(serde_json::json!({"title": "New event", "fields": [
            {"id": "title", "label": "Title", "kind": "text", "required": true},
            {"id": "calendar", "label": "Calendar", "kind": "choice", "choices": ["Work", "Personal"]},
            {"id": "date", "label": "Date", "kind": "date", "required": true},
            {"id": "start", "label": "Starts", "kind": "time", "value": "11:00"},
            {"id": "people", "label": "People", "kind": "people", "value": ["lin@example.com"]},
            {"id": "secret", "label": "Secret", "kind": "secret"},
            {"id": "notes", "label": "Notes", "kind": "multiline"}
        ]}))
        .expect("a form")
    }

    fn filling() -> Filling {
        let to = ActionRunParams { action: "new".into(), view: "calendar".into(), ..ActionRunParams::default() };
        Filling::new(form(), to, Some("Send?".into()), NaiveDate::from_ymd_opt(2026, 12, 3).expect("a day"))
    }

    fn key(name: &str) -> Key {
        let typed = (name.chars().count() == 1).then(|| name.chars().next()).flatten();
        Key { name: name.into(), typed, ctrl: false, shift: false }
    }

    fn ctrl_enter() -> Key {
        Key { name: "enter".into(), typed: None, ctrl: true, shift: false }
    }

    fn submitted(asked: Option<Asked>) -> BTreeMap<String, FormValue> {
        match asked {
            Some(Asked::Submit(run)) => run.form.expect("the form's values"),
            other => panic!("not sent: {other:?}"),
        }
    }

    #[test]
    fn a_form_begins_with_what_the_plugin_gave_a_choice_s_first_and_the_day_shown() {
        let filling = filling();
        assert_eq!(filling.held[1], Held::Text("Work".into()), "no value: the first choice");
        assert_eq!(filling.held[2], Held::Text("2026-12-03".into()), "no value: the day shown");
        assert_eq!(filling.held[3], Held::Text("11:00".into()));
        assert!(matches!(&filling.held[4], Held::People(people) if people[0].address == "lin@example.com"));
    }

    #[test]
    fn what_is_needed_is_said_and_nothing_goes_until_it_is_there() {
        let mut filling = filling();
        assert_eq!(filling.key(&ctrl_enter()), Some(Asked::Done), "the title is needed");
        assert_eq!(filling.wrong, Some((0, "Title is needed".into())));
        assert_eq!(filling.key(&key("enter")), Some(Asked::Done));
        assert!(filling.editing);
        assert_eq!(filling.typed("Review"), Asked::Done);
        assert_eq!(filling.wrong, None, "typing in it takes the error away");
        assert_eq!(filling.key(&key("escape")), Some(Asked::Done));
        assert!(!filling.editing, "Esc stops typing, the form stays");
        let values = submitted(filling.key(&ctrl_enter()));
        assert_eq!(values["title"], FormValue::Text("Review".into()));
        assert_eq!(values["calendar"], FormValue::Text("Work".into()));
        assert_eq!(values["people"], FormValue::Many(vec!["lin@example.com".into()]));
        assert_eq!(values["secret"], FormValue::Text(String::new()), "an empty field that is not needed goes empty");
        assert_eq!(filling.key(&key("escape")), Some(Asked::Close), "Esc out of typing closes");
    }

    #[test]
    fn a_day_and_a_time_must_be_written_as_they_are_read() {
        let mut filling = filling();
        filling.held[0] = Held::Text("Review".into());
        filling.held[2] = Held::Text("3 December".into());
        assert_eq!(filling.key(&ctrl_enter()), Some(Asked::Done));
        assert_eq!(
            (filling.at, filling.wrong.clone().map(|(_, why)| why)),
            (2, Some("Date is a day as 2026-12-03".into()))
        );
        filling.held[2] = Held::Text("2026-12-03".into());
        filling.held[3] = Held::Text("25:00".into());
        assert_eq!(filling.key(&ctrl_enter()), Some(Asked::Done));
        assert_eq!(filling.at, 3);
        filling.held[3] = Held::Text("09:05".into());
        assert!(matches!(filling.key(&ctrl_enter()), Some(Asked::Submit(_))));
    }

    const NONE: gpui::Modifiers =
        gpui::Modifiers { control: false, alt: false, shift: false, platform: false, function: false };
    const CTRL: gpui::Modifiers = gpui::Modifiers { control: true, ..NONE };

    /// A key as GPUI gives it: `key_char` is what it types, none for a named key.
    fn stroke(key: &str, key_char: Option<&str>, modifiers: gpui::Modifiers) -> gpui::Keystroke {
        gpui::Keystroke { modifiers, key: key.into(), key_char: key_char.map(str::to_owned) }
    }

    /// A key pressed as the window takes it (`PluginView::key_down`): one let go comes back as its
    /// text, as GPUI gives a key not taken to the input handler (Space's text is a space); one the
    /// form takes comes as a key. What is let go is said.
    fn press(filling: &mut Filling, keys: &gpui::Keystroke) -> bool {
        let key = Key::of(keys);
        let let_go = crate::inbox::keys::types_text(keys) && filling.lets_text_through(&key);
        if let_go {
            let text = keys.key_char.clone().unwrap_or_else(|| " ".to_owned());
            filling.typed(&text);
        } else {
            filling.key(&key);
        }
        let_go
    }

    #[test]
    fn letters_typed_into_a_field_are_let_go_and_come_back_as_text() {
        let mut filling = filling();
        assert!(!press(&mut filling, &stroke("i", Some("i"), NONE)), "i is the form's: writing in the title");
        assert!(filling.editing);
        for (key, typed) in [("a", "a"), ("b", "b"), ("c", "c"), ("x", "X"), ("1", "1"), ("/", "/")] {
            assert!(press(&mut filling, &stroke(key, Some(typed), NONE)), "{typed} is text");
        }
        // Space as each system gives it: on Windows a named key with no character, elsewhere with one.
        assert!(press(&mut filling, &stroke("space", None, NONE)), "Space on Windows");
        assert!(press(&mut filling, &stroke("space", Some(" "), NONE)), "Space elsewhere");
        assert_eq!(filling.held[0], Held::Text("abcX1/  ".into()), "each typed key's text is in the field");
        // The keys that are the form's, while writing, are still taken; a key with Ctrl is not text.
        for (key, typed) in [("enter", None), ("escape", None), ("tab", None), ("backspace", None), ("delete", None)] {
            assert!(
                !crate::inbox::keys::types_text(&stroke(key, typed, NONE))
                    || !filling.lets_text_through(&Key::of(&stroke(key, typed, NONE))),
                "{key}"
            );
        }
        assert!(!press(&mut filling, &stroke("a", Some("a"), CTRL)), "Ctrl+A is not text");
        assert!(!press(&mut filling, &stroke("space", None, CTRL)), "Ctrl+Space is not text");
        assert!(!press(&mut filling, &stroke("backspace", None, NONE)));
        assert!(!press(&mut filling, &stroke("backspace", None, NONE)));
        assert_eq!(filling.held[0], Held::Text("abcX1/".into()), "Backspace takes the last off");
        // Not writing: the letters are the form's keys again, none goes into a field.
        assert!(!press(&mut filling, &stroke("escape", None, NONE)));
        assert!(!filling.editing);
        assert!(!press(&mut filling, &stroke("j", Some("j"), NONE)), "j moves, it is not text");
        assert!(!press(&mut filling, &stroke("space", None, NONE)), "nor is Space");
        assert_eq!((filling.at, filling.held[0].clone()), (1, Held::Text("abcX1/".into())));
    }

    #[test]
    fn keys_move_through_fields_turn_choices_and_days() {
        let mut filling = filling();
        filling.key(&key("j"));
        assert_eq!(filling.at, 1);
        filling.key(&key("l"));
        assert_eq!(filling.held[1], Held::Text("Personal".into()));
        filling.key(&key("l"));
        assert_eq!(filling.held[1], Held::Text("Work".into()), "round");
        filling.key(&key("enter"));
        assert_eq!(
            (filling.held[1].clone(), filling.editing),
            (Held::Text("Personal".into()), false),
            "Enter turns a choice"
        );
        filling.key(&key("j"));
        filling.key(&key("h"));
        assert_eq!(filling.held[2], Held::Text("2026-12-02".into()), "h: the day before");
        for _ in 0..10 {
            filling.key(&key("j"));
        }
        assert_eq!(filling.at, 6, "the last stays the last");
        filling.key(&Key { name: "tab".into(), typed: None, ctrl: false, shift: false });
        assert_eq!(filling.at, 0, "Tab goes round");
        filling.key(&Key { name: "tab".into(), typed: None, ctrl: false, shift: true });
        assert_eq!(filling.at, 6, "Shift+Tab back");
        assert_eq!(filling.key(&key("x")), None, "not the form's");
    }

    #[test]
    fn people_are_found_as_they_are_typed_and_taken_with_enter() {
        let mut filling = filling();
        filling.at = 4;
        filling.key(&key("enter"));
        assert_eq!(filling.typed("al"), Asked::Suggest("al".into()));
        let alex = Person { name: "Alex".into(), address: "alex@example.com".into(), answer: None };
        let alicia = Person { name: "Alicia".into(), address: "alicia@example.com".into(), answer: None };
        filling.offer("a", vec![alicia.clone()]);
        assert!(filling.offered.is_empty(), "an answer for what is no longer typed is let go");
        filling.offer("al", vec![alex, alicia]);
        filling.key(&key("down"));
        filling.key(&key("enter"));
        let Held::People(people) = &filling.held[4] else { panic!("people") };
        assert_eq!(people.iter().map(|person| person.name.as_str()).collect::<Vec<_>>(), ["lin@example.com", "Alicia"]);
        assert!(filling.query.is_empty() && filling.offered.is_empty());
        filling.typed("someone@example.com");
        filling.key(&key("enter"));
        filling.key(&key("backspace"));
        filling.key(&key("backspace"));
        let values = {
            filling.held[0] = Held::Text("x".into());
            submitted(filling.key(&ctrl_enter()))
        };
        assert_eq!(values["people"], FormValue::Many(vec!["lin@example.com".into()]), "Backspace took the last two");
    }

    #[test]
    fn a_value_a_choice_does_not_have_is_shown_and_not_sent() {
        let form: Form = serde_json::from_value(serde_json::json!({"title": "T", "fields": [
            {"id": "c", "label": "Calendar", "kind": "choice", "choices": ["Work"], "value": "Old"},
            {"id": "p", "label": "People", "kind": "people", "required": true}
        ]}))
        .expect("a form");
        let mut filling =
            Filling::new(form, ActionRunParams::default(), None, NaiveDate::from_ymd_opt(2026, 1, 1).expect("a day"));
        assert_eq!(filling.held[0], Held::Text("Old".into()), "as the plugin gave it");
        assert_eq!(filling.key(&ctrl_enter()), Some(Asked::Done));
        assert_eq!(filling.wrong, Some((0, "Calendar is one of Work".into())));
        filling.key(&key("l"));
        assert_eq!(filling.held[0], Held::Text("Work".into()), "turned: into the choices");
        assert_eq!(filling.key(&ctrl_enter()), Some(Asked::Done));
        assert_eq!(filling.wrong, Some((1, "People is needed".into())), "people needed and none");
    }

    #[test]
    fn a_line_field_keeps_to_one_line_and_lines_keep_theirs() {
        let mut filling = filling();
        filling.key(&key("enter"));
        filling.typed("two\nlines");
        assert_eq!(filling.held[0], Held::Text("two lines".into()));
        filling.key(&key("escape"));
        filling.at = 6;
        filling.key(&key("enter"));
        filling.typed("a");
        filling.key(&key("enter"));
        filling.typed("b");
        assert_eq!(filling.held[6], Held::Text("a\nb".into()), "Enter is a new line in lines");
    }
}
