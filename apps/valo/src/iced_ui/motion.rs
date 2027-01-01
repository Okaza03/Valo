//! Movement around other widgets: the mouse wheel glides instead of jumping,
//! and a page or dialog slides in when it opens.
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::advanced::{overlay, renderer, Clipboard, Renderer as _, Shell};
use iced::time::{Duration, Instant};
use iced::{
    keyboard, mouse, window, Color, Element, Event, Length, Rectangle, Renderer, Size, Theme,
    Vector,
};

use super::ease;

/// One notch of the wheel, in the 60-pixel lines Iced scrolls by: 100 pixels, like a browser.
const NOTCH: f32 = 100.0 / 60.0;
/// The glide covers about two thirds of what's left in this time, in seconds.
const GLIDE: f32 = 0.07;
/// Less than this left (half a pixel): done.
const DONE: f32 = 0.5 / 60.0;
/// How long a page takes to come in, and from how far below.
const ENTER: Duration = Duration::from_millis(380);
const RISE: f32 = 36.0;

enum What {
    Glide,
    /// A new `key` starts it over; `cover`: fades in from this colour too.
    Enter {
        key: String,
        cover: Option<Color>,
    },
}

pub struct Motion<'a, Message> {
    content: Element<'a, Message>,
    what: What,
}

/// The wheel glides in everything that scrolls in `content`.
pub fn glide<'a, Message>(content: impl Into<Element<'a, Message>>) -> Motion<'a, Message> {
    Motion {
        content: content.into(),
        what: What::Glide,
    }
}

/// `content` slides up into place when it first shows, and for each new `key`.
pub fn enter<'a, Message>(
    key: String,
    cover: Option<Color>,
    content: impl Into<Element<'a, Message>>,
) -> Motion<'a, Message> {
    Motion {
        content: content.into(),
        what: What::Enter { key, cover },
    }
}

struct State {
    /// Still to scroll, in lines.
    left: Vector,
    last: Instant,
    modifiers: keyboard::Modifiers,
    key: String,
    /// When the page was first drawn: loading it mustn't eat the movement.
    since: Option<Instant>,
    entering: bool,
}

/// The part of `left` to scroll after `dt` seconds.
fn step(left: Vector, dt: f32) -> Vector {
    if left.x.abs().max(left.y.abs()) < DONE {
        return left;
    }
    left * (1.0 - (-dt / GLIDE).exp())
}

impl State {
    fn wheel(&mut self, x: f32, y: f32) {
        // turning back stops at once
        if self.left.x * x < 0.0 || self.left.y * y < 0.0 {
            self.left = Vector::ZERO;
        }
        if self.left == Vector::ZERO {
            // a frame's worth straight away
            self.last = Instant::now() - Duration::from_millis(16);
        }
        self.left += Vector::new(x, y) * NOTCH;
    }

    /// How far in the page is, 0 to 1.
    fn come(&self) -> f32 {
        match self.since {
            _ if !self.entering || ease::still() => 1.0,
            Some(t) => ease::progress(t, ENTER, Instant::now()),
            None => 0.0,
        }
    }
}

impl<Message> Widget<Message, Theme, Renderer> for Motion<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        let (key, entering) = match &self.what {
            What::Glide => (String::new(), false),
            What::Enter { key, .. } => (key.clone(), true),
        };
        tree::State::new(State {
            left: Vector::ZERO,
            last: Instant::now(),
            modifiers: keyboard::Modifiers::default(),
            key,
            since: None,
            entering,
        })
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        if let What::Enter { key, .. } = &self.what {
            let st = tree.state.downcast_mut::<State>();
            if st.key != *key {
                st.key.clone_from(key);
                st.since = None;
                st.entering = true;
            }
        }
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let st = tree.state.downcast_mut::<State>();
        let gliding = matches!(self.what, What::Glide) && !ease::still();
        match event {
            Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => st.modifiers = *m,
            // touchpads send pixels, which are smooth already; Ctrl and the wheel
            // turn through a list's choices, a notch each
            Event::Mouse(mouse::Event::WheelScrolled {
                delta: mouse::ScrollDelta::Lines { x, y },
            }) if gliding && !st.modifiers.command() => {
                st.wheel(*x, *y);
                shell.request_redraw();
                return;
            }
            _ => {}
        }
        let mut scroll = None;
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            if st.entering {
                let since = *st.since.get_or_insert(*now);
                st.entering = !ease::still() && now.saturating_duration_since(since) < ENTER;
                // one more once it's there, for its last step
                shell.request_redraw();
            }
            if st.left != Vector::ZERO {
                let dt = now.saturating_duration_since(st.last).as_secs_f32();
                let by = step(st.left, dt.min(0.05));
                st.left -= by;
                st.last = *now;
                scroll = Some(by);
            }
        }
        let content = self.content.as_widget_mut();
        let child = &mut tree.children[0];
        content.update(
            child, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
        // after the redraw itself: what scrolls keeps the event from the rest
        if let Some(by) = scroll {
            let event = Event::Mouse(mouse::Event::WheelScrolled {
                delta: mouse::ScrollDelta::Lines { x: by.x, y: by.y },
            });
            content.update(
                child, &event, layout, cursor, renderer, clipboard, shell, viewport,
            );
            shell.request_redraw();
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let come = tree.state.downcast_ref::<State>().come();
        let child = &tree.children[0];
        let content = self.content.as_widget();
        let What::Enter { cover, .. } = &self.what else {
            return content.draw(child, renderer, theme, style, layout, cursor, viewport);
        };
        if come >= 1.0 {
            return content.draw(child, renderer, theme, style, layout, cursor, viewport);
        }
        let Some(seen) = layout.bounds().intersection(viewport) else {
            return;
        };
        let moved = Vector::new(0.0, (1.0 - come) * RISE);
        // what scrolls clips itself to this: moved down, it would cover the status line
        let visible = seen - moved;
        let inside = |r: &mut Renderer| {
            r.with_translation(moved, |r| {
                content.draw(child, r, theme, style, layout, cursor, &visible);
            });
        };
        let Some(cover) = cover else {
            return inside(renderer);
        };
        renderer.with_layer(seen, inside);
        renderer.with_layer(seen, |r| {
            r.fill_quad(
                renderer::Quad {
                    bounds: seen,
                    ..renderer::Quad::default()
                },
                cover.scale_alpha(1.0 - come),
            );
        });
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message: 'a> From<Motion<'a, Message>> for Element<'a, Message> {
    fn from(m: Motion<'a, Message>) -> Self {
        Element::new(m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notch_glides_all_the_way_and_stops() {
        let mut left = Vector::new(0.0, -NOTCH);
        let (mut sum, mut frames) = (0.0, 0);
        while left != Vector::ZERO {
            let by = step(left, 1.0 / 60.0);
            assert!(by.y < 0.0 && by.y > -NOTCH / 3.0);
            left -= by;
            sum += by.y;
            frames += 1;
            assert!(frames < 60);
        }
        assert!((sum + NOTCH).abs() < 1e-4 && frames > 10);
    }
}
