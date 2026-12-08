//! The library pane: folding, filtering and laying out its tree.

use iced::Task;

use crate::handlers::{PlanEditMsg, SidePanelMsg};
use crate::library::shelf::ShelfMsg;
use crate::library::side;
use crate::{App, Message, log};

impl App {
    pub(crate) fn handle_shelf(&mut self, message: ShelfMsg) -> Task<Message> {
        match message {
            ShelfMsg::Scrolled(down) => self.shelf.scrolled = down,
            ShelfMsg::Fold(folder) => {
                // Pulled far enough to be carried, the press was no click:
                // the folder stays as it was, open or closed.
                if self.shelf.clicked() {
                    self.shelf.fold(folder);
                }
            }
            ShelfMsg::Hover(grip) => self.shelf.hover = Some(grip),
            ShelfMsg::Left(grip) => self.shelf.left(&grip),
            ShelfMsg::Layout(layout) => {
                if let Some(folder) = self.shelf_here()
                    && let Err(err) = self.shelf.layouts.set(&folder, layout)
                {
                    log(format!("library: keeping {folder}'s layout: {err}"));
                }
            }
            ShelfMsg::Seen(file) => {
                self.shelf.seen.insert(file);
            }
            ShelfMsg::Add(new) => {
                // Pulled far enough to be carried, the press was no click.
                if self.shelf.clicked() {
                    return self.update(Message::PlanEdit(PlanEditMsg::AddStep(new)));
                }
            }
            ShelfMsg::Filter(typed) => {
                self.shelf.filter = typed;
                if self.side_panel.lens() != side::Lens::Add {
                    return self.update(Message::SidePanel(SidePanelMsg::Lens(side::Lens::Add)));
                }
            }
        }
        Task::none()
    }
}
