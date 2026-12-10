//! Liquid glass over a busy picture: a settings card, a dock, and a lens that
//! follows the cursor and melts into whatever it touches.
//!
//! Run with `cargo run --release -p lantern-ui --example glass`.

use iced::widget::{column, container, image, row, slider, stack, text};
use iced::{Color, Element, Event, Length, Point, Rectangle, Size, Subscription, Task, event};
use iced::{mouse, window};
use lantern_ui::widgets::glass::{Backdrop, Glass, Style, glass};

const CARD: Rectangle = Rectangle {
    x: 40.0,
    y: 40.0,
    width: 340.0,
    height: 330.0,
};
const DOCK: Size = Size::new(520.0, 84.0);
const LENS: f32 = 130.0;

fn main() -> iced::Result {
    iced::application(Demo::new, Demo::update, Demo::view)
        .title("Liquid glass")
        .window_size(Size::new(1200.0, 760.0))
        .subscription(Demo::subscription)
        .run()
}

#[derive(Debug, Clone)]
enum Message {
    Moved(Point),
    Resized(Size),
    Refraction(f32),
    Frost(f32),
    Dispersion(f32),
    Merge(f32),
    Highlight(f32),
}

struct Demo {
    backdrop: Backdrop,
    cursor: Point,
    size: Size,
    style: Style,
}

impl Demo {
    fn new() -> (Self, Task<Message>) {
        let (width, height) = (1600, 1000);
        let pixels = picture(width, height);
        let backdrop = Backdrop::from_rgba(width, height, pixels).expect("the picture is RGBA");
        (
            Self {
                backdrop,
                cursor: Point::new(700.0, 300.0),
                size: Size::new(1200.0, 760.0),
                style: Style::default(),
            },
            Task::none(),
        )
    }

    fn update(&mut self, message: Message) {
        match message {
            Message::Moved(point) => self.cursor = point,
            Message::Resized(size) => self.size = size,
            Message::Refraction(v) => self.style.refraction = v,
            Message::Frost(v) => self.style.frost = v,
            Message::Dispersion(v) => self.style.dispersion = v,
            Message::Merge(v) => self.style.merge = v,
            Message::Highlight(v) => self.style.highlight = v,
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        event::listen_with(|event, _status, _window| match event {
            Event::Mouse(mouse::Event::CursorMoved { position }) => Some(Message::Moved(position)),
            Event::Window(window::Event::Resized(size)) => Some(Message::Resized(size)),
            _ => None,
        })
    }

    fn dock(&self) -> Rectangle {
        Rectangle {
            x: (self.size.width - DOCK.width) / 2.0,
            y: self.size.height - DOCK.height - 32.0,
            width: DOCK.width,
            height: DOCK.height,
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let dock = self.dock();
        let button = |i: f32| Rectangle {
            x: dock.x + dock.width + 18.0 + i * 82.0,
            y: dock.y + 10.0,
            width: 64.0,
            height: 64.0,
        };
        let lens = Rectangle {
            x: self.cursor.x - LENS / 2.0,
            y: self.cursor.y - LENS / 2.0,
            width: LENS,
            height: LENS,
        };

        let panes = Glass::new(self.backdrop.clone())
            .style(self.style)
            .shape(CARD, 30.0)
            .shape(dock, DOCK.height / 2.0)
            .shape(button(0.0), 32.0)
            .shape(button(1.0), 32.0)
            .shape(lens, LENS / 2.0);

        let knob = |label: &'static str,
                    range: std::ops::RangeInclusive<f32>,
                    value: f32,
                    on: fn(f32) -> Message| {
            column![
                row![
                    text(label).size(14),
                    iced::widget::space::horizontal(),
                    text(format!("{value:.2}")).size(14)
                ],
                slider(range, value, on).step(0.01_f32),
            ]
            .spacing(4)
        };
        let card = container(
            column![
                text("Liquid glass").size(24),
                knob(
                    "Refraction",
                    0.0..=80.0,
                    self.style.refraction,
                    Message::Refraction
                ),
                knob("Frost", 0.0..=1.0, self.style.frost, Message::Frost),
                knob(
                    "Dispersion",
                    0.0..=0.5,
                    self.style.dispersion,
                    Message::Dispersion
                ),
                knob("Merge", 0.0..=80.0, self.style.merge, Message::Merge),
                knob(
                    "Highlight",
                    0.0..=1.0,
                    self.style.highlight,
                    Message::Highlight
                ),
            ]
            .spacing(12)
            .width(CARD.width - 48.0),
        )
        .padding(iced::Padding {
            top: CARD.y + 22.0,
            left: CARD.x + 24.0,
            ..iced::Padding::ZERO
        });

        let dock_labels = container(
            row(["Slides", "Songs", "Media", "Live"].map(|l| {
                container(text(l).size(16).color(Color::WHITE))
                    .width(DOCK.width / 4.0)
                    .center_x(DOCK.width / 4.0)
                    .into()
            }))
            .width(DOCK.width),
        )
        .padding(iced::Padding {
            top: dock.y + DOCK.height / 2.0 - 10.0,
            left: dock.x,
            ..iced::Padding::ZERO
        });

        stack![
            image(self.backdrop.handle().clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(iced::ContentFit::Fill),
            glass(panes),
            card,
            dock_labels,
        ]
        .into()
    }
}

/// A busy, colourful picture, so bending and blurring show.
fn picture(width: u32, height: u32) -> Vec<u8> {
    let blobs = [
        (0.2, 0.3, 0.22, [255.0, 80.0, 60.0]),
        (0.7, 0.25, 0.25, [60.0, 140.0, 255.0]),
        (0.55, 0.75, 0.3, [255.0, 200.0, 40.0]),
        (0.15, 0.85, 0.2, [60.0, 220.0, 140.0]),
        (0.9, 0.8, 0.18, [200.0, 70.0, 230.0]),
    ];
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let u = x as f32 / width as f32;
            let v = y as f32 / height as f32;
            let mut c = [30.0 + 40.0 * u, 34.0 + 30.0 * v, 60.0 + 40.0 * (1.0 - u)];
            for (bx, by, r, color) in blobs {
                let d = ((u - bx).powi(2) * 2.56 + (v - by).powi(2)).sqrt();
                let w = (1.0 - d / r).clamp(0.0, 1.0).powf(1.5);
                for i in 0..3 {
                    c[i] += (color[i] - c[i]) * w;
                }
            }
            // Thin diagonal stripes and a grid, for the lens to bend.
            let stripe = ((x + y) / 12) % 2 == 0 && v > 0.5 && u < 0.5;
            let grid = x % 64 < 2 || y % 64 < 2;
            if stripe {
                c = c.map(|k| k * 0.75);
            }
            if grid {
                c = c.map(|k| k * 0.6 + 100.0);
            }
            // Checkers in one corner.
            if u > 0.6 && v < 0.5 && ((x / 32) + (y / 32)) % 2 == 0 {
                c = c.map(|k| 255.0 - k * 0.8);
            }
            pixels.extend(c.map(|k| k.clamp(0.0, 255.0) as u8));
            pixels.push(255);
        }
    }
    pixels
}
