//! Artwork cropped to fit its place, loaded when it's first drawn. The pages
//! build every card they have, also the hundreds below the fold; Iced only
//! draws the ones on screen, so asking here rather than while building keeps
//! the rest of the library out of memory.
use std::rc::Rc;

use iced::advanced::image::FilterMethod;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Tree, Widget};
use iced::advanced::{renderer, Renderer as _};
use iced::widget::image;
use iced::{
    border, mouse, ContentFit, Element, Length, Rectangle, Renderer, Rotation, Size, Theme,
};

use super::super::images::{Cache, Variant};
use super::super::style;

pub struct Art {
    pub cache: Rc<Cache>,
    pub url: String,
    pub size: Size,
    pub radius: f32,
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

impl<Message> Widget<Message, Theme, Renderer> for Art {
    fn size(&self) -> Size<Length> {
        Size::new(self.size.width.into(), self.size.height.into())
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, self.size.width, self.size.height)
    }

    fn draw(
        &self,
        _: &Tree,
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
        let Size { width, height } = self.size;
        let art = self.cache.get(&self.url, Variant::for_size(width, height));
        if let Some((handle, (iw, ih))) = art {
            image::draw(
                renderer,
                layout,
                &handle,
                Some(crop(iw as f32, ih as f32, width, height)),
                self.radius.into(),
                ContentFit::Fill,
                FilterMethod::default(),
                Rotation::default(),
                1.0,
                1.0,
            );
        } else {
            // on its way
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
}

impl<'a, Message: 'a> From<Art> for Element<'a, Message> {
    fn from(art: Art) -> Self {
        Element::new(art)
    }
}
