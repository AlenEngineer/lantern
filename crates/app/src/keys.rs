//! The keyboard. Typing goes to the search box while the search is open,
//! so every shortcut is a key that doesn't type: Ctrl combinations, Enter,
//! Tab, the arrows, Page Up/Down (what presentation clickers send), Escape
//! and media keys. Space is the one that does both: it types in an open
//! search, and with the search closed it is the big key that goes on.
//!
//! One table, [`ACTIONS`], names what keys do and gives each its key; the
//! config's `[keys]` table can give any of them another ([`Keymap`]). A
//! script's `press NAME` goes by the table's own keys, so a script presses
//! what a person would with no config.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;
use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, Ordering};

use iced::event;
use iced::keyboard::{self, Key, key::Named};

use crate::Message;
use crate::library::search::SearchMsg;
use crate::mode::Mode;

/// What the operator can do from a key, a button or a script's `press`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Op {
    /// Completes a half-typed bang, searches an on-request bang, previews
    /// the first result, or takes the preview: whichever comes first.
    Enter,
    /// Puts the preview on stage.
    Take,
    /// Adds the preview to the plan after the current step.
    AddToPlan,
    /// Puts the result, or what's lined up, on the plan's standby shelf.
    Standby,
    Next,
    Prev,
    PlayPause,
    Blackout,
    /// Empties the stage.
    Clear,
    PickNext,
    PickPrev,
    /// The first and the last of what the arrows move through.
    PickFirst,
    PickLast,
    /// → and ←. Where something is on the projector they are next and
    /// back; while planning they are a tree's: into a section or folder,
    /// opening it first, and out of it, closing it.
    In,
    Out,
    /// Gives the arrows to the library beside the plan, or back.
    Pane,
    /// Opens the stage window, or closes it.
    Stage,
    /// Empties the search box, keeping it focused.
    ClearSearch,
    /// Saves the plan to its file, or a new one named after it.
    Save,
    /// Shows or hides the list of saved plans.
    Open,
    /// Starts an empty plan.
    New,
    /// Completes a half-typed bang (`!y` → `!yt `).
    Complete,
    /// Moves the selected step up or down.
    MoveUp,
    MoveDown,
    /// The selected section goes into the one before it, or out a level.
    NestIn,
    NestOut,
    /// Takes the bang chip off the search, so it asks every source again.
    DropBang,
    /// Opens or closes the settings.
    Settings,
    /// Opens the search, with the keyboard in its box.
    Search,
    /// Removes the selected step.
    RemoveStep,
    /// Edits the selected step's name, in its row.
    Rename,
    /// Copies what is selected, right after it.
    Duplicate,
    /// Takes back the last edit of the plan.
    Undo,
    /// Does again the edit that was last taken back.
    Redo,
    /// Unlocks the running plan for a change, or locks it again.
    Unlock,
    /// Goes to a mode. Run starts the service; leaving a run ends it.
    Mode(Mode),
}

/// A key with its modifiers, as the config writes it (`ctrl+n`, `alt+up`,
/// `pagedown`) and as a button shows it (`Ctrl+N`, `Alt+↑`, `PgDn`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bind {
    ctrl: bool,
    alt: bool,
    shift: bool,
    key: Pressed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pressed {
    Char(char),
    Named(Named),
}

/// The keys with a name: how the config writes each, and how a label does.
const NAMED: &[(&str, Named, &str)] = &[
    ("enter", Named::Enter, "Enter"),
    ("tab", Named::Tab, "Tab"),
    ("up", Named::ArrowUp, "↑"),
    ("down", Named::ArrowDown, "↓"),
    ("left", Named::ArrowLeft, "←"),
    ("right", Named::ArrowRight, "→"),
    ("pageup", Named::PageUp, "PgUp"),
    ("pagedown", Named::PageDown, "PgDn"),
    ("escape", Named::Escape, "Esc"),
    ("backspace", Named::Backspace, "Backspace"),
    ("delete", Named::Delete, "Del"),
    ("space", Named::Space, "Space"),
    ("home", Named::Home, "Home"),
    ("end", Named::End, "End"),
    ("insert", Named::Insert, "Ins"),
    ("playpause", Named::MediaPlayPause, "Play"),
    ("f1", Named::F1, "F1"),
    ("f2", Named::F2, "F2"),
    ("f3", Named::F3, "F3"),
    ("f4", Named::F4, "F4"),
    ("f5", Named::F5, "F5"),
    ("f6", Named::F6, "F6"),
    ("f7", Named::F7, "F7"),
    ("f8", Named::F8, "F8"),
    ("f9", Named::F9, "F9"),
    ("f10", Named::F10, "F10"),
    ("f11", Named::F11, "F11"),
    ("f12", Named::F12, "F12"),
];

impl FromStr for Bind {
    type Err = String;

