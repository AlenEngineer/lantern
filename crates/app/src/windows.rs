//! The app's two windows, the dashboard and the stage, and the screens
//! the stage goes on: which window is open, where, how big, and what the
//! desktop was told about them.

use std::collections::BTreeMap;
use std::time::Instant;

use iced::window;

use crate::dashboard;
use crate::media::pixels;
use crate::mode::Mode;
use crate::output::{desktop, outputs};

/// What a window of this app is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    Dashboard,
    Stage,
    /// A stage window let go of while it was still opening, until it
    /// closes: neither the dashboard nor the stage.
    Stray,
}

pub(crate) struct WindowState {
    pub(crate) dashboard: window::Id,
    /// The dashboard's window is open, so the desktop can be told.
    pub(crate) dashboard_open: bool,
    /// The dashboard window's size, to lay out for the room there is.
    pub(crate) dashboard_size: iced::Size,
    /// Whether the desktop was last told to blur behind the dashboard;
    /// `None` until its window is open, or once telling it failed.
    pub(crate) blur_told: Option<bool>,
    /// The stage window, while it is open: with a service or in Live, or
    /// opened by hand, and after either until it is closed by hand.
    pub(crate) stage: Option<window::Id>,
    /// A show has played a plan in the stage or put something on it: the
    /// room is watching it, whatever the mode, until the operator closes
    /// it. A stage that goes with its screen and comes back with it is
    /// the same stage to the room.
    pub(crate) stage_used: bool,
    /// The operator opened or closed the stage by hand, or it was open as
    /// the mode changed: it stays so until the mode or the screens change,
    /// whatever the mode would have it be.
    pub(crate) stage_wish: Option<bool>,
    /// The mode the stage window was last matched to.
    pub(crate) stage_mode: Mode,
    /// The screen the stage window was on at the last look.
    pub(crate) stage_seen_on: Option<String>,
    /// The stage's screen went away with a service or Live going.
    pub(crate) stage_lost: bool,
    /// The size of the screen the stage shows on, which pictures are
    /// judged against.
    pub(crate) stage_screen: pixels::Pixels,
    /// What the stage's screen was last seen as, to move it only on change.
    pub(crate) output_watch: outputs::Watch,
    /// Where the stage was last put by hand, for each set of screens.
    pub(crate) screens: outputs::Memory,
    /// Where the stage goes with the screens connected now; `None` until
    /// they have been listed, or where they can't be.
    pub(crate) place: Option<outputs::Place>,
    /// The screens connected at the last look, as one name.
    pub(crate) setup: String,
    /// When the dashboard was asked to close with the projector in use:
    /// asked again soon after, it closes.
    pub(crate) quitting: Option<Instant>,
    /// Lantern is closing.
    pub(crate) leaving: bool,
    /// What is held from the desktop: the screens on, notifications off.
    pub(crate) desktop: desktop::Desktop,
    /// The side panes' widths as dragged, by the name each pane keeps its
    /// width under. A pane not here sizes itself for the window.
    pub(crate) dragged: BTreeMap<String, f32>,
    /// The side pane whose edge is held, and when it was last pressed, to
    /// tell a double click.
    pub(crate) resizing: Option<dashboard::Side>,
    pub(crate) seam_pressed: Option<(dashboard::Side, Instant)>,
}

/// What happens to a window, and to the panes in the dashboard's.
#[derive(Debug, Clone)]
pub(crate) enum WindowMsg {
    Closed(window::Id),
    /// A window this app opened is there.
    Opened(window::Id),
    /// A window was put here, as it says (not on Wayland).
    Placed(window::Id, iced::Point),
    /// A window was asked to close: by its button, or by the desktop.
    CloseAsked(window::Id),
    /// A window's size, at the start and on every resize.
    Resized(window::Id, iced::Size),
    /// Time to see whether the stage should move to its screen.
    CheckOutputs,
    /// The line between two panes was pressed: drag sizes the side pane,
    /// a double click lets it size itself.
    ResizePane(dashboard::Side),
}

impl WindowState {
    /// What `window` is: a window that isn't the stage isn't therefore
    /// the dashboard.
    pub(crate) fn role(&self, window: window::Id) -> Role {
        if window == self.dashboard {
            Role::Dashboard
        } else if Some(window) == self.stage {
            Role::Stage
        } else {
            Role::Stray
        }
    }

    pub(crate) fn new(
        dashboard: window::Id,
        screens: outputs::Memory,
        dragged: BTreeMap<String, f32>,
    ) -> Self {
        WindowState {
            dashboard,
            dashboard_open: false,
            dashboard_size: iced::Size::new(1280.0, 720.0),
            blur_told: None,
            stage: None,
            stage_used: false,
            stage_wish: None,
            stage_mode: Mode::Plan,
            stage_seen_on: None,
            stage_lost: false,
            stage_screen: outputs::stage_screen(&[], None),
            output_watch: outputs::Watch::default(),
            screens,
            place: None,
            setup: String::new(),
            quitting: None,
            leaving: false,
            desktop: desktop::Desktop::default(),
            dragged,
            resizing: None,
            seam_pressed: None,
        }
    }
}
