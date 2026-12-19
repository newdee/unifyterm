//! The effects that move (`[effects]`): the cursor going to its new cell
//! with a trail, a mark where it lands after a jump, a light around it, its
//! fading blink, sparks as keys are typed, a light at the window's edge when
//! a command ends, and a picture behind the text that moves.
//!
//! [`Motion::step`] is the whole of it: given the time, where the cursor is
//! and the effects in use, it says what to draw ([`Scene`], as shapes in the
//! window's pixels) and when the next frame is wanted ([`Pace`]). The
//! terminal's painter draws the shapes; nothing here draws, so all of it can
//! be tested without a window.
//!
//! The numbers are the preview page's, where the effects were chosen.

use std::f32::consts::{PI, TAU};
use std::time::{Duration, Instant};

use unifyterm_config::effects::{Background, Blink, Effects, Vfx};

use crate::terminal::{factor, whole};
use crate::theme::{Rgb, Theme};

/// How fast the cursor goes to its new cell: the time it takes to go 63 % of the way, in seconds.
const GLIDE: f32 = 0.055;
/// With the trail on and no glide: how fast the trail's leading corners go. The trailing ones follow.
const LEADING: f32 = 0.012;
const TRAILING: f32 = 0.13;
/// Closer than this to its place (in cells), a corner, or the cursor, is there.
const THERE: f32 = 0.02;
/// How far the cursor must jump for a mark where it lands: columns on its line, or lines.
const JUMP_COLUMNS: f32 = 3.0;
const JUMP_LINES: f32 = 1.0;
/// How long a mark where the cursor lands lasts, and how soon another may come.
const BURST: f32 = 0.6;
const BURST_GAP: Duration = Duration::from_millis(250);
/// A jump this soon after a key is one the key made: only such a jump is marked, not each line a
/// program writes.
const KEY_MADE: Duration = Duration::from_millis(500);
/// The trail's and the light's strength.
const TRAIL_ALPHA: f32 = 0.45;
const GLOW_ALPHA: f32 = 0.5;
/// The light's blur, as a share of a line's height.
const GLOW_BLUR: f32 = 0.6;
/// The fading blink: one fade out and in, how faint it gets, how long it stays after a key, and
/// after how long without a key it stops (shown).
const BLINK_PERIOD: f32 = 1.1;
const BLINK_LOW: f32 = 0.18;
const BLINK_HOLD: f32 = 0.6;
const BLINK_IDLE: f32 = 15.0;
/// The light at the window's edge when a command ends: how long, how deep (pixels), how strong,
/// and the border's width.
const FLASH: f32 = 0.9;
const FLASH_DEPTH: f32 = 22.0;
const FLASH_ALPHA: f32 = 0.26;
const FLASH_BORDER: f32 = 2.0;
const FLASH_BORDER_ALPHA: f32 = 0.7;
/// The note of how the command ended: how long, how long it takes to come and to go, how far from
/// the corner, and how strong its box is.
const TOAST: f32 = 2.0;
const TOAST_IN: f32 = 0.15;
const TOAST_OUT: f32 = 0.4;
const TOAST_MARGIN: f32 = 12.0;
const TOAST_PANEL: f32 = 0.88;
/// Sparks for each key typed, how they fall (pixels a second, squared), and how long they live.
const SPARKS: usize = 7;
const GRAVITY: f32 = 420.0;
const SPARK_LIFE: (f32, f32) = (0.45, 0.8);
const SPARK_SPEED: (f32, f32) = (60.0, 170.0);
/// The most sparks and specks at once: a paste of a thousand characters makes no more.
const MOST_PARTICLES: usize = 400;
/// The most keys of sparks one frame starts.
const MOST_DUE: usize = 3;
/// A frame later than this after the one before (the window was away) moves as far as this.
const LONGEST_STEP: f32 = 0.1;
/// The wait between frames of what moves slowly: the picture behind, the blink.
pub(crate) const SOON: Duration = Duration::from_millis(33);

/// A color and how opaque it is (0 to 1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Tint {
    pub(crate) rgb: Rgb,
    pub(crate) alpha: f32,
}

impl Tint {
    fn of(rgb: Rgb, alpha: f32) -> Self {
        Self { rgb, alpha: alpha.clamp(0.0, 1.0) }
    }
}

/// How a shape is filled.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Fill {
    Solid(Tint),
    /// From `from` to `to` toward `angle` (degrees, as CSS: 0 up, 90 right, 180 down).
    Toward {
        angle: f32,
        from: Tint,
        to: Tint,
    },
}