    /// `ctrl+n`, `alt+up`, `ctrl+shift+s`, `pagedown`. A letter alone is
    /// refused: it would type.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let wrong = || {
            format!(
                "“{}” isn't a key like ctrl+n, alt+up or pagedown",
                text.trim()
            )
        };
        let lower = text.trim().to_lowercase();
        // `ctrl++` and a lone `+` end in the key `+`.
        let (mods, key) = match lower.strip_suffix('+') {
            Some(mods) if !lower.is_empty() => (mods.trim_end_matches('+'), "+"),
            _ => match lower.rsplit_once('+') {
                Some((mods, key)) => (mods, key),
                None => ("", lower.as_str()),
            },
        };
        let mut bind = Bind {
            ctrl: false,
            alt: false,
            shift: false,
            key: Pressed::Char(' '),
        };
        for word in mods.split('+').filter(|m| !m.is_empty()) {
            match word.trim() {
                "ctrl" | "control" | "cmd" => bind.ctrl = true,
                "alt" => bind.alt = true,
                "shift" => bind.shift = true,
                _ => return Err(wrong()),
            }
        }
        let key = key.trim();
        let mut chars = key.chars();
        bind.key = match (chars.next(), chars.next()) {
            (Some(c), None) => Pressed::Char(c),
            _ => match NAMED.iter().find(|(name, ..)| *name == key) {
                Some((_, named, _)) => Pressed::Named(*named),
                None if key == "esc" => Pressed::Named(Named::Escape),
                None => return Err(wrong()),
            },
        };
        if matches!(bind.key, Pressed::Char(_)) && !bind.ctrl && !bind.alt {
            return Err(format!(
                "“{}” alone would type: add ctrl or alt",
                text.trim()
            ));
        }
        Ok(bind)
    }
}

impl Bind {
    fn parts(&self, ctrl: &str, alt: &str, shift: &str, key: String) -> String {
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push(ctrl.to_string());
        }
        if self.alt {
            parts.push(alt.to_string());
        }
        if self.shift {
            parts.push(shift.to_string());
        }
        parts.push(key);
        parts.join("+")
    }

    fn named(named: Named) -> (&'static str, &'static str) {
        NAMED
            .iter()
            .find(|(_, n, _)| *n == named)
            .map_or(("?", "?"), |(written, _, label)| (*written, *label))
    }

    /// As the config writes it: `ctrl+n`.
    pub fn written(&self) -> String {
        let key = match self.key {
            Pressed::Char(c) => c.to_string(),
            Pressed::Named(named) => Bind::named(named).0.to_string(),
        };
        self.parts("ctrl", "alt", "shift", key)
    }

    /// Whether it is one of [`TEXT_BOX_KEYS`] (see [`edits_typing`]).
    fn edits_typing(&self) -> bool {
        TEXT_BOX_KEYS.iter().any(|typing| {
            typing.key == self.key
                && typing.ctrl == self.ctrl
                && typing.alt == self.alt
                && (self.shift || !typing.shift)
        })
    }
}

impl fmt::Display for Bind {
    /// As a button shows it: `Ctrl+N`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let key = match self.key {
            Pressed::Char(c) => c.to_uppercase().to_string(),
            Pressed::Named(named) => Bind::named(named).1.to_string(),
        };
        f.write_str(&self.parts("Ctrl", "Alt", "Shift", key))
    }
}

/// When a key counts while the search box has focus, which is nearly always.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum When {
    /// Only if the box didn't use it: Enter submits the box itself, and
    /// Tab, the up and down arrows and Page Up/Down pass through.
    Unused,
    /// Even if the box used it: Ctrl keys but those it edits with
    /// ([`TEXT_BOX_KEYS`]), Escape, media keys.
    Always,
    /// Only while the box is empty, or once a press has gone to the stage
    /// since it was typed: otherwise the key is the box's. Left and right
    /// move its cursor.
    EmptySearch,
    /// Only while the search is closed: open, the key types.
    Closed,
}

/// The keys a text box edits with: undo and redo, which the box can't do
/// (it has no undo), and select all, copy, cut and paste. While a search
/// is typed they are the box's whatever the keymap puts on them
/// ([`Waits::Edits`]), so nothing moved onto one takes back an edit of the
/// plan, or what was on the projector, under the typing, and undo moved
/// off them doesn't wait. The library's find box keeps them while it has
/// the caret ([`crate::ui::typing`]).
const TEXT_BOX_KEYS: [Bind; 6] = [
    ctrl('z'),
    Bind {
        shift: true,
        ..ctrl('z')
    },
    ctrl('a'),
    ctrl('c'),
    ctrl('x'),
    ctrl('v'),
];

/// Ctrl and a letter, as [`TEXT_BOX_KEYS`] names its keys.
const fn ctrl(letter: char) -> Bind {
    Bind {
        ctrl: true,
        alt: false,
        shift: false,
        key: Pressed::Char(letter),
    }
}

/// Whether a press is one of [`TEXT_BOX_KEYS`]. The box's select all,
/// copy, cut and paste don't mind Shift, so a key there without it counts
/// with it.
pub(crate) fn edits_typing(key: &Key, modifiers: keyboard::Modifiers) -> bool {
    pressed(key).is_some_and(|key| {
        Bind {
            ctrl: modifiers.command(),
            alt: modifiers.alt(),
            shift: modifiers.shift(),
            key,
        }
        .edits_typing()
    })
}

