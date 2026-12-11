//! A voice message's waveform across all the width it's given, as the
//! composer's recording bar shows it: bars 3 px wide, 2 px apart, as many
//! as fit, each the loudest of its stretch of the levels. One widget draws
//! them all, borrowing the levels, so a long recording costs no widget per
//! bar and nothing is copied to draw it.

use iced::{
    Color, Element, Length, Point, Rectangle, Size, Theme,
    advanced::{Layout, Widget, layout, mouse, renderer, widget::Tree},
};

use crate::app::Message;

type Renderer = iced::Renderer;

const BAR: f32 = 3.0;
const PITCH: f32 = 5.0;
const HEIGHT: f32 = 24.0;
/// The quietest bar's height, and how much taller the loudest is.
const LOW: f32 = 4.0;
const RISE: f32 = 18.0;

/// The levels, 0 to 255; `played`, from 0 to 1, colours what's played in
/// `ink` and the rest in `rest`; without it, all of it is `ink`.
pub struct Wave<'a> {
    levels: &'a [u8],
    played: Option<f32>,
    ink: Color,
    rest: Color,
}

impl<'a> Wave<'a> {
    pub fn new(levels: &'a [u8], played: Option<f32>, ink: Color, rest: Color) -> Self {
        Self {
            levels,
            played,
            ink,
            rest,
        }
    }
}

/// How many bars fit across `width`.
fn fitting(width: f32) -> usize {
    ((width + PITCH - BAR) / PITCH).floor().max(0.0) as usize
}

/// The loudest of the `bar`th of `count` stretches of `levels`, which isn't
/// empty; with fewer levels than bars, a level spans more than one.
fn loudest(levels: &[u8], bar: usize, count: usize) -> u8 {
    let start = bar * levels.len() / count;
    let end = ((bar + 1) * levels.len() / count).max(start + 1);
    levels[start..end.min(levels.len())]
        .iter()
        .copied()
        .max()
        .unwrap_or(0)
}

impl Widget<Message, Theme, Renderer> for Wave<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(HEIGHT))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(Length::Fill, Length::Fixed(HEIGHT), Size::ZERO))
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;
        if self.levels.is_empty() {
            return;
        }
        let bounds = layout.bounds();
        let count = fitting(bounds.width);
        if count == 0 {
            return;
        }
        // The bars spread over the whole width: what a whole number of
        // pitches leaves over goes between them.
        let pitch = if count > 1 {
            (bounds.width - BAR) / (count - 1) as f32
        } else {
            PITCH
        };
        let middle = bounds.y + bounds.height / 2.0;
        for bar in 0..count {
            let level = f32::from(loudest(self.levels, bar, count)) / 255.0;
            let height = LOW + level * RISE;
            let ink = match self.played {
                Some(played) if (bar as f32 + 0.5) / count as f32 > played => self.rest,
                _ => self.ink,
            };
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle::new(
                        Point::new(bounds.x + bar as f32 * pitch, middle - height / 2.0),
                        Size::new(BAR, height),
                    ),
                    border: iced::Border {
                        radius: (BAR / 2.0).into(),
                        ..Default::default()
                    },
                    ..Default::default()
                },
                ink,
            );
        }
    }
}

impl<'a> From<Wave<'a>> for Element<'a, Message> {
    fn from(wave: Wave<'a>) -> Self {
        Element::new(wave)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_fill_the_width_each_the_loudest_of_its_stretch() {
        assert_eq!(fitting(3.0), 1);
        assert_eq!(fitting(8.0), 2);
        assert_eq!(fitting(500.0), 100);
        let levels = [10, 200, 30, 40];
        assert_eq!(loudest(&levels, 0, 2), 200);
        assert_eq!(loudest(&levels, 1, 2), 40);
        // Fewer levels than bars: each level spans two.
        assert_eq!(
            (0..8).map(|bar| loudest(&levels, bar, 8)).collect::<Vec<_>>(),
            [10, 10, 200, 200, 30, 30, 40, 40]
        );
    }
}
