//! The wordmark over the window after signing in, while the library loads.
//! The same movements and times as Android's ui/Splash.kt.
use std::f32::consts::PI;
use std::time::Instant;

use iced::widget::canvas::{self, Frame, Geometry, Path};
use iced::widget::{container, mouse_area};
use iced::{
    mouse, Background, Color, Element, Length, Point, Rectangle, Renderer, Size, Theme, Vector,
};

use super::{ease, style};

/// Seconds, like the rest. On the way to the library it stays at least this long, so the letters all land.
const HOLD: f32 = 1.5;
/// While a big library still loads, a dip in brightness runs through the letters, then rests.
const WAVE: f32 = 1.6;
/// The letters come in one after the other: V, A, L, O.
const STAGGER: f32 = 0.13;
const LAND: f32 = 0.75;
const DIP: f32 = 0.7;
/// Leaving for the library, and the plain fade for everything else.
const LEAVE: f32 = 0.75;
const FADE: f32 = 0.35;
/// The longest step between two frames: when the library arriving holds the
/// app up, the letters wait rather than jump.
const STEP: f32 = 0.05;

const SVG: &str = include_str!("../../../../packaging/valo-text-white.svg");
/// The SVG's own size, which the positions here are in.
const WORD: Size = Size::new(726.0, 230.0);
/// Where V, A, L and O are among the SVG's outlines.
const ORDER: [usize; 4] = [2, 3, 1, 0];
/// Where each letter starts: V, A and L slide along their own slant, O rolls in.
const FROM: [Vector; 4] = [
    Vector::new(-150.0, -300.0),
    Vector::new(-150.0, 300.0),
    Vector::new(-150.0, -300.0),
    Vector::new(420.0, 0.0),
];
/// Radians.
const ROLL: f32 = 220.0 * PI / 180.0;
const O_CENTER: Point = Point::new(611.0, 115.0);
/// The opening in the A, which the way out flies through.
const A_OPENING: Point = Point::new(328.0, 112.0);

/// A letter's outline: its first point, then curves (two handles and an end each).
type Letter = Vec<Point>;

/// The SVG's outlines, which are all one M, then C's.
fn letters() -> [Letter; 4] {
    let d = SVG.split(" d=\"").nth(1).unwrap_or_default();
    let d = d.split('"').next().unwrap_or_default();
    let outlines: Vec<Letter> = d
        .split('M')
        .skip(1)
        .map(|o| {
            let n: Vec<f32> = o
                .split(['C', 'Z', ' ', '\n'])
                .filter_map(|n| n.parse().ok())
                .collect();
            n.as_chunks()
                .0
                .iter()
                .map(|&[x, y]| Point::new(x, y))
                .collect()
        })
        .collect();
    ORDER.map(|i| outlines.get(i).cloned().unwrap_or_default())
}

/// How far `x` is from `from` to `to`, 0 to 1.
fn part(x: f32, from: f32, to: f32) -> f32 {
    ((x - from) / (to - from)).clamp(0.0, 1.0)
}

/// A little past its place, then back: cubic-bezier(0.2, 1.2, 0.35, 1).
fn land(t: f32) -> f32 {
    let curve = |a: f32, b: f32, s: f32| {
        3.0 * (1.0 - s).powi(2) * s * a + 3.0 * (1.0 - s) * s * s * b + s.powi(3)
    };
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..20 {
        let s = (lo + hi) / 2.0;
        if curve(0.2, 0.35, s) < t {
            lo = s;
        } else {
            hi = s;
        }
    }
    curve(1.2, 1.0, hi)
}

pub struct Splash {
    last: Instant,
    /// How long it has been up; the times below are on this clock.
    clock: f32,
    /// When the latest dip in brightness began.
    wave: Option<f32>,
    /// When it started leaving, and whether through the A (else it just fades).
    leaving: Option<(f32, bool)>,
    letters: [Letter; 4],
}

impl Splash {
    pub fn new() -> Self {
        Self {
            last: Instant::now(),
            clock: 0.0,
            wave: None,
            leaving: None,
            letters: letters(),
        }
    }

    /// `ready`: the page underneath has loaded; `hold`: it's the library,
    /// so stay up for HOLD first (an error shows straight away). False once
    /// it has gone.
    pub fn tick(&mut self, ready: bool, hold: bool) -> bool {
        let now = Instant::now();
        self.clock += (now - self.last).as_secs_f32().min(STEP);
        self.last = now;
        self.step(ready, hold)
    }

    fn step(&mut self, ready: bool, hold: bool) -> bool {
        if let Some((t, through)) = self.leaving {
            return self.clock - t < if through { LEAVE } else { FADE };
        }
        let held = self.clock >= HOLD;
        if ready && (!hold || held) {
            self.leaving = Some((self.clock, hold && !ease::still()));
        } else if !ready && held && self.wave.is_none_or(|w| self.clock >= w + WAVE) {
            self.wave = Some(self.clock);
        }
        true
    }