/// Something a key does: its name in the config's `[keys]` table, the key
/// it has unless the config says otherwise (also what a script's `press`
/// calls it), and what it does, for the settings.
pub struct Action {
    pub name: &'static str,
    pub key: &'static str,
    pub op: Op,
    when: When,
    pub about: &'static str,
}

/// Whether a key waits while a search is typed, and for what: the search
/// box keeps it meanwhile
/// ([`SearchState::holds`](crate::library::search::SearchState::holds)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Waits {
    /// It acts whatever the box holds: a button, a script, most keys.
    No,
    /// As the arrows and Backspace do ([`When::EmptySearch`]): until the
    /// box is empty, or a press goes to the stage, which gives them to its
    /// slides.
    Arrows,
    /// As the keys a text box edits with do ([`TEXT_BOX_KEYS`]): while the
    /// operator's typing is in the box, until it is emptied or a take
    /// (Enter, Show now, a double click) puts what is lined up on stage,
    /// which spends what was typed. No other press gives them back while
    /// the typing is in the box, not even one that gives the arrows to the
    /// stage. Text the operator didn't type holds nothing: a slot's own
    /// query, or a search typed before the show started.
    Edits,
}

impl Action {
    /// How, on `key`, it waits while a search is typed: as any key the box
    /// edits with ([`TEXT_BOX_KEYS`]), whatever it does, or else as the
    /// arrows if it is one of them.
    fn waits_on(&self, key: Bind) -> Waits {
        if key.edits_typing() {
            Waits::Edits
        } else if self.when == When::EmptySearch {
            Waits::Arrows
        } else {
            Waits::No
        }
    }

    /// What it does on `key`, for the settings. Where it waits
    /// ([`Action::waits_on`]) it says in which box: the library's find box
    /// holds only the keys a text box edits with ([`crate::ui::typing`]).
    pub fn about_on(&self, key: Bind) -> String {
        match self.waits_on(key) {
            Waits::Edits => format!(
                "{} (not while typing in the search or find box)",
                self.about
            ),
            Waits::Arrows => format!("{} (not while typing in the search box)", self.about),
            Waits::No => self.about.to_string(),
        }
    }
}

const fn action(
    name: &'static str,
    key: &'static str,
    op: Op,
    when: When,
    about: &'static str,
) -> Action {
    Action {
        name,
        key,
        op,
        when,
        about,
    }
}