/// What is drawn, in the window's pixels.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Shape {
    /// A rectangle with corners rounded by `radius`; `border` gives its width and color.
    Rect {
        at: [f32; 2],
        size: [f32; 2],
        radius: f32,
        fill: Fill,
        border: Option<(f32, Tint)>,
    },
    Polygon {
        points: Vec<[f32; 2]>,
        fill: Fill,
    },
    /// A soft light where the rectangle is, blurred by `blur`.
    Glow {
        at: [f32; 2],
        size: [f32; 2],
        radius: f32,
        tint: Tint,
        blur: f32,
    },
    /// A box with `text` in it whose bottom right corner is `corner`.
    Toast {
        corner: [f32; 2],
        text: String,
        tint: Tint,
        panel: Tint,
    },
}

/// When the next frame is wanted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub(crate) enum Pace {
    /// Not for what moves: nothing does.
    #[default]
    Still,
    /// In [`SOON`]: something moves slowly.
    Soon,
    /// The next frame the screen shows: something moves fast.
    Every,
}

/// Where the cursor is drawn and how opaque.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Placed {
    /// Its top left corner, in the window's pixels.
    pub(crate) at: [f32; 2],
    pub(crate) alpha: f32,
    /// It is in its cell, not on the way there.
    pub(crate) landed: bool,
}

/// What to draw for one frame.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Scene {
    /// Behind the text.
    pub(crate) behind: Vec<Shape>,
    /// Over the text, under the cursor.
    pub(crate) under_cursor: Vec<Shape>,
    /// `None`: the cursor as the screen has it.
    pub(crate) cursor: Option<Placed>,
    /// Over everything.
    pub(crate) over: Vec<Shape>,
    pub(crate) pace: Pace,
}

/// What the view is like this frame.
#[derive(Debug, Clone, Copy)]
pub(crate) struct View {
    /// The view: left, top, width, height, in the window's pixels.
    pub(crate) bounds: [f32; 4],
    /// The first cell's top left corner, and a cell's width and height.
    pub(crate) origin: [f32; 2],
    pub(crate) cell: [f32; 2],
    /// The cursor's line, column and cells, when it is shown.
    pub(crate) cursor: Option<(usize, usize, usize)>,
    /// The keys come to this view: the cursor blinks and has its light only then.
    pub(crate) keyboard: bool,
    /// The window is the one in front: the picture behind moves only then.
    pub(crate) window_active: bool,
}

/// How a command ended, for its colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    Worked,
    Failed,
    /// The shell does not say (cmd.exe).
    Unsaid,
}

impl Outcome {
    pub(crate) fn of(exit: Option<i32>) -> Self {
        match exit {
            Some(0) => Self::Worked,
            Some(_) => Self::Failed,
            None => Self::Unsaid,
        }
    }

    /// Its color in `theme`: green, red, the cursor's.
    pub(crate) fn color(self, theme: &Theme) -> Rgb {
        match self {
            Self::Worked => theme.ansi[2],
            Self::Failed => theme.ansi[1],
            Self::Unsaid => theme.cursor,
        }
    }
}

/// The note of how a command ended: `✓ exit 0 · 1.2s`.
pub(crate) fn note(exit: Option<i32>, duration_ms: Option<i64>) -> String {
    let said = match exit {
        Some(0) => "✓ exit 0".to_owned(),
        Some(code) => format!("✗ exit {code}"),
        None => "done".to_owned(),
    };
    match duration_ms.and_then(|ms| u64::try_from(ms).ok()) {
        Some(ms) => format!("{said} · {}", took(Duration::from_millis(ms))),
        None => said,
    }
}

/// A command's time: `0.3s`, `12.4s`, `2m 05s`, `1h 02m`.
fn took(time: Duration) -> String {
    let seconds = time.as_secs();
    match seconds {
        0..60 => format!("{:.1}s", time.as_secs_f32()),
        60..3600 => format!("{}m {:02}s", seconds / 60, seconds % 60),
        _ => format!("{}h {:02}m", seconds / 3600, seconds % 3600 / 60),
    }
}

/// The cursor on its way: where it goes, where it is shown, and the trail's four corners (in cells).
#[derive(Debug, Clone, Copy)]
struct Glide {
    /// The cell it goes to (line, column), and that cell as (column, line).
    cell: (usize, usize),
    target: [f32; 2],
    at: [f32; 2],
    corners: [[f32; 2]; 4],
}

/// A spark, or a speck a mark leaves.
#[derive(Debug, Clone, Copy)]
struct Particle {
    at: [f32; 2],
    velocity: [f32; 2],
    gravity: f32,
    age: f32,
    life: f32,
    size: f32,
    rgb: Rgb,
}

/// A mark where the cursor landed: from where it was to where it is, in pixels.
#[derive(Debug, Clone, Copy)]
struct Burst {
    kind: Vfx,
    from: [f32; 2],
    to: [f32; 2],
    /// The cursor's width and height.
    size: [f32; 2],
    age: f32,
    rgb: Rgb,
}

