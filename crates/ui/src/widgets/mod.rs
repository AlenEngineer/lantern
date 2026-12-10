//! Reusable iced widgets generic over `Message`.

pub mod button;
pub mod confirm;
pub mod dropdown;
pub mod glass;
pub mod indicator;
pub mod overlay;
pub mod row;
pub mod scroll;
pub mod toggle;
pub mod tooltip;

pub use button::{Button, IconButton, StepDir, close_button, stepper_button};
pub use confirm::{ConfirmState, DEFAULT_CONFIRM_WINDOW, confirm_button};
pub use dropdown::Dropdown;
pub use glass::{Backdrop, Glass, behind, glass};
pub use indicator::{caption, chip, indicator, rule, swatch};
pub use overlay::scrim;
pub use row::list_row;
pub use scroll::scroll_area;
pub use toggle::{place, place_ink, places, segmented, switch, toggle};
pub use tooltip::{hinted, hinted_if};