/// Every key.
pub const ACTIONS: &[Action] = &[
    action(
        "show",
        "enter",
        Op::Enter,
        When::Unused,
        "Look at the top result, again to show it; show the selected step; open the picked plan",
    ),
    action(
        "complete",
        "tab",
        Op::Complete,
        When::Unused,
        "Complete a half-typed bang",
    ),
    action(
        "pick-next",
        "down",
        Op::PickNext,
        When::Unused,
        "The next result; without a search, the next step or plan",
    ),
    action(
        "pick-prev",
        "up",
        Op::PickPrev,
        When::Unused,
        "The result before; without a search, the step or plan before",
    ),
    // First of the keys that go on: it is the one buttons name.
    action(
        "go",
        "space",
        Op::Next,
        When::Closed,
        "Next, while the search is closed",
    ),
    action(
        "next",
        "pagedown",
        Op::Next,
        When::Unused,
        "Next slide, page or plan step",
    ),
    action(
        "prev",
        "pageup",
        Op::Prev,
        When::Unused,
        "Back a slide, page or plan step",
    ),
    action(
        "next-arrow",
        "right",
        Op::In,
        When::EmptySearch,
        "Next; planning, open a section or folder",
    ),
    action(
        "prev-arrow",
        "left",
        Op::Out,
        When::EmptySearch,
        "Back; planning, close a section or folder",
    ),
    action(
        "pick-first",
        "home",
        Op::PickFirst,
        When::Unused,
        "The first step, plan or library row",
    ),
    action(
        "pick-last",
        "end",
        Op::PickLast,
        When::Unused,
        "The last step, plan or library row",
    ),
    action(
        "pane",
        "f6",
        Op::Pane,
        When::Always,
        "Planning, move the arrows between the plan and the library",
    ),
    action(
        "close",
        "escape",
        Op::ClearSearch,
        When::Always,
        "Clear the search; close what's open",
    ),
    action(
        "drop-bang",
        "backspace",
        Op::DropBang,
        When::EmptySearch,
        "Take the bang chip off the search",
    ),
    action(
        "play-pause",
        "ctrl+space",
        Op::PlayPause,
        When::Always,
        "Play or pause",
    ),
    action(
        "play-pause-media",
        "playpause",
        Op::PlayPause,
        When::Always,
        "Play or pause (media key)",
    ),
    action("blackout", "ctrl+b", Op::Blackout, When::Always, "Blackout"),
    action(
        "clear",
        "ctrl+shift+b",
        Op::Clear,
        When::Always,
        "Clear the stage: take what's on it off the projector",
    ),
    action(
        "add-to-plan",
        "ctrl+enter",
        Op::AddToPlan,
        When::Always,
        "Add the result to the plan",
    ),
    action(
        "standby",
        "alt+enter",
        Op::Standby,
        When::Always,
        "Keep the result on standby: ready, but not in the plan's order",
    ),
    action("save", "ctrl+s", Op::Save, When::Always, "Save the plan"),
    action("plans", "ctrl+o", Op::Open, When::Always, "Your plans"),
    action(
        "new",
        "ctrl+n",
        Op::New,
        When::Always,
        "New plan; in a plan, a new step",
    ),
    action(
        "undo",
        "ctrl+z",
        Op::Undo,
        When::Always,
        "Undo the last edit of the plan",
    ),
    action(
        "redo",
        "ctrl+shift+z",
        Op::Redo,
        When::Always,
        "Redo the edit that was undone",
    ),
    action(
        "move-up",
        "alt+up",
        Op::MoveUp,
        When::Always,
        "Move the selected step up",
    ),
    action(
        "move-down",
        "alt+down",
        Op::MoveDown,
        When::Always,
        "Move the selected step down",
    ),
    action(
        "nest-in",
        "alt+right",
        Op::NestIn,
        When::Always,
        "Put the selected section inside the one before it",
    ),
    action(
        "nest-out",
        "alt+left",
        Op::NestOut,
        When::Always,
        "Move the selected section out a level",
    ),
    action("settings", "ctrl+,", Op::Settings, When::Always, "Settings"),
    action(
        "stage",
        "f7",
        Op::Stage,
        When::Always,
        "Open or close the stage window",
    ),
    action("search", "ctrl+k", Op::Search, When::Always, "Search"),
    action(
        "remove-step",
        "delete",
        Op::RemoveStep,
        When::Unused,
        "Take away what is selected: steps, a section (Shift: with its steps), a loop or drawn order",
    ),
    action(
        "rename",
        "f2",
        Op::Rename,
        When::Always,
        "Rename the selected step; with nothing selected, the plan, in its settings",
    ),
    action(
        "duplicate",
        "ctrl+d",
        Op::Duplicate,
        When::Always,
        "Copy what is selected, right after it, with its loops and drawn orders",
    ),
    action(
        "unlock",
        "ctrl+e",
        Op::Unlock,
        When::Always,
        "Change the plan while it runs; again to lock it",
    ),
    action(
        "plan-mode",
        "ctrl+1",
        Op::Mode(Mode::Plan),
        When::Always,
        "Plan mode; in a show of a plan, end the show (press twice)",
    ),
    action(
        "show-mode",
        "ctrl+2",
        Op::Mode(Mode::Show),
        When::Always,
        "Show mode: play a plan, or show what you look up",
    ),
];

/// The op a script's `press NAME` stands for: NAME is the key an action
/// has before any config, so scripts don't depend on the operator's keys.
pub fn op_named(name: &str) -> Option<Op> {
    ACTIONS
        .iter()
        .find(|action| action.key.eq_ignore_ascii_case(name))
        .map(|action| action.op)
}

/// The key each of [`ACTIONS`] has, in the same order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keymap(Vec<Bind>);

impl Keymap {
    pub fn defaults() -> Keymap {
        Keymap(
            ACTIONS
                .iter()
                .map(|action| action.key.parse().expect("every default key reads"))
                .collect(),
        )
    }

    /// The defaults with `changed` over them: action name to key, as the
    /// config's `[keys]` table has them. Says what's wrong with the first
    /// entry that is: an unknown action, a key that doesn't read, or one
    /// two actions would share.
    /// `live-mode` or, without it, `run-mode`, from before Run and Live
    /// became Show, is read as `show-mode` (so a key moved off Run's
    /// Ctrl+2 still is); the other is let go.
    pub fn with(changed: &BTreeMap<String, String>) -> Result<Keymap, String> {
        let mut map = Keymap::defaults();
        let renamed = changed
            .iter()
            .filter_map(|(name, key)| match name.as_str() {
                "live-mode" if !changed.contains_key("show-mode") => Some(("show-mode", key)),
                "run-mode"
                    if !changed.contains_key("show-mode") && !changed.contains_key("live-mode") =>
                {
                    Some(("show-mode", key))
                }
                "run-mode" | "live-mode" => None,
                name => Some((name, key)),
            });
        for (name, key) in renamed {
            let at = ACTIONS
                .iter()
                .position(|action| action.name == name)
                .ok_or_else(|| format!("There's no key called “{name}”."))?;
            map.0[at] = key
                .parse()
                .map_err(|err| format!("The key for {name}: {err}."))?;
        }
        for (i, bind) in map.0.iter().enumerate() {
            if let Some(j) = map.0[..i].iter().position(|other| other == bind) {
                return Err(format!(
                    "{bind} can't be both {} and {}.",
                    ACTIONS[j].name, ACTIONS[i].name
                ));
            }
        }
        Ok(map)
    }