/// A command's end, shown as a light at the edge and a note.
#[derive(Debug, Clone)]
struct Flash {
    started: Instant,
    outcome: Outcome,
    note: String,
}

/// The state of what moves, in one tab.
#[derive(Debug)]
pub(crate) struct Motion {
    last: Option<Instant>,
    /// The picture behind's time, in seconds: it runs only while the window is in front.
    clock: f32,
    glide: Option<Glide>,
    /// The last key, or the last move of the cursor: the blink waits from then.
    still_since: Option<Instant>,
    /// The last key.
    pressed: Option<Instant>,
    sparks_due: usize,
    particles: Vec<Particle>,
    bursts: Vec<Burst>,
    last_burst: Option<Instant>,
    flash: Option<Flash>,
    rng: fastrand::Rng,
}

impl Default for Motion {
    fn default() -> Self {
        Self::with_rng(fastrand::Rng::new())
    }
}

/// The colors the effects take from the theme.
struct Palette {
    cursor: Rgb,
    background: Rgb,
    sparks: [Rgb; 3],
}

impl Palette {
    fn of(theme: &Theme) -> Self {
        let cursor = theme.cursor;
        Self {
            cursor,
            background: theme.background,
            sparks: [cursor, mix(cursor, theme.foreground, 0.5), mix(cursor, Rgb(255, 255, 255), 0.6)],
        }
    }

    fn spark(&self, rng: &mut fastrand::Rng) -> Rgb {
        self.sparks[rng.usize(..self.sparks.len())]
    }
}

/// `one` and `other` mixed, `share` (0 to 1) of `other`.
fn mix(one: Rgb, other: Rgb, share: f32) -> Rgb {
    let share = share.clamp(0.0, 1.0);
    let channel = |a: u8, b: u8| {
        let mixed = f32::from(a) + (f32::from(b) - f32::from(a)) * share;
        u8::try_from(whole(mixed.round())).unwrap_or(u8::MAX)
    };
    Rgb(channel(one.0, other.0), channel(one.1, other.1), channel(one.2, other.2))
}

/// A random number from `range.0` to `range.1`.
fn between(rng: &mut fastrand::Rng, range: (f32, f32)) -> f32 {
    range.0 + rng.f32() * (range.1 - range.0)
}

/// How far toward its place something goes in `dt` seconds, at `tau` (see [`GLIDE`]).
fn share(dt: f32, tau: f32) -> f32 {
    1.0 - (-dt / tau).exp()
}

/// `at` is at `to`, or so close that it is put there.
fn there(at: [f32; 2], to: [f32; 2]) -> bool {
    (to[0] - at[0]).abs() < THERE && (to[1] - at[1]).abs() < THERE
}

fn toward(at: [f32; 2], to: [f32; 2], share: f32) -> [f32; 2] {
    let moved = [at[0] + (to[0] - at[0]) * share, at[1] + (to[1] - at[1]) * share];
    if there(moved, to) { to } else { moved }
}

/// A cell rectangle's corners, clockwise from the top left: `at` (column, line), `width` cells wide.
fn corners(at: [f32; 2], width: f32) -> [[f32; 2]; 4] {
    let [x, y] = at;
    [[x, y], [x + width, y], [x + width, y + 1.0], [x, y + 1.0]]
}

fn center(corners: &[[f32; 2]; 4]) -> [f32; 2] {
    let sum = corners.iter().fold([0.0, 0.0], |sum, corner| [sum[0] + corner[0], sum[1] + corner[1]]);
    [sum[0] / 4.0, sum[1] / 4.0]
}

impl Motion {
    /// With `rng` for the sparks: a seeded one gives the same sparks every time (the tests).
    pub(crate) fn with_rng(rng: fastrand::Rng) -> Self {
        Self {
            last: None,
            clock: 0.0,
            glide: None,
            still_since: None,
            pressed: None,
            sparks_due: 0,
            particles: Vec::new(),
            bursts: Vec::new(),
            last_burst: None,
            flash: None,
            rng,
        }
    }

    /// A key was pressed: the cursor stays shown a while.
    pub(crate) fn pressed(&mut self, now: Instant) {
        (self.still_since, self.pressed) = (Some(now), Some(now));
    }

    /// Text was typed: sparks at the cursor (when they are on), and it stays shown a while.
    pub(crate) fn typed(&mut self, now: Instant) {
        self.pressed(now);
        self.sparks_due = (self.sparks_due + 1).min(MOST_DUE);
    }

