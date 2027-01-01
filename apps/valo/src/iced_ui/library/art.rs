//! Artwork cropped to fit its place, loaded when it's first drawn. The pages
//! build every card they have, also the hundreds below the fold; Iced only
//! draws the ones on screen, so asking here rather than while building keeps
//! the rest of the library out of memory. What had to load fades in.
use std::cell::Cell;
use std::rc::Rc;

use iced::advanced::image::FilterMethod;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{tree, Tree, Widget};
use iced::advanced::{renderer, Clipboard, Renderer as _, Shell};
use iced::time::{Duration, Instant};
use iced::widget::image;
use iced::{
    border, mouse, window, ContentFit, Element, Event, Length, Rectangle, Renderer, Rotation, Size,
    Theme,
};

use super::super::ease;
use super::super::images::{Cache, Variant};
use super::super::style;

/// How long loaded art takes to fade in, and one banner to become the next.
const FADE: Duration = Duration::from_millis(220);
const CROSS: Duration = Duration::from_millis(600);

pub struct Art {
    pub cache: Rc<Cache>,
    pub url: String,
    pub size: Size,
    pub radius: f32,
    /// The featured banner: a new picture fades in over the one before.
    pub cross: bool,
}

struct State {
    url: String,
    /// The picture before this one, until it's covered.
    before: Option<String>,
    /// This one wasn't there when it was first drawn.
    waited: Cell<bool>,
    shown: Option<Instant>,
}

/// The part of an `iw`×`ih` image that covers `w`×`h`: tall images keep their
/// top (faces, titles).
fn crop(iw: f32, ih: f32, w: f32, h: f32) -> Rectangle<u32> {
    let (ta, ra) = (iw / ih.max(1.0), w / h.max(1.0));
    if ta > ra {
        let cw = ih * ra;
        Rectangle {
            x: ((iw - cw) / 2.0) as u32,
            y: 0,
            width: cw as u32,
            height: ih as u32,
        }
    } else {
        let ch = iw / ra;
        Rectangle {
            x: 0,
            y: (0.15 * (ih - ch)) as u32,
            width: iw as u32,
            height: ch as u32,
        }
    }
}

impl Art {
    fn takes(&self) -> Duration {
        if self.cross {
            CROSS
        } else {
            FADE
        }
    }

    fn variant(&self) -> Variant {
        Variant::for_size(self.size.width, self.size.height)
    }

    /// Draw `url` `alpha` opaque; false while it's not there.
    fn picture(&self, url: &str, alpha: f32, renderer: &mut Renderer, layout: Layout<'_>) -> bool {
        let Some((handle, (iw, ih))) = self.cache.get(url, self.variant()) else {
            return false;
        };
        let Size { width, height } = self.size;
        image::draw(
            renderer,
            layout,
            &handle,
            Some(crop(iw as f32, ih as f32, width, height)),
            self.radius.into(),
            ContentFit::Fill,
            FilterMethod::default(),
            Rotation::default(),
            alpha,
            1.0,
        );
        true
    }
}

impl<Message> Widget<Message, Theme, Renderer> for Art {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            url: self.url.clone(),
            before: None,
            waited: Cell::new(false),
            shown: None,
        })
    }

    fn diff(&self, tree: &mut Tree) {
        let st = tree.state.downcast_mut::<State>();
        if st.url != self.url {
            let old = std::mem::replace(&mut st.url, self.url.clone());
            st.before = self.cross.then_some(old);
            st.waited.set(self.cross);
            st.shown = None;
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _: &Rectangle,
    ) {
        let st = tree.state.downcast_mut::<State>();
        let Event::Window(window::Event::RedrawRequested(now)) = event else {
            return;
        };
        if !st.waited.get() || !self.cache.ready(&self.url, self.variant()) {
            return;
        }
        let since = *st.shown.get_or_insert(*now);
        if ease::still() || now.saturating_duration_since(since) >= self.takes() {
            st.waited.set(false);
            st.shown = None;
            st.before = None;
        } else {
            shell.request_redraw();
        }
    }

    fn size(&self) -> Size<Length> {
        Size::new(self.size.width.into(), self.size.height.into())
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, self.size.width, self.size.height)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        if !bounds.intersects(viewport) {
            return;
        }
        let st = tree.state.downcast_ref::<State>();
        let ready = self.cache.ready(&self.url, self.variant());
        let alpha = match st.shown {
            _ if !ready => 0.0,
            Some(t) => ease::progress(t, self.takes(), Instant::now()),
            None => 1.0,
        };
        if alpha < 1.0 {
            // on its way, or fading in: what was there before under it
            let before = st.before.as_deref();
            if !before.is_some_and(|b| self.picture(b, 1.0, renderer, layout)) {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds,
                        border: border::rounded(self.radius),
                        ..renderer::Quad::default()
                    },
                    style::c(crate::ui::theme::pal().surface),
                );
            }
        }
        // asks for it when it isn't there
        if !self.picture(&self.url, alpha, renderer, layout) {
            st.waited.set(true);
        }
    }
}

impl<'a, Message: 'a> From<Art> for Element<'a, Message> {
    fn from(art: Art) -> Self {
        Element::new(art)
    }
}