    /// What differs from the defaults, as the config keeps it.
    pub fn changed(&self) -> BTreeMap<String, String> {
        let defaults = Keymap::defaults();
        ACTIONS
            .iter()
            .zip(&self.0)
            .zip(&defaults.0)
            .filter(|((_, bind), default)| bind != default)
            .map(|((action, bind), _)| (action.name.to_string(), bind.written()))
            .collect()
    }

    /// The key of action `at` of [`ACTIONS`].
    pub fn bind(&self, at: usize) -> Bind {
        self.0[at]
    }

    /// The first key that does `op`, as a button shows it.
    pub fn label(&self, op: Op) -> String {
        self.first(op)
            .map(|(_, bind)| bind.to_string())
            .unwrap_or_default()
    }

    /// How the first key that does `op` waits while a search is typed
    /// ([`Action::waits_on`]).
    pub fn waits(&self, op: Op) -> Waits {
        self.first(op)
            .map_or(Waits::No, |(action, bind)| action.waits_on(bind))
    }

    /// The first of [`ACTIONS`] that does `op`, with its key.
    fn first(&self, op: Op) -> Option<(&'static Action, Bind)> {
        ACTIONS
            .iter()
            .zip(&self.0)
            .find(|(action, _)| action.op == op)
            .map(|(action, bind)| (action, *bind))
    }

    /// What a pressed key does, with the key it has here.
    fn lookup(
        &self,
        key: &Key,
        ctrl: bool,
        alt: bool,
        shift: bool,
    ) -> Option<(&'static Action, Bind)> {
        let pressed = pressed(key)?;
        let matches = |bind: &Bind, strict: bool| {
            bind.key == pressed
                && bind.ctrl == ctrl
                && bind.alt == alt
                && if strict {
                    bind.shift && shift
                } else {
                    !bind.shift
                }
        };
        // A key bound with shift wins over the same key bound without.
        [true, false].into_iter().find_map(|strict| {
            ACTIONS
                .iter()
                .zip(&self.0)
                .find(|(_, bind)| matches(bind, strict))
                .map(|(action, bind)| (action, *bind))
        })
    }
}

/// A pressed key as a [`Bind`] names it: a letter in lower case, Space by
/// name. `None` for one no bind names.
fn pressed(key: &Key) -> Option<Pressed> {
    match key.as_ref() {
        Key::Named(named) => Some(Pressed::Named(named)),
        Key::Character(text) => {
            let mut chars = text.chars();
            match (chars.next(), chars.next()) {
                (Some(' '), None) => Some(Pressed::Named(Named::Space)),
                (Some(c), None) => Some(Pressed::Char(c.to_lowercase().next().unwrap_or(c))),
                _ => None,
            }
        }
        _ => None,
    }
}

/// The keys in use: the defaults until [`configure`] says otherwise. One
/// for the whole app, since the key listener and every label read it.
static KEYMAP: RwLock<Option<Keymap>> = RwLock::new(None);

fn keymap() -> Keymap {
    #[cfg(test)]
    if let Some(map) = MOVED.with(|moved| moved.borrow().clone()) {
        return map;
    }
    let map = KEYMAP.read().unwrap_or_else(|e| e.into_inner());
    map.clone().unwrap_or_else(Keymap::defaults)
}

#[cfg(test)]
thread_local! {
    /// The keys a test moved, for its own thread: [`KEYMAP`] is the whole
    /// process's, and tests run side by side.
    static MOVED: std::cell::RefCell<Option<Keymap>> = const { std::cell::RefCell::new(None) };
}

/// The usual keys with `moved` (action name, key) over them, for the test
/// on this thread until what this returns is dropped.
#[cfg(test)]
pub(crate) fn move_keys(moved: &[(&str, &str)]) -> MovedKeys {
    let changed = moved
        .iter()
        .map(|(name, key)| (name.to_string(), key.to_string()))
        .collect();
    let map = Keymap::with(&changed).expect("the moved keys read");
    MOVED.with(|moved| *moved.borrow_mut() = Some(map));
    MovedKeys
}

/// Puts the usual keys back for the test's thread when dropped.
#[cfg(test)]
pub(crate) struct MovedKeys;

#[cfg(test)]
impl Drop for MovedKeys {
    fn drop(&mut self) {
        MOVED.with(|moved| moved.borrow_mut().take());
    }
}

/// Uses the config's `[keys]`. On an entry that's wrong, says why and
/// keeps the keys as they were.
pub fn configure(changed: &BTreeMap<String, String>) -> Result<(), String> {
    let map = Keymap::with(changed)?;
    *KEYMAP.write().unwrap_or_else(|e| e.into_inner()) = Some(map);
    Ok(())
}

/// Whether the next key pressed is being recorded for the settings, not
/// acted on.
static RECORDING: AtomicBool = AtomicBool::new(false);

/// Starts or stops recording: while on, a key press becomes
/// [`Message::KeyRecorded`] with the key as the config writes it, and
/// Escape alone gives it up.
pub fn record(on: bool) {
    RECORDING.store(on, Ordering::Relaxed);
}