    /// A command ended: the light at the edge and the note.
    pub(crate) fn finished(&mut self, exit: Option<i32>, duration_ms: Option<i64>, now: Instant) {
        self.flash = Some(Flash { started: now, outcome: Outcome::of(exit), note: note(exit, duration_ms) });
    }

    /// What to draw at `now`, and when the next frame is wanted.
    pub(crate) fn step(&mut self, now: Instant, view: &View, effects: Effects, theme: &Theme) -> Scene {
        let dt = self.last.map_or(0.0, |last| now.saturating_duration_since(last).as_secs_f32()).min(LONGEST_STEP);
        self.last = Some(now);
        if !effects.any() {
            *self = Self::with_rng(self.rng.clone());
            return Scene::default();
        }
        let palette = Palette::of(theme);
        let mut scene = Scene::default();
        if effects.background != Background::None {
            if view.window_active {
                self.clock += dt;
                scene.pace = Pace::Soon;
            }
            scene.behind = background(effects.background, view.bounds, self.clock, theme);
        }
        self.cursor(now, dt, view, effects, &palette, &mut scene);
        self.sparks(view, effects, &palette);
        self.particles(dt, &mut scene);
        self.bursts(dt, &mut scene);
        if let Some(flash) = self.flash.as_ref().filter(|_| effects.command_flash) {
            let age = now.saturating_duration_since(flash.started).as_secs_f32();
            if age < TOAST {
                flash_shapes(flash, age, view.bounds, theme, &palette, &mut scene.over);
                scene.pace = scene.pace.max(if age < FLASH { Pace::Every } else { Pace::Soon });
            } else {
                self.flash = None;
            }
        }
        scene
    }

    /// The cursor: where it is on its way, its trail, its light, its blink, a mark after a jump.
    fn cursor(&mut self, now: Instant, dt: f32, view: &View, effects: Effects, palette: &Palette, scene: &mut Scene) {
        let Some((line, column, cells)) = view.cursor else {
            self.glide = None;
            return;
        };
        let (target, width) = ([factor(column), factor(line)], factor(cells.max(1)));
        let cell = (line, column);
        let mut glide = self.glide.unwrap_or(Glide { cell, target, at: target, corners: corners(target, width) });
        if glide.cell != cell {
            let jump = [target[0] - glide.target[0], target[1] - glide.target[1]];
            let far = jump[0].abs() >= JUMP_COLUMNS || jump[1].abs() >= JUMP_LINES;
            let due = self.last_burst.is_none_or(|last| now.saturating_duration_since(last) >= BURST_GAP);
            let made = self.pressed.is_some_and(|key| now.saturating_duration_since(key) <= KEY_MADE);
            if far && due && made && effects.cursor_vfx != Vfx::None {
                self.last_burst = Some(now);
                let pixels = |at: [f32; 2]| {
                    [
                        view.origin[0] + (at[0] + width / 2.0) * view.cell[0],
                        view.origin[1] + (at[1] + 0.5) * view.cell[1],
                    ]
                };
                let burst = Burst {
                    kind: effects.cursor_vfx,
                    from: pixels(glide.at),
                    to: pixels(target),
                    size: [view.cell[0] * width, view.cell[1]],
                    age: 0.0,
                    rgb: palette.cursor,
                };
                self.specks(&burst, palette);
                self.bursts.push(burst);
            }
            (glide.cell, glide.target) = (cell, target);
            self.still_since = Some(now);
        }
        glide.at = if effects.cursor_glide { toward(glide.at, target, share(dt, GLIDE)) } else { target };
        let goal = corners(target, width);
        if effects.cursor_trail {
            let (from, to) = (center(&glide.corners), center(&goal));
            let way = [to[0] - from[0], to[1] - from[1]];
            for (corner, place) in glide.corners.iter_mut().zip(goal) {
                let leads = (place[0] - to[0]) * way[0] + (place[1] - to[1]) * way[1] > 0.0;
                let tau = match (leads, effects.cursor_glide) {
                    (true, true) => GLIDE,
                    (true, false) => LEADING,
                    (false, _) => TRAILING,
                };
                *corner = toward(*corner, place, share(dt, tau));
            }
        } else {
            glide.corners = goal;
        }
        let pixels = |at: [f32; 2]| [view.origin[0] + at[0] * view.cell[0], view.origin[1] + at[1] * view.cell[1]];
        let landed = there(glide.at, target);
        let trailing = !glide.corners.iter().zip(goal).all(|(corner, place)| there(*corner, place));
        if !landed || trailing {
            scene.pace = Pace::Every;
        }
        let alpha = self.blink(now, effects, view, scene);
        if trailing {
            let points = glide.corners.iter().map(|corner| pixels(*corner)).collect();
            scene
                .under_cursor
                .push(Shape::Polygon { points, fill: Fill::Solid(Tint::of(palette.cursor, TRAIL_ALPHA * alpha)) });
        }
        let placed = Placed { at: pixels(glide.at), alpha, landed };
        if effects.cursor_glow && view.keyboard {
            scene.under_cursor.push(Shape::Glow {
                at: placed.at,
                size: [view.cell[0] * width, view.cell[1]],
                radius: 2.0,
                tint: Tint::of(palette.cursor, GLOW_ALPHA * alpha),
                blur: view.cell[1] * GLOW_BLUR,
            });
        }
        scene.cursor = Some(placed);
        self.glide = Some(glide);
    }

