//! Liquid glass over ordinary widgets: a list of coloured rows that scrolls
//! under a glass bar and a lens that follows the cursor.
//!
//! Run with `cargo run --release -p lantern-ui --example glass_screen`.

use iced::widget::{column, container, scrollable, stack, text};
use iced::{Color, Element, Event, Length, Point, Rectangle, Size, event, mouse};
use lantern_ui::widgets::glass::{Glass, Style, glass};

fn main() -> iced::Result {
    iced::application(Demo::default, Demo::update, Demo::view)
        .title("Liquid glass over widgets")
        .window_size(Size::new(900.0, 640.0))
        .subscription(|_| {
            event::listen_with(|event, _, _| match event {
                Event::Mouse(mouse::Event::CursorMoved { position }) => Some(position),
                _ => None,
            })
        })
        .run()
}

#[derive(Default)]
struct Demo {
    cursor: Point,
}

impl Demo {
    fn update(&mut self, cursor: Point) {
        self.cursor = cursor;
    }

    fn view(&self) -> Element<'_, Point> {
        let rows = (0..40).map(|i| {
            let hue = i as f32 / 40.0;
            let colour = Color::from_rgb(
                0.5 + 0.5 * (hue * std::f32::consts::TAU).sin(),
                0.5 + 0.5 * (hue * std::f32::consts::TAU + 2.1).sin(),
                0.5 + 0.5 * (hue * std::f32::consts::TAU + 4.2).sin(),
            );
            container(text(format!("Row {i}: the quick brown fox jumps")).size(28))
                .padding(16)
                .width(Length::Fill)
                .style(move |_| container::Style::default().background(colour))
                .into()
        });
        let list = scrollable(column(rows).spacing(4));
        let bar = Rectangle::new(Point::new(120.0, 520.0), Size::new(660.0, 80.0));
        let lens = Rectangle::new(
            Point::new(self.cursor.x - 70.0, self.cursor.y - 70.0),
            Size::new(140.0, 140.0),
        );
        let panes = Glass::screen()
            .shape(bar, 40.0)
            .shape(lens, 70.0)
            .style(Style {
                tint: Color::from_rgba(1.0, 1.0, 1.0, 0.1),
                ..Style::default()
            });
        stack![list, glass(panes)].into()
    }
}