/// A key press as the config writes it (`ctrl+shift+n`), or `None` for a
/// key that has no name here, such as a modifier on its own.
fn as_written(key: &Key, modifiers: keyboard::Modifiers) -> Option<String> {
    let key = match key.as_ref() {
        Key::Named(named) => NAMED.iter().find(|(_, n, _)| *n == named)?.0.to_string(),
        Key::Character(text) => {
            let mut chars = text.chars();
            match (chars.next(), chars.next()) {
                (Some(' '), None) => "space".to_string(),
                (Some(c), None) => c.to_lowercase().to_string(),
                _ => return None,
            }
        }
        _ => return None,
    };
    let mut parts = Vec::new();
    if modifiers.command() {
        parts.push("ctrl");
    }
    if modifiers.alt() {
        parts.push("alt");
    }
    if modifiers.shift() {
        parts.push("shift");
    }
    parts.push(&key);
    Some(parts.join("+"))
}

/// A key as a button shows it, from how the config writes it; as written
/// when it doesn't read.
pub fn shown(written: &str) -> String {
    written
        .parse::<Bind>()
        .map_or_else(|_| written.to_string(), |bind| bind.to_string())
}

/// The key that does `op`, as a button shows it: "Ctrl+N".
pub fn label(op: Op) -> String {
    keymap().label(op)
}

/// "New plan · Ctrl+N": what a button does and its key.
pub fn with_key(what: &str, op: Op) -> String {
    format!("{what} · {}", label(op))
}

/// How the key that does `op` waits while a search is typed
/// ([`Keymap::waits`]).
pub fn waits(op: Op) -> Waits {
    keymap().waits(op)
}

/// Held by the tests that press Escape through [`key_event`]: one that
/// has a menu claim it must not have its claim taken by another's press.
#[cfg(test)]
pub(crate) static ESCAPE_CLAIMS: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// A key press as a message: an op, or text typed while the search box
/// didn't have focus, which goes into it. Held keys don't repeat (except
/// picking), so holding Ctrl+B can't flicker the projector.
///
/// A key that acts only with the search closed is sent as both the op and
/// what it types, since only the app knows whether the search is open,
/// and is told once it is let go of.
pub fn key_event(
    event: iced::Event,
    status: event::Status,
    _: iced::window::Id,
) -> Option<Message> {
    // The search box types such a key again each time it repeats, held
    // down, with no word of the repeat: the app goes by when it is let go.
    if let iced::Event::Keyboard(keyboard::Event::KeyReleased { key, .. }) = &event {
        return acts_if_closed(key).map(|_| Message::Search(SearchMsg::Released));
    }
    let iced::Event::Keyboard(keyboard::Event::KeyPressed {
        key,
        modifiers,
        repeat,
        text,
        ..
    }) = event
    else {
        return None;
    };
    // An open menu took the key for itself (it is on top of everything):
    // Escape that closed it mustn't also close what it was in.
    if lantern_ui::claim::take(&key) {
        return None;
    }
    if RECORDING.load(Ordering::Relaxed) {
        if repeat {
            return None;
        }
        let escape = key == Key::Named(Named::Escape) && modifiers.is_empty();
        return match as_written(&key, modifiers) {
            _ if escape => Some(Message::KeyRecorded(None)),
            Some(written) => Some(Message::KeyRecorded(Some(written))),
            None => None,
        };
    }
    let used = status == event::Status::Captured;
    let ctrl = modifiers.command();
    let alt = modifiers.alt();
    if let Some((action, bind)) = keymap().lookup(&key, ctrl, alt, modifiers.shift()) {
        let (op, when) = (action.op, action.when);
        if when == When::Unused && used {
            return None;
        }
        if when == When::Closed {
            // A field typed it; held down, it only ever types.
            let typed = text
                .filter(|text| !text.chars().any(char::is_control))
                .map(|text| text.to_string());
            return match (used, repeat, typed) {
                (true, ..) => None,
                (false, true, typed) => typed.map(|typed| Message::Search(SearchMsg::Type(typed))),
                (false, false, typed) => Some(Message::Search(SearchMsg::KeyIfClosed {
                    op,
                    typed: typed.unwrap_or_default(),
                })),
            };
        }
        let repeats = matches!(op, Op::PickNext | Op::PickPrev);
        return (repeats || !repeat).then_some(Message::Key {
            op,
            waits: action.waits_on(bind),
        });
    }
    let typed = text.filter(|text| !text.chars().any(char::is_control))?;
    (!used && !ctrl && !alt).then(|| Message::Search(SearchMsg::Type(typed.to_string())))
}

/// What the key that typed `typed` does while the search is closed, when
/// it acts only then (Space, which goes on): the op [`key_event`] sends
/// for it when no field has the keyboard.
pub fn if_closed(typed: &str) -> Option<Op> {
    acts_if_closed(&Key::Character(typed.into()))
}