    /// How opaque the cursor is now: it fades out and in while it waits, but not right after a
    /// key or a move, and not once nothing has been typed for long.
    fn blink(&self, now: Instant, effects: Effects, view: &View, scene: &mut Scene) -> f32 {
        if effects.cursor_blink != Blink::Fade || !view.keyboard {
            return 1.0;
        }
        let Some(since) = self.still_since.map(|at| now.saturating_duration_since(at).as_secs_f32()) else {
            return 1.0;
        };
        if since >= BLINK_IDLE {
            return 1.0;
        }
        scene.pace = scene.pace.max(Pace::Soon);
        if since < BLINK_HOLD {
            return 1.0;
        }
        let phase = (since - BLINK_HOLD) / BLINK_PERIOD;
        BLINK_LOW + (1.0 - BLINK_LOW) * (0.5 + 0.5 * (TAU * phase).cos())
    }

    /// The sparks of the keys typed since the last frame, from the cursor.
    fn sparks(&mut self, view: &View, effects: Effects, palette: &Palette) {
        let due = std::mem::take(&mut self.sparks_due);
        let Some(glide) = self.glide.filter(|_| effects.typing_sparks) else { return };
        let at = [view.origin[0] + glide.at[0] * view.cell[0], view.origin[1] + (glide.at[1] + 0.5) * view.cell[1]];
        for _ in 0..due * SPARKS {
            // Up, and to the sides: a fan of 216 degrees.
            let angle = -PI / 2.0 + (self.rng.f32() - 0.5) * PI * 1.2;
            let speed = between(&mut self.rng, SPARK_SPEED);
            let particle = Particle {
                at,
                velocity: [angle.cos() * speed, angle.sin() * speed],
                gravity: GRAVITY,
                age: 0.0,
                life: between(&mut self.rng, SPARK_LIFE),
                size: between(&mut self.rng, (1.5, 3.0)),
                rgb: palette.spark(&mut self.rng),
            };
            self.particles.push(particle);
        }
    }

    /// The specks a mark leaves along the way, as it starts.
    fn specks(&mut self, burst: &Burst, palette: &Palette) {
        let (count, speed, gravity, life, size) = match burst.kind {
            Vfx::Pixiedust => (18, (20.0, 60.0), -15.0, (0.5, 1.0), (1.0, 2.2)),
            Vfx::Railgun => (14, (60.0, 180.0), 0.0, (0.3, 0.55), (1.0, 2.0)),
            Vfx::Torpedo => (12, (0.0, 25.0), 0.0, (0.5, 0.8), (1.5, 3.0)),
            Vfx::None | Vfx::Ripple | Vfx::Sonicboom | Vfx::Wireframe => return,
        };
        let way = [burst.to[0] - burst.from[0], burst.to[1] - burst.from[1]];
        let length = way[0].hypot(way[1]).max(1.0);
        let across = [-way[1] / length, way[0] / length];
        for _ in 0..count {
            let along = self.rng.f32();
            let at = [burst.from[0] + way[0] * along, burst.from[1] + way[1] * along];
            let speed = between(&mut self.rng, speed);
            let velocity = match burst.kind {
                // Thrown to either side of the beam.
                Vfx::Railgun => {
                    let which_way = if self.rng.bool() { 1.0 } else { -1.0 };
                    [across[0] * speed * which_way, across[1] * speed * which_way]
                }
                // Up, drifting.
                Vfx::Pixiedust => [between(&mut self.rng, (-15.0, 15.0)), -speed],
                _ => {
                    let angle = self.rng.f32() * TAU;
                    [angle.cos() * speed, angle.sin() * speed]
                }
            };
            let particle = Particle {
                at,
                velocity,
                gravity,
                age: 0.0,
                life: between(&mut self.rng, life),
                size: between(&mut self.rng, size),
                rgb: palette.spark(&mut self.rng),
            };
            self.particles.push(particle);
        }
    }