    /// Over the whole window, `size` big; it swallows clicks meant for the page.
    pub fn view<'a, M: Clone + 'a>(&self, size: Size, swallow: M) -> Element<'a, M> {
        let secs = |t: f32| self.clock - t;
        let (out, fade) = match self.leaving {
            Some((t, true)) => ((secs(t) / LEAVE).min(1.0), 1.0),
            Some((t, false)) => (0.0, 1.0 - (secs(t) / FADE).min(1.0)),
            None => (0.0, 1.0),
        };
        let bg = style::BG().scale_alpha(fade * (1.0 - part(out, 0.5, 0.9)));
        // a small step back, then faster and faster through the A
        let rush = part(out, 0.25, 1.0);
        let zoom =
            (1.0 - 0.12 * (PI / 2.0 * part(out, 0.0, 0.25)).sin()) * (3.6 * rush * rush).exp();
        let shown = fade * (1.0 - part(out, 0.75, 1.0));

        let unit = (size.width * 0.32).clamp(180.0, 360.0) / WORD.width;
        let mut word = Vec::with_capacity(4);
        for (i, letter) in self.letters.iter().enumerate() {
            let late = i as f32 * STAGGER;
            let (t, dip) = if ease::still() {
                (1.0, 0.0)
            } else {
                let dip = self.wave.map_or(0.0, |w| part(secs(w) - late, 0.0, DIP));
                (part(self.clock - late, 0.0, LAND), (PI * dip).sin())
            };
            let away = 1.0 - land(t);
            let (sin, cos) = if i == 3 {
                (ROLL * away).sin_cos()
            } else {
                (0.0, 1.0)
            };
            let place = |p: &Point| {
                let r = *p - O_CENTER;
                let p = O_CENTER
                    + Vector::new(r.x * cos - r.y * sin, r.x * sin + r.y * cos)
                    + FROM[i] * away;
                let p = A_OPENING + (p - A_OPENING) * zoom;
                Point::new(
                    size.width / 2.0 + (p.x - WORD.width / 2.0) * unit,
                    size.height / 2.0 + (p.y - WORD.height / 2.0) * unit,
                )
            };
            let alpha = shown * part(t, 0.0, 0.3) * (1.0 - 0.65 * dip);
            word.push((letter.iter().map(place).collect(), alpha));
        }
        mouse_area(
            container(
                canvas::Canvas::new(Word(word))
                    .width(Length::Fill)
                    .height(Length::Fill),
            )
            .style(move |_| container::Style {
                background: Some(Background::Color(bg)),
                ..container::Style::default()
            }),
        )
        .on_press(swallow)
        .into()
    }
}

/// The letters where they are this frame, and how visible each is.
struct Word(Vec<(Letter, f32)>);

impl<M> canvas::Program<M> for Word {
    type State = ();

    fn draw(
        &self,
        _: &(),
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut f = Frame::new(renderer, bounds.size());
        for (letter, alpha) in &self.0 {
            let Some((first, curves)) = letter.split_first() else {
                continue;
            };
            let path = Path::new(|b| {
                b.move_to(*first);
                for &[a, c, end] in curves.as_chunks().0 {
                    b.bezier_curve_to(a, c, end);
                }
                b.close();
            });
            // dark on the light page
            let color: Color = style::TEXT();
            f.fill(&path, color.scale_alpha(*alpha));
        }
        vec![f.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wordmark_has_its_letters_in_reading_order() {
        let word = letters();
        let left = |l: &Letter| l.iter().map(|p| p.x).fold(f32::MAX, f32::min);
        for l in &word {
            assert!(l.len() > 12 && l.len() % 3 == 1);
        }
        assert!(word.windows(2).all(|w| left(&w[0]) < left(&w[1])));
    }

    #[test]
    fn stays_until_the_letters_land_but_not_for_an_error() {
        let mut s = Splash::new();
        assert!(s.step(true, true) && s.leaving.is_none());
        s.clock = HOLD;
        assert!(s.step(false, true) && s.wave.is_some() && s.leaving.is_none());
        assert!(s.step(true, true) && s.leaving.is_some());
        s.clock += LEAVE;
        assert!(!s.step(true, true));

        let mut s = Splash::new();
        assert!(s.step(true, false));
        assert_eq!(s.leaving, Some((0.0, false)));
    }

    #[test]
    fn letters_land_in_their_place() {
        assert!(land(0.0).abs() < 0.001 && (land(1.0) - 1.0).abs() < 0.001);
        assert!(land(0.5) > 1.0);
    }
}