/// The op of `key` if it acts only while the search is closed.
fn acts_if_closed(key: &Key) -> Option<Op> {
    let (action, _) = keymap().lookup(key, false, false, false)?;
    (action.when == When::Closed).then_some(action.op)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: Key, modifiers: keyboard::Modifiers, status: event::Status) -> Option<Message> {
        let text = match &key {
            Key::Character(c) => Some(c.clone()),
            _ => None,
        };
        let event = iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers,
            text,
            repeat: false,
        });
        key_event(event, status, iced::window::Id::unique())
    }

    fn op(message: Option<Message>) -> Option<(Op, Waits)> {
        match message {
            Some(Message::Key { op, waits }) => Some((op, waits)),
            _ => None,
        }
    }

    const NONE: keyboard::Modifiers = keyboard::Modifiers::empty();
    const CTRL: keyboard::Modifiers = keyboard::Modifiers::CTRL;
    const TYPING: event::Status = event::Status::Captured;
    const FREE: event::Status = event::Status::Ignored;

    #[test]
    fn ctrl_keys_work_while_typing() {
        let ctrl = |c: &str| op(press(Key::Character(c.into()), CTRL, TYPING));
        assert_eq!(ctrl("b"), Some((Op::Blackout, Waits::No)));
        // Ctrl+A is the search box's own: it selects what's typed.
        assert_eq!(ctrl("A"), None);
        assert_eq!(
            op(press(Key::Named(Named::Enter), CTRL, TYPING)),
            Some((Op::AddToPlan, Waits::No))
        );
        assert_eq!(ctrl("s"), Some((Op::Save, Waits::No)));
        assert_eq!(ctrl("q"), None);
        // Alt+Enter is standby; Ctrl+Enter, the plan.
        assert_eq!(
            op(press(
                Key::Named(Named::Enter),
                keyboard::Modifiers::ALT,
                TYPING
            )),
            Some((Op::Standby, Waits::No))
        );
        assert_eq!(
            op(press(Key::Named(Named::Space), CTRL, TYPING)),
            Some((Op::PlayPause, Waits::No))
        );
        assert_eq!(
            op(press(
                Key::Named(Named::ArrowUp),
                keyboard::Modifiers::ALT,
                TYPING
            )),
            Some((Op::MoveUp, Waits::No))
        );
    }

    #[test]
    fn letters_and_space_type_instead_of_acting() {
        assert!(
            matches!(press(Key::Character("b".into()), NONE, FREE), Some(Message::Search(SearchMsg::Type(t))) if t == "b")
        );
        assert!(
            press(Key::Character("b".into()), NONE, TYPING).is_none(),
            "the box typed it"
        );
        assert!(op(press(Key::Named(Named::Space), NONE, FREE)).is_none());
    }

    #[test]
    fn space_goes_on_only_where_it_cannot_type() {
        // Outside a field it is sent as both: the app knows whether the
        // search is open.
        assert!(matches!(
            press(Key::Character(" ".into()), NONE, FREE),
            Some(Message::Search(SearchMsg::KeyIfClosed { op: Op::Next, typed })) if typed == " "
        ));
        assert!(
            press(Key::Character(" ".into()), NONE, TYPING).is_none(),
            "the box typed it"
        );
        assert_eq!(op_named("space"), Some(Op::Next));
        assert_eq!(op_named("ctrl+shift+b"), Some(Op::Clear));
        assert_eq!(
            op(press(
                Key::Character("B".into()),
                CTRL | keyboard::Modifiers::SHIFT,
                TYPING
            )),
            Some((Op::Clear, Waits::No)),
            "beside blackout, and not blackout"
        );
    }

    #[test]
    fn arrows_step_only_through_an_empty_search() {
        let _escape = ESCAPE_CLAIMS.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(
            op(press(Key::Named(Named::ArrowRight), NONE, TYPING)),
            Some((Op::In, Waits::Arrows))
        );
        assert_eq!(
            op(press(Key::Named(Named::PageDown), NONE, FREE)),
            Some((Op::Next, Waits::No))
        );
        assert!(
            press(Key::Named(Named::Enter), NONE, TYPING).is_none(),
            "the box submits"
        );
        assert_eq!(
            op(press(Key::Named(Named::Escape), NONE, TYPING)),
            Some((Op::ClearSearch, Waits::No))
        );
        assert_eq!(
            op(press(Key::Named(Named::Backspace), NONE, TYPING)),
            Some((Op::DropBang, Waits::Arrows)),
            "only an empty box gives up its chip"
        );
    }

    #[test]
    fn a_key_an_open_menu_claimed_is_not_the_apps() {
        let _escape = ESCAPE_CLAIMS.lock().unwrap_or_else(|e| e.into_inner());
        let escape = Key::Named(Named::Escape);
        lantern_ui::claim::claim(&escape);
        assert!(
            press(escape.clone(), NONE, TYPING).is_none(),
            "the menu closed on it"
        );
        assert_eq!(
            op(press(escape, NONE, TYPING)),
            Some((Op::ClearSearch, Waits::No)),
            "the next Escape, with no menu open, is the app's"
        );
    }

    #[test]
    fn script_key_names_match_the_table() {
        assert_eq!(op_named("Enter"), Some(Op::Enter));
        assert_eq!(op_named("pagedown"), Some(Op::Next));
        assert_eq!(op_named("Ctrl+B"), Some(Op::Blackout));
        assert_eq!(op_named("ctrl+space"), Some(Op::PlayPause));
        assert_eq!(op_named("b"), None);
        assert_eq!(op_named("ctrl+2"), Some(Op::Mode(Mode::Show)));
        assert_eq!(op_named("ctrl+3"), None, "two modes, two keys");
        assert_eq!(op_named("ctrl+z"), Some(Op::Undo));
        assert_eq!(op_named("ctrl+shift+z"), Some(Op::Redo));
    }

    #[test]
    fn a_pressed_key_is_written_as_the_config_would() {
        let shift = keyboard::Modifiers::SHIFT;
        let written = |key: Key, modifiers| as_written(&key, modifiers);
        assert_eq!(
            written(Key::Character("t".into()), CTRL).as_deref(),
            Some("ctrl+t")
        );
        assert_eq!(
            written(Key::Character("N".into()), CTRL | shift).as_deref(),
            Some("ctrl+shift+n")
        );
        assert_eq!(written(Key::Named(Named::F9), NONE).as_deref(), Some("f9"));
        assert_eq!(
            written(Key::Named(Named::Space), CTRL).as_deref(),
            Some("ctrl+space")
        );
        assert_eq!(
            written(Key::Named(Named::Control), CTRL),
            None,
            "a modifier alone"
        );
        assert_eq!(shown("ctrl+shift+n"), "Ctrl+Shift+N");
        assert_eq!(shown("nonsense"), "nonsense");
    }

    #[test]
    fn keys_read_as_written_and_show_as_labels() {
        let label = |text: &str| text.parse::<Bind>().map(|bind| bind.to_string());
        assert_eq!(label("ctrl+n").as_deref(), Ok("Ctrl+N"));
        assert_eq!(label(" Alt+Up ").as_deref(), Ok("Alt+↑"));
        assert_eq!(label("pagedown").as_deref(), Ok("PgDn"));
        assert_eq!(label("ctrl+shift+s").as_deref(), Ok("Ctrl+Shift+S"));
        assert_eq!(label("ctrl+,").as_deref(), Ok("Ctrl+,"));
        assert_eq!(label("ctrl++").as_deref(), Ok("Ctrl++"));
        assert_eq!("esc".parse::<Bind>().unwrap().written(), "escape");
        assert!(label("k").unwrap_err().contains("would type"));
        assert!(label("ctrl+banana").is_err());
        assert!(label("hyper+k").is_err());
        for action in ACTIONS {
            let bind: Bind = action.key.parse().unwrap();
            assert_eq!(bind.written(), action.key, "{}", action.name);
        }
    }

    #[test]
    fn the_config_changes_keys_and_says_what_is_wrong() {
        let with = |pairs: &[(&str, &str)]| {
            Keymap::with(
                &pairs
                    .iter()
                    .map(|(name, key)| (name.to_string(), key.to_string()))
                    .collect(),
            )
        };
        assert_eq!(with(&[]).unwrap(), Keymap::defaults());
        let map = with(&[("new", "ctrl+t"), ("blackout", "f9")]).unwrap();
        assert_eq!(map.label(Op::New), "Ctrl+T");
        assert_eq!(map.label(Op::Blackout), "F9");
        let ctrl = |c: &str| map.lookup(&Key::Character(c.into()), true, false, false);
        assert_eq!(ctrl("t").map(|(action, _)| action.op), Some(Op::New));
        assert!(ctrl("n").is_none(), "the old key is free");
        assert_eq!(
            map.changed(),
            [("blackout", "f9"), ("new", "ctrl+t")]
                .into_iter()
                .map(|(name, key)| (name.to_string(), key.to_string()))
                .collect()
        );
        assert!(
            with(&[("fly", "ctrl+f")])
                .unwrap_err()
                .contains("no key called")
        );
        assert!(with(&[("new", "n")]).unwrap_err().contains("would type"));
        let clash = with(&[("new", "ctrl+s")]).unwrap_err();
        assert!(clash.contains("save") && clash.contains("new"), "{clash}");
        // Shift makes a different key of the same letter.
        let map = with(&[("plans", "ctrl+shift+n")]).unwrap();
        let n = |shift| map.lookup(&Key::Character("N".into()), true, false, shift);
        assert_eq!(n(true).map(|(action, _)| action.op), Some(Op::Open));
        assert_eq!(n(false).map(|(action, _)| action.op), Some(Op::New));
        // A config from when Run and Live were modes still reads.
        let map = with(&[("run-mode", "f2"), ("live-mode", "f3"), ("new", "ctrl+t")]).unwrap();
        assert_eq!(map.label(Op::Mode(Mode::Show)), "F3");
        assert_eq!(map.label(Op::New), "Ctrl+T");
        let map = with(&[("live-mode", "f3"), ("show-mode", "f4")]).unwrap();
        assert_eq!(map.label(Op::Mode(Mode::Show)), "F4", "the new name wins");
        // Run moved off Ctrl+2 and something else put there: both still read.
        let map = with(&[("run-mode", "f9"), ("blackout", "ctrl+2")]).unwrap();
        assert_eq!(map.label(Op::Mode(Mode::Show)), "F9");
    }
}