    fn particles(&mut self, dt: f32, scene: &mut Scene) {
        for particle in &mut self.particles {
            particle.age += dt;
            particle.velocity[1] += particle.gravity * dt;
            particle.at[0] += particle.velocity[0] * dt;
            particle.at[1] += particle.velocity[1] * dt;
        }
        self.particles.retain(|particle| particle.age < particle.life);
        let extra = self.particles.len().saturating_sub(MOST_PARTICLES);
        self.particles.drain(..extra);
        for particle in &self.particles {
            let half = particle.size / 2.0;
            scene.over.push(Shape::Rect {
                at: [particle.at[0] - half, particle.at[1] - half],
                size: [particle.size, particle.size],
                radius: half,
                fill: Fill::Solid(Tint::of(particle.rgb, 1.0 - particle.age / particle.life)),
                border: None,
            });
        }
        if !self.particles.is_empty() {
            scene.pace = Pace::Every;
        }
    }

    fn bursts(&mut self, dt: f32, scene: &mut Scene) {
        for burst in &mut self.bursts {
            burst.age += dt;
        }
        self.bursts.retain(|burst| burst.age < BURST);
        for burst in &self.bursts {
            burst_shapes(burst, &mut scene.over);
        }
        if !self.bursts.is_empty() {
            scene.pace = Pace::Every;
        }
    }
}

/// A ring around `center` of `radius`, its line `width` wide.
fn ring(center: [f32; 2], radius: f32, width: f32, tint: Tint) -> Shape {
    let radius = radius.max(width);
    Shape::Rect {
        at: [center[0] - radius, center[1] - radius],
        size: [radius * 2.0, radius * 2.0],
        radius,
        fill: Fill::Solid(Tint::of(tint.rgb, 0.0)),
        border: Some((width, tint)),
    }
}

/// A beam from `from` (`from_width` wide) to `to` (`to_width` wide).
fn beam(from: [f32; 2], to: [f32; 2], widths: (f32, f32), tint: Tint) -> Option<Shape> {
    let way = [to[0] - from[0], to[1] - from[1]];
    let length = way[0].hypot(way[1]);
    if length < 1.0 {
        return None;
    }
    let across = [-way[1] / length, way[0] / length];
    let side = |at: [f32; 2], width: f32, sign: f32| {
        [at[0] + across[0] * width / 2.0 * sign, at[1] + across[1] * width / 2.0 * sign]
    };
    let points =
        vec![side(from, widths.0, 1.0), side(to, widths.1, 1.0), side(to, widths.1, -1.0), side(from, widths.0, -1.0)];
    Some(Shape::Polygon { points, fill: Fill::Solid(tint) })
}

fn burst_shapes(burst: &Burst, shapes: &mut Vec<Shape>) {
    let k = (burst.age / BURST).clamp(0.0, 1.0);
    let fade = (1.0 - k) * (1.0 - k);
    let height = burst.size[1];
    match burst.kind {
        Vfx::Ripple => {
            for (delay, strength) in [(0.0, 0.6), (0.12, 0.4)] {
                let k = ((burst.age - delay) / (BURST - delay)).clamp(0.0, 1.0);
                let tint = Tint::of(burst.rgb, strength * (1.0 - k) * (1.0 - k));
                shapes.push(ring(burst.to, height * (0.4 + 2.2 * k), 2.0, tint));
            }
        }
        Vfx::Sonicboom => {
            let spread = 1.0 - (1.0 - k) * (1.0 - k);
            shapes.push(ring(
                burst.to,
                height * (0.3 + 3.2 * spread),
                3.0 * (1.0 - k) + 0.5,
                Tint::of(burst.rgb, 0.7 * (1.0 - k)),
            ));
        }
        Vfx::Wireframe => {
            let grow = height * 1.2 * k;
            let at = [burst.to[0] - burst.size[0] / 2.0 - grow, burst.to[1] - height / 2.0 - grow];
            shapes.push(Shape::Rect {
                at,
                size: [burst.size[0] + grow * 2.0, height + grow * 2.0],
                radius: 2.0,
                fill: Fill::Solid(Tint::of(burst.rgb, 0.0)),
                border: Some((1.5, Tint::of(burst.rgb, 0.8 * (1.0 - k)))),
            });
        }
        Vfx::Railgun => shapes.extend(beam(burst.from, burst.to, (1.0, 2.0), Tint::of(burst.rgb, 0.8 * fade))),
        Vfx::Torpedo => {
            shapes.extend(beam(
                burst.from,
                burst.to,
                (0.0, height * 0.5 * (1.0 - k)),
                Tint::of(burst.rgb, 0.55 * (1.0 - k)),
            ));
        }
        Vfx::Pixiedust | Vfx::None => {}
    }
}

/// The light at the edge and the note of a command's end, `age` seconds after it.
fn flash_shapes(flash: &Flash, age: f32, bounds: [f32; 4], theme: &Theme, palette: &Palette, shapes: &mut Vec<Shape>) {
    let [x, y, w, h] = bounds;
    let rgb = flash.outcome.color(theme);
    if age < FLASH {
        let spent = age / FLASH;
        let fade = (1.0 - spent) * (1.0 - spent);
        let (clear, lit) = (Tint::of(rgb, 0.0), Tint::of(rgb, FLASH_ALPHA * fade));
        let depth = FLASH_DEPTH.min(w / 2.0).min(h / 2.0);
        let edges = [
            ([x, y], [w, depth], 0.0),
            ([x + w - depth, y], [depth, h], 90.0),
            ([x, y + h - depth], [w, depth], 180.0),
            ([x, y], [depth, h], 270.0),
        ];
        for (at, size, angle) in edges {
            shapes.push(Shape::Rect {
                at,
                size,
                radius: 0.0,
                fill: Fill::Toward { angle, from: clear, to: lit },
                border: None,
            });
        }
        shapes.push(Shape::Rect {
            at: [x, y],
            size: [w, h],
            radius: 0.0,
            fill: Fill::Solid(clear),
            border: Some((FLASH_BORDER, Tint::of(rgb, FLASH_BORDER_ALPHA * fade))),
        });
    }
    let shown = (age / TOAST_IN).min(1.0) * ((TOAST - age) / TOAST_OUT).clamp(0.0, 1.0);
    shapes.push(Shape::Toast {
        corner: [x + w - TOAST_MARGIN, y + h - TOAST_MARGIN],
        text: flash.note.clone(),
        tint: Tint::of(rgb, shown),
        panel: Tint::of(palette.background, TOAST_PANEL * shown),
    });
}

/// The picture behind the text at `t` seconds, over `bounds`, in the theme's colors.
pub(crate) fn background(kind: Background, bounds: [f32; 4], t: f32, theme: &Theme) -> Vec<Shape> {
    match kind {
        Background::None => Vec::new(),
        Background::Aurora => aurora(bounds, t, [theme.ansi[2], theme.ansi[6], theme.ansi[5]]),
        Background::Space => space(bounds, t, theme),
        Background::Ember => ember(bounds, t, [theme.cursor, theme.ansi[3], theme.ansi[1]]),
    }
}

/// The aurora's bands: where (share of the height), how far they wave, how thick, how long the
/// bend are (radians a pixel), how fast they go (radians a second).
const AURORA: [(f32, f32, f32, f32, f32); 3] =
    [(0.30, 0.07, 0.17, 0.0042, 0.35), (0.44, 0.09, 0.12, 0.0031, -0.27), (0.20, 0.05, 0.10, 0.0055, 0.22)];
/// Every this many pixels, a point of a band's edge.
const AURORA_STEP: f32 = 16.0;
const AURORA_ALPHA: f32 = 0.30;

fn aurora(bounds: [f32; 4], t: f32, colors: [Rgb; 3]) -> Vec<Shape> {
    let [left, top, w, h] = bounds;
    AURORA
        .iter()
        .zip(colors)
        .map(|(&(place, wave, thick, bend, speed), rgb)| {
            let (mut upper, mut lower) = (Vec::new(), Vec::new());
            let mut along = 0.0_f32;
            loop {
                let middle = h * (place + wave * (bend * along + speed * t).sin())
                    + h * wave * 0.35 * (bend * 2.3 * along - speed * t * 1.7).sin();
                let thickness = h * thick * (0.65 + 0.35 * (bend * 0.6 * along + speed * t * 1.3 + 1.0).sin());
                upper.push([left + along, top + middle - thickness]);
                lower.push([left + along, top + middle]);
                if along >= w {
                    break;
                }
                along = (along + AURORA_STEP).min(w);
            }
            lower.reverse();
            upper.extend(lower);
            Shape::Polygon {
                points: upper,
                fill: Fill::Toward { angle: 180.0, from: Tint::of(rgb, 0.0), to: Tint::of(rgb, AURORA_ALPHA) },
            }
        })
        .collect()
}

/// The stars: one for this many square pixels, at most this many; their seed.
const STAR_ROOM: f32 = 2600.0;
const MOST_STARS: usize = 1500;
const STARS_SEED: u64 = 0x5eed_57a2;
/// The three layers' speeds (pixels a second), sizes and strengths.
const STAR_LAYERS: [(f32, f32, f32); 3] = [(3.0, 1.0, 0.35), (8.0, 1.5, 0.55), (16.0, 2.2, 0.85)];
/// A falling star comes once in each stretch of this many seconds, for this long.
const FALLING_EVERY: f32 = 7.5;
const FALLING: f32 = 0.9;

fn space(bounds: [f32; 4], t: f32, theme: &Theme) -> Vec<Shape> {
    let [left, top, w, h] = bounds;
    let mut shapes = Vec::new();
    // Two faint clouds, drifting a little.
    for (place, size, rgb, alpha) in
        [([0.25, 0.35], [0.5, 0.3], theme.ansi[4], 0.07), ([0.7, 0.65], [0.45, 0.28], theme.ansi[5], 0.06)]
    {
        let drift = 0.02 * (t * 0.05 + place[0] * 5.0).sin();
        shapes.push(Shape::Glow {
            at: [left + w * (place[0] + drift - size[0] / 2.0), top + h * (place[1] - size[1] / 2.0)],
            size: [w * size[0], h * size[1]],
            radius: h * size[1] / 2.0,
            tint: Tint::of(rgb, alpha),
            blur: h * 0.15,
        });
    }
    let mut rng = fastrand::Rng::with_seed(STARS_SEED);
    let count = whole(w * h / STAR_ROOM).min(MOST_STARS);
    for index in 0..count {
        let (speed, size, strength) = STAR_LAYERS[index % STAR_LAYERS.len()];
        let (across, down, phase, rate) = (rng.f32(), rng.f32(), rng.f32() * TAU, 0.5 + rng.f32() * 1.5);
        let alpha = strength * (0.75 + 0.25 * (t * rate + phase).sin());
        shapes.push(Shape::Rect {
            at: [left + (across * w - speed * t).rem_euclid(w.max(1.0)), top + down * h],
            size: [size, size],
            radius: size / 2.0,
            fill: Fill::Solid(Tint::of(theme.foreground, alpha)),
            border: None,
        });
    }
    let stretch = whole(t / FALLING_EVERY);
    let mut rng = fastrand::Rng::with_seed(STARS_SEED ^ u64::try_from(stretch).unwrap_or(0));
    let (delay, from) = (rng.f32() * (FALLING_EVERY - FALLING), [w * (0.2 + 0.8 * rng.f32()), h * 0.4 * rng.f32()]);
    let into = t.rem_euclid(FALLING_EVERY) - delay;
    if (0.0..FALLING).contains(&into) {
        let spent = into / FALLING;
        let length = w.min(h) * 0.35;
        let way = [-0.87 * length, 0.5 * length];
        let head = [left + from[0] + way[0] * spent, top + from[1] + way[1] * spent];
        let tail = [head[0] - way[0] * 0.3, head[1] - way[1] * 0.3];
        shapes.extend(beam(tail, head, (0.0, 2.0), Tint::of(theme.foreground, 0.9 * (1.0 - spent))));
    }
    shapes
}

/// The embers: how many, their seed, how fast they rise (pixels a second), how strong the glow
/// at the bottom is and how high it reaches (share of the height).
const EMBERS: usize = 70;
const EMBERS_SEED: u64 = 0x0e3b_e125;
const EMBER_SPEED: (f32, f32) = (14.0, 48.0);
const HEAT_ALPHA: f32 = 0.16;
const HEAT: f32 = 0.3;

fn ember(bounds: [f32; 4], t: f32, colors: [Rgb; 3]) -> Vec<Shape> {
    let [left, top, w, h] = bounds;
    let heat = Tint::of(colors[0], HEAT_ALPHA);
    let mut shapes = vec![Shape::Rect {
        at: [left, top + h * (1.0 - HEAT)],
        size: [w, h * HEAT],
        radius: 0.0,
        fill: Fill::Toward { angle: 0.0, from: heat, to: Tint::of(heat.rgb, 0.0) },
        border: None,
    }];
    let mut rng = fastrand::Rng::with_seed(EMBERS_SEED);
    let rise = h * 1.1;
    for _ in 0..EMBERS {
        let (x, speed, sway, rate) =
            (rng.f32(), between(&mut rng, EMBER_SPEED), between(&mut rng, (6.0, 20.0)), between(&mut rng, (0.3, 1.0)));
        let (phase, size, offset, rgb) =
            (rng.f32() * TAU, between(&mut rng, (1.0, 2.5)), rng.f32(), colors[rng.usize(..3)]);
        let risen = (t * speed + offset * rise).rem_euclid(rise.max(1.0));
        let up = risen / rise.max(1.0);
        let alpha = 0.85 * (1.0 - up).powf(1.5) * (0.7 + 0.3 * (t * 7.0 + phase).sin());
        shapes.push(Shape::Rect {
            at: [left + x * w + sway * (t * rate * TAU + phase).sin(), top + h - risen],
            size: [size, size],
            radius: size / 2.0,
            fill: Fill::Solid(Tint::of(rgb, alpha)),
            border: None,
        });
    }
    shapes
}

#[cfg(test)]
mod tests;
