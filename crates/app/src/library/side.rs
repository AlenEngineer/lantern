//! The panel beside the preview while planning: one place, three lenses.
//!
//! **Add** is the library, to build the plan from. **Look** is how what
//! is selected looks on the projector: each value says which level it
//! comes from (all plans, the plan, a section around it) and can be set
//! here instead. **Check** is what would go wrong, seen early: what isn't
//! ready, each section's time, where sound and the stage go.

use iced::widget::{Space, button, column, container, row, text, text_input, tooltip};
use iced::{Alignment, Element, Fill, Length};
use lantern_engine::{Look, LookChange, Phase, Plan, Rgb, Step, StepId};

use crate::handlers::{PlanEditMsg, SidePanelMsg};
use crate::output::outputs::Place;
use crate::plan::fill::panel::Filling;
use crate::run::ready::Level;
use crate::ui::length;
use crate::ui::look::{self, BODY, BOLD, Icon, META, Tone};
use crate::ui::widgets::{self, Filled, hinted};
use crate::{App, Message};

/// What the side panel holds: what has its place, the look being typed,
/// and a step's look and timing and layout as they are typed.
#[derive(Default)]
pub(crate) struct SidePanelState {
    /// While planning, the step whose look and timing are open under the
    /// preview, from its Look & timing: only ever the step looked at, so
    /// picking another closes them. In a run the selected step's are open
    /// under its row ([`App::card_open`]).
    pub(crate) look_and_timing: Option<StepId>,
    /// What has the panel's place. Only one thing ever does.
    pub(crate) slot: LeftSlot,
    /// The folder typed there that isn't in the plan yet: which of its
    /// folders, and as typed.
    pub(crate) plan_typed: Option<(usize, String)>,
    /// A look value as typed so far: whose, which, and the text.
    pub(crate) look_typed: Option<(Option<StepId>, Field, String)>,
    /// Where sound went when the Check lens was last opened.
    pub(crate) sound_now: Option<crate::run::before::Sound>,
    /// A quote being typed into a picked step's card, to lay out with
    /// what it shows.
    pub(crate) layout_typed: Option<(StepId, String)>,
}

/// What has the side panel's place: one of its three lenses, or a panel
/// that has the side to itself until it is done with.
///
/// It is the one owner of the place. Whatever opens says so here, and
/// whatever closes says where the place goes back to, so nothing is left
/// showing because a flag was not put down.
#[derive(Default)]
pub(crate) enum LeftSlot {
    /// The library, to build the plan from.
    #[default]
    Library,
    /// How what is selected looks.
    Look,
    /// What isn't ready.
    Check,
    /// The open plan's own settings. With `return_to` they were opened
    /// only for the plan's name to be typed: once the name is done with,
    /// that is what is back. Without, the operator opened them, and they
    /// stay until closed.
    PlanSettings { return_to: Option<Box<LeftSlot>> },
    /// The fill of a section under way.
    Fill(Box<Filling>),
}

impl LeftSlot {
    /// The lens that is there once the panel over it is done with: a lens
    /// is itself, the plan's settings give what they were opened over, and
    /// anything else the library.
    pub(crate) fn resting(&self) -> Lens {
        match self {
            LeftSlot::Library | LeftSlot::Fill(_) => Lens::Add,
            LeftSlot::Look => Lens::Look,
            LeftSlot::Check => Lens::Check,
            LeftSlot::PlanSettings { return_to } => {
                return_to.as_deref().map_or(Lens::Add, LeftSlot::resting)
            }
        }
    }
}

impl std::convert::From<Lens> for LeftSlot {
    fn from(lens: Lens) -> LeftSlot {
        match lens {
            Lens::Add => LeftSlot::Library,
            Lens::Look => LeftSlot::Look,
            Lens::Check => LeftSlot::Check,
        }
    }
}

impl SidePanelState {
    /// The lens in the panel, or the one under what has its place.
    pub(crate) fn lens(&self) -> Lens {
        self.slot.resting()
    }

    /// `lens` has the panel, whatever had it.
    pub(crate) fn show_lens(&mut self, lens: Lens) {
        self.slot = lens.into();
    }

    /// The library is the lens in sight, where a lens is: a panel that
    /// has the side to itself keeps it.
    pub(crate) fn show_library(&mut self) {
        if matches!(self.slot, LeftSlot::Look | LeftSlot::Check) {
            self.slot = LeftSlot::Library;
        }
    }

    /// Whether the plan's settings have the panel.
    pub(crate) fn plan_settings(&self) -> bool {
        matches!(self.slot, LeftSlot::PlanSettings { .. })
    }

    /// The operator opens the plan's settings: they stay until closed.
    pub(crate) fn open_plan_settings(&mut self) {
        self.slot = LeftSlot::PlanSettings { return_to: None };
    }

    /// The plan's settings open for its name to be typed, and give the
    /// place back once it is (see [`SidePanelState::name_done`]). Already
    /// open, they stay as they were opened.
    pub(crate) fn open_plan_settings_for_name(&mut self) {
        if !self.plan_settings() {
            let under: LeftSlot = self.slot.resting().into();
            self.slot = LeftSlot::PlanSettings {
                return_to: Some(Box::new(under)),
            };
        }
    }

    /// The plan's settings close: what they were opened over is back, or
    /// the library. `false` when they were not open.
    pub(crate) fn close_plan_settings(&mut self) -> bool {
        let open = self.plan_settings();
        if open {
            self.slot = self.slot.resting().into();
        }
        open
    }

    /// The plan's name is typed, or let go of: settings that were opened
    /// only for it give the place back. `true` when they did.
    pub(crate) fn name_done(&mut self) -> bool {
        match &self.slot {
            LeftSlot::PlanSettings { return_to: Some(_) } => self.close_plan_settings(),
            _ => false,
        }
    }

    /// The fill under way.
    pub(crate) fn filling(&self) -> Option<&Filling> {
        match &self.slot {
            LeftSlot::Fill(fill) => Some(fill),
            _ => None,
        }
    }

    pub(crate) fn filling_mut(&mut self) -> Option<&mut Filling> {
        match &mut self.slot {
            LeftSlot::Fill(fill) => Some(fill),
            _ => None,
        }
    }

    /// A fill has the side to itself.
    pub(crate) fn open_fill(&mut self, fill: Filling) {
        self.slot = LeftSlot::Fill(Box::new(fill));
    }

    /// The fill is over, and the library is back: what it proposed, to
    /// take into the plan or let go.
    pub(crate) fn close_fill(&mut self) -> Option<Filling> {
        match std::mem::take(&mut self.slot) {
            LeftSlot::Fill(fill) => Some(*fill),
            other => {
                self.slot = other;
                None
            }
        }
    }

    /// A panel that has the side to itself is put away, as on leaving
    /// the mode it was opened in: the lens under it is back.
    pub(crate) fn put_away(&mut self) {
        self.slot = self.slot.resting().into();
    }
}

/// One of the side panel's three lenses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lens {
    #[default]
    Add,
    Look,
    Check,
}

impl Lens {
    /// Its name on its tab.
    fn name(self) -> &'static str {
        match self {
            Lens::Add => "Library",
            Lens::Look => "Look",
            Lens::Check => "Check",
        }
    }

    /// Its own picture: none is another's, or a search's.
    fn icon(self) -> Icon {
        match self {
            Lens::Add => Icon::Folder,
            Lens::Look => Icon::Palette,
            Lens::Check => Icon::Check,
        }
    }

    fn about(self) -> &'static str {
        match self {
            Lens::Add => "Library: what there is to add to the plan",
            Lens::Look => "Look: how what is selected looks on the projector",
            Lens::Check => "Check: what isn't ready",
        }
    }
}

/// One thing a look says, as the Look lens edits it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    Background,
    /// The picture over the background colour.
    Picture,
    Text,
    Font,
    Largest,
    Smallest,
    Dim,
    Reference,
    /// The colour a lower third's band is tinted.
    Band,
}

impl Field {
    pub const ALL: [Field; 9] = [
        Field::Background,
        Field::Picture,
        Field::Text,
        Field::Font,
        Field::Largest,
        Field::Smallest,
        Field::Dim,
        Field::Reference,
        Field::Band,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Field::Background => "Background",
            Field::Picture => "Picture",
            Field::Text => "Text colour",
            Field::Font => "Font",
            Field::Largest => "Largest text",
            Field::Smallest => "Smallest text",
            Field::Dim => "Picture dimmed",
            Field::Reference => "Reference line",
            Field::Band => "Band colour",
        }
    }

    /// What its empty box says.
    pub(crate) fn placeholder(self) -> &'static str {
        match self {
            Field::Band => "the theme's",
            _ => self.name(),
        }
    }

    /// What `look` says of it, as its field shows it.
    pub(crate) fn of(self, look: &Look) -> String {
        match self {
            Field::Background => look.background.to_string(),
            Field::Picture => look
                .image
                .as_ref()
                .map(|image| image.display().to_string())
                .unwrap_or_default(),
            Field::Text => look.text.to_string(),
            Field::Font => look.font.clone().unwrap_or_default(),
            Field::Largest => look.max_size.to_string(),
            Field::Smallest => look.min_size.to_string(),
            Field::Dim => look.dim.to_string(),
            Field::Reference => match look.no_reference {
                true => "hidden".into(),
                false => "shown".into(),
            },
            Field::Band => look.band.map(|band| band.to_string()).unwrap_or_default(),
        }
    }

    /// Its colour, for the swatch beside a colour's field.
    pub(crate) fn colour(self, look: &Look) -> Option<Rgb> {
        match self {
            Field::Background => Some(look.background),
            Field::Text => Some(look.text),
            Field::Band => look.band,
            _ => None,
        }
    }

    /// Whether `change` says anything of it.
    fn set_in(self, change: &LookChange) -> bool {
        match self {
            Field::Background => change.background.is_some(),
            Field::Picture => change.image.is_some() || change.no_image,
            Field::Text => change.text.is_some(),
            Field::Font => change.font.is_some(),
            Field::Largest => change.max_size.is_some(),
            Field::Smallest => change.min_size.is_some(),
            Field::Dim => change.dim.is_some(),
            Field::Reference => change.reference.is_some(),
            Field::Band => change.band.is_some() || change.theme_band,
        }
    }

    /// Puts what was typed into `change`. `false` when it can't be read
    /// (yet): then nothing is changed.
    fn put(self, change: &mut LookChange, typed: &str) -> bool {
        let typed = typed.trim();
        let size = || {
            typed
                .parse::<u16>()
                .ok()
                .filter(|size| (1..=400).contains(size))
        };
        match self {
            Field::Background => typed
                .parse()
                .map(|colour| change.background = Some(colour))
                .is_ok(),
            // Empty takes the picture away; the caller has seen that
            // anything else is a file.
            Field::Picture => {
                change.no_image = typed.is_empty();
                change.image = (!typed.is_empty()).then(|| typed.into());
                true
            }
            Field::Text => typed
                .parse()
                .map(|colour| change.text = Some(colour))
                .is_ok(),
            Field::Font => {
                if typed.is_empty() {
                    return false;
                }
                change.font = Some(typed.to_string());
                true
            }
            Field::Largest => size().map(|size| change.max_size = Some(size)).is_some(),
            Field::Smallest => size().map(|size| change.min_size = Some(size)).is_some(),
            Field::Dim => typed
                .parse::<u8>()
                .ok()
                .filter(|dim| *dim <= 100)
                .map(|dim| change.dim = Some(dim))
                .is_some(),
            Field::Reference => {
                change.reference = Some(typed == "shown");
                true
            }
            // Empty gives the band the theme's colour again.
            Field::Band if typed.is_empty() => {
                change.band = None;
                change.theme_band = true;
                true
            }
            Field::Band => typed
                .parse()
                .map(|colour| {
                    change.band = Some(colour);
                    change.theme_band = false;
                })
                .is_ok(),
        }
    }

    /// Takes it out of `change`: the level above says again.
    fn clear(self, change: &mut LookChange) {
        match self {
            Field::Background => change.background = None,
            Field::Picture => {
                change.image = None;
                change.no_image = false;
            }
            Field::Text => change.text = None,
            Field::Font => change.font = None,
            Field::Largest => change.max_size = None,
            Field::Smallest => change.min_size = None,
            Field::Dim => change.dim = None,
            Field::Reference => change.reference = None,
            Field::Band => {
                change.band = None;
                change.theme_band = false;
            }
        }
    }

    /// Makes `to` say of it what `from` says.
    fn copy(self, to: &mut Look, from: &Look) {
        match self {
            Field::Background => to.background = from.background,
            Field::Picture => to.image.clone_from(&from.image),
            Field::Text => to.text = from.text,
            Field::Font => to.font.clone_from(&from.font),
            Field::Largest => to.max_size = from.max_size,
            Field::Smallest => to.min_size = from.min_size,
            Field::Dim => to.dim = from.dim,
            Field::Reference => to.no_reference = from.no_reference,
            Field::Band => to.band = from.band,
        }
    }
}

/// A bar on a card: how full, over a track that shows on the card's
/// ground.
fn track<'a>(
    p: crate::ui::palette::Palette,
    done: f32,
    colour: iced::Color,
) -> Element<'a, Message> {
    widgets::bar(
        [
            (done, Filled::Solid(colour)),
            (1.0 - done, Filled::Solid(p.outline_variant)),
        ],
        3.0,
    )
    .into()
}

/// Where a value in the Look lens comes from.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum From {
    Here,
    Section(String),
    Plan,
    Usual,
}

/// Where `field` of the look of `target` (a step or section, or the plan
/// as `None`) comes from: itself, the nearest section around it that
/// says, the plan's own look where that differs from the `usual` one, or
/// the usual one.
pub(crate) fn origin(plan: &Plan, usual: &Look, target: Option<StepId>, field: Field) -> From {
    let from_plan = || match &plan.look {
        Some(own) if field.of(own) != field.of(usual) => From::Plan,
        _ => From::Usual,
    };
    let Some(at) = target.and_then(|id| plan.position(id)) else {
        return match from_plan() {
            From::Plan => From::Here,
            other => other,
        };
    };
    let says = |step: &Step| {
        step.look
            .as_ref()
            .is_some_and(|change| field.set_in(change))
    };
    if says(&plan.steps()[at]) {
        return From::Here;
    }
    plan.within(at)
        .into_iter()
        .rev()
        .filter_map(|id| plan.get(id))
        .find(|section| says(section))
        .map_or_else(from_plan, |section| From::Section(section.label.clone()))
}

/// What sets `field` of a look: a box to type in, with the colour beside
/// one that is a colour; for the reference line, a pill that shows or
/// hides it. `typed` is what the box holds.
pub(crate) fn look_control<'a>(
    p: crate::ui::palette::Palette,
    field: Field,
    look: &Look,
    typed: &str,
) -> Element<'a, Message> {
    if field == Field::Reference {
        let shown = !look.no_reference;
        return button(text(if shown { "Shown" } else { "Hidden" }).size(META))
            .padding([4, 10])
            .on_press(Message::SidePanel(SidePanelMsg::LookEdit(
                field,
                if shown { "hidden" } else { "shown" }.to_string(),
            )))
            .style(look::pill(
                p,
                if shown { Tone::Selected } else { Tone::Plain },
            ))
            .into();
    }
    let input = text_input(field.placeholder(), typed)
        .on_input(move |typed| Message::SidePanel(SidePanelMsg::LookEdit(field, typed)))
        .size(META)
        .padding([4, 6])
        .style(look::input(p));
    // The band left to the theme shows the theme's colour.
    let colour = match (field, field.colour(look)) {
        (_, Some(Rgb([r, g, b]))) => Some(iced::Color::from_rgb8(r, g, b)),
        (Field::Band, None) => Some(p.primary_container),
        _ => None,
    };
    match colour {
        Some(colour) => row![widgets::swatch(colour, 16.0, 4.0, p.outline), input]
            .spacing(4)
            .align_y(Alignment::Center)
            .into(),
        None => input.into(),
    }
}

/// A value set at this level says so, and a press on it gives the value
/// back to the level above.
pub(crate) fn set_here<'a>(
    p: crate::ui::palette::Palette,
    field: Field,
    size: f32,
    about: &str,
) -> Element<'a, Message> {
    hinted(
        p,
        button(text("set here ✕").size(size).font(BOLD).color(p.primary))
            .padding([3, 6])
            .on_press(Message::SidePanel(SidePanelMsg::LookReset(field)))
            .style(look::pill(p, Tone::Selected)),
        about.to_string(),
        tooltip::Position::Left,
    )
}

impl App {
    /// What the box of `field` shows for the look of `target`: what is
    /// being typed there, or else what `look` says.
    pub(crate) fn look_shown(&self, target: Option<StepId>, field: Field, look: &Look) -> String {
        match &self.side_panel.look_typed {
            Some((of, typing, typed)) if *of == target && *typing == field => typed.clone(),
            _ => field.of(look),
        }
    }

    /// Whose look the Look lens edits: the selected step or section, or
    /// with nothing selected the plan (`None`).
    fn look_target(&self) -> Option<StepId> {
        // The plan's own panel edits the plan's look, whatever is selected.
        self.selected
            .filter(|_| !self.plan_panel_open())
            .filter(|id| self.engine.0.plan().get(*id).is_some())
    }

    /// What was typed into `field` of the Look lens: kept as typed, and
    /// put into the target's look as soon as it reads as a value.
    pub(crate) fn look_edit(&mut self, field: Field, typed: String) {
        let target = self.look_target();
        let usual = self.config.stage.clone();
        let mut change = LookChange::default();
        // A picture is kept as typed until it is a file there is; then
        // it is held whole (`~` and all), as the stage reads it.
        let (typed, value) = match field {
            Field::Picture if !typed.trim().is_empty() => {
                let file = self.config_status.path();
                let dir = file.parent().unwrap_or(std::path::Path::new("."));
                let path = crate::config::resolve(
                    std::path::Path::new(typed.trim()),
                    dir,
                    self.home.as_deref(),
                );
                let value = path.is_file().then(|| path.display().to_string());
                (typed, value)
            }
            _ => (typed.clone(), Some(typed)),
        };
        if let Some(typed) = value.filter(|value| field.put(&mut change, value)) {
            let edit = lantern_engine::Edit::new("Set look");
            self.engine.0.edit_plan_as(edit, |plan| match target {
                Some(id) => {
                    if let Some(step) = plan.get_mut(id) {
                        field.put(step.look.get_or_insert_with(LookChange::default), &typed);
                    }
                }
                // The plan's own look is whole: it starts as the usual
                // one, and is dropped when it says nothing else.
                None => {
                    let own = plan.look.get_or_insert_with(|| usual.clone());
                    change.apply(own);
                    if *own == usual {
                        plan.look = None;
                    }
                }
            });
        }
        self.side_panel.look_typed = Some((target, field, typed));
    }

    /// `field` goes back to what the level above says.
    pub(crate) fn look_reset(&mut self, field: Field) {
        let target = self.look_target();
        let usual = self.config.stage.clone();
        self.side_panel.look_typed = None;
        self.engine.0.edit_plan_as(
            lantern_engine::Edit::new("Reset look"),
            |plan| match target {
                Some(id) => {
                    if let Some(step) = plan.get_mut(id) {
                        if let Some(change) = &mut step.look {
                            field.clear(change);
                        }
                        if step.look.as_ref().is_some_and(LookChange::is_empty) {
                            step.look = None;
                        }
                    }
                }
                None => {
                    if let Some(own) = &mut plan.look {
                        field.copy(own, &usual);
                        if *own == usual {
                            plan.look = None;
                        }
                    }
                }
            },
        );
    }

    /// The panel, `wide` inside its padding: its three lenses by name,
    /// then what the one in use shows. The library's find box is the
    /// library's own, under the lenses, so nothing beside it reads as a
    /// way to filter.
    pub(crate) fn side_panel(&self, wide: f32) -> Element<'_, Message> {
        // A fill under way has the panel to itself.
        if let Some(fill) = self.fill_card() {
            return fill;
        }
        // So do the open plan's own settings.
        if let Some(plan) = self.plan_card() {
            return plan;
        }
        let p = self.palette;
        let plan = self.engine.0.plan();
        let waiting = self.issues(&plan).len();
        let showing = self.side_panel.lens();
        // Each lens says what it is in a word, the one in use lit.
        let lens = |lens: Lens, count: usize| {
            let on = showing == lens;
            let ink = if on { p.primary } else { p.on_surface_variant };
            let mut content = row![
                look::icon(lens.icon(), 14.0, ink),
                text(lens.name())
                    .size(META)
                    .font(if on { BOLD } else { look::MEDIUM })
                    .color(ink)
                    .wrapping(text::Wrapping::None),
            ]
            .spacing(5)
            .align_y(Alignment::Center);
            if count > 0 {
                content = content.push(text(count.to_string()).size(META).font(BOLD).color(ink));
            }
            hinted(
                p,
                button(content)
                    .padding([6, 9])
                    .on_press(Message::SidePanel(SidePanelMsg::Lens(lens)))
                    .style(look::strip_item(
                        p,
                        if on { Tone::Selected } else { Tone::Plain },
                    )),
                lens.about().to_string(),
                tooltip::Position::Bottom,
            )
        };
        let lenses = row![
            lens(Lens::Add, 0),
            lens(Lens::Look, 0),
            lens(Lens::Check, waiting),
        ]
        .spacing(2)
        .align_y(Alignment::Center);
        let body: Element<'_, Message> = match showing {
            Lens::Add => column![self.find_box(wide), self.shelf_pane()]
                .spacing(10)
                .height(Fill)
                .into(),
            Lens::Look => widgets::scrolling(self.look_lens(&plan)).into(),
            Lens::Check => widgets::scrolling(self.check_lens(&plan)).into(),
        };
        column![lenses, body].spacing(10).height(Fill).into()
    }

    fn look_lens<'a>(&self, plan: &Plan) -> Element<'a, Message> {
        let p = self.palette;
        let target = self.look_target();
        let at = target.and_then(|id| plan.position(id));
        let look = match at {
            Some(at) => plan.look_at(at, &self.config.stage),
            None => plan
                .look
                .clone()
                .unwrap_or_else(|| self.config.stage.clone()),
        };
        // The way down to it: each level is a click away.
        let crumb = |label: String, on: bool, message: Option<Message>| {
            // A long name is cut: a crumb is one line.
            let label = match label.chars().count() > 26 {
                true => format!("{}…", label.chars().take(25).collect::<String>()),
                false => label,
            };
            button(
                text(label)
                    .size(META)
                    .font(if on { BOLD } else { look::MEDIUM }),
            )
            .padding([4, 10])
            .on_press_maybe(message)
            .style(look::pill(p, if on { Tone::Selected } else { Tone::Plain }))
        };
        let mut crumbs = row![crumb(
            "All plans".into(),
            false,
            Some(Message::Key {
                op: crate::keys::Op::Settings,
                waits: crate::keys::Waits::No,
            }),
        )]
        .spacing(4);
        crumbs = crumbs.push(crumb(
            plan.title.clone(),
            target.is_none(),
            Some(Message::SidePanel(SidePanelMsg::Unselect)),
        ));
        if let Some(at) = at {
            for id in plan.within(at) {
                if let Some(section) = plan.get(id) {
                    crumbs = crumbs.push(crumb(
                        section.label.clone(),
                        false,
                        Some(Message::PlanEdit(PlanEditMsg::Select(id))),
                    ));
                }
            }
            crumbs = crumbs.push(crumb(plan.steps()[at].label.clone(), true, None));
        }
        let holds = match at.map(|at| &plan.steps()[at]) {
            Some(step) if step.is_section() => {
                "Holds for everything in this section, unless a step sets its own."
            }
            Some(_) => "For this step only.",
            None => "Holds for the whole plan, unless a section or a step sets its own.",
        };
        let mut fields = column![].spacing(8);
        for field in Field::ALL {
            let from = origin(plan, &self.config.stage, target, field);
            let here = matches!(from, From::Here);
            let typed = self.look_shown(target, field, &look);
            let control = look_control(p, field, &look, &typed);
            let origin: Element<'a, Message> = match from {
                From::Here => set_here(p, field, META, "Back to what the level above gives"),
                From::Section(name) => text(format!("from {name}"))
                    .size(META)
                    .color(p.on_surface_variant)
                    .into(),
                From::Plan => text("from the plan")
                    .size(META)
                    .color(p.on_surface_variant)
                    .into(),
                From::Usual => text("from all plans")
                    .size(META)
                    .color(p.on_surface_variant)
                    .into(),
            };
            fields = fields.push(
                column![
                    row![
                        text(field.name())
                            .size(META)
                            .font(if here { BOLD } else { look::MEDIUM })
                            .color(if here {
                                p.primary
                            } else {
                                p.on_surface_variant
                            }),
                        Space::new().width(Fill),
                        origin,
                    ]
                    .align_y(Alignment::Center),
                    control,
                ]
                .spacing(4),
            );
        }
        column![
            crumbs.wrap(),
            text(holds).size(META).color(p.on_surface_variant),
            fields,
        ]
        .spacing(12)
        .into()
    }

    fn check_lens<'a>(&self, plan: &Plan) -> Element<'a, Message> {
        let p = self.palette;
        let card = |content: Element<'a, Message>| {
            container(content)
                .width(Fill)
                .padding([8, 10])
                .style(move |_| container::Style {
                    background: Some(p.surface_container_highest.into()),
                    border: iced::Border {
                        radius: 12.0.into(),
                        ..iced::Border::default()
                    },
                    ..container::Style::default()
                })
        };
        let mut body = column![].spacing(10);
        // What isn't ready, each a click from its step.
        let issues = self.issues(plan);
        if issues.is_empty() {
            body = body.push(card(
                row![
                    look::icon(Icon::Check, 16.0, p.primary),
                    text("Every step is ready").size(BODY).color(p.on_surface)
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .into(),
            ));
        }
        for issue in issues {
            let colour = match issue.level {
                Level::Problem => p.error,
                Level::Waiting => p.tertiary,
            };
            let step = plan.get(issue.step);
            let label = step.map_or_else(String::new, |step| step.label.clone());
            // What is coming in has a ring for how far; what is wrong
            // says what, under its name.
            let coming = step.and_then(|step| match &step.action {
                lantern_engine::Action::Show { resource } => self.download_part(resource),
                _ => None,
            });
            let name = container(text(label).size(BODY).wrapping(text::Wrapping::None))
                .width(Fill)
                .clip(true);
            let row: Element<'a, Message> = match coming {
                Some(part) => row![
                    look::ring(part, 18.0, colour),
                    name,
                    text(format!("{:.0}%", part * 100.0))
                        .size(META)
                        .color(colour),
                ]
                .spacing(10)
                .align_y(Alignment::Center)
                .into(),
                None => column![name, text(issue.what).size(META).color(colour)]
                    .spacing(2)
                    .into(),
            };
            body = body.push(
                button(row)
                    .width(Fill)
                    .padding([8, 10])
                    .on_press(Message::PlanEdit(PlanEditMsg::Select(issue.step)))
                    .style(look::row_filled(p, p.surface_container_highest)),
            );
        }
        // Each of the plan's own sections against its time.
        let timing = self.timing();
        let mut times = column![].spacing(8);
        let mut any = false;
        for section in &timing.sections {
            if !plan
                .get(section.id)
                .is_some_and(|step| step.depth() == Some(0))
            {
                continue;
            }
            any = true;
            let planned = match section.phase {
                Phase::Coming { planned } => planned,
                Phase::Running { expected, .. } => expected,
                Phase::Done { took } => took.unwrap_or_default(),
            };
            let (words, full, colour) = match section.budget {
                Some(budget) if !budget.is_zero() => (
                    format!(
                        "{}/{}",
                        (planned.as_secs() + 30) / 60,
                        (budget.as_secs() + 30) / 60
                    ),
                    planned.as_secs_f32() / budget.as_secs_f32(),
                    if planned > budget {
                        p.tertiary
                    } else {
                        p.primary
                    },
                ),
                _ => (length::clock(planned), 1.0, p.primary),
            };
            times = times.push(
                column![
                    row![
                        look::icon(Icon::Clock, 15.0, colour),
                        container(
                            text(section.title.clone())
                                .size(BODY)
                                .wrapping(text::Wrapping::None)
                        )
                        .width(Fill)
                        .clip(true),
                        text(words).size(META).color(colour),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    track(p, full, colour),
                ]
                .spacing(5),
            );
        }
        if any {
            body = body.push(card(times.into()));
        }
        // Where sound and the stage go, as they stood when this lens was
        // opened.
        let sound: Element<'a, Message> = match &self.side_panel.sound_now {
            Some(sound) => {
                let off = sound.muted || sound.volume < 0.01;
                let colour = if off { p.error } else { p.primary };
                row![
                    look::icon(Icon::Sound, 16.0, colour),
                    container(
                        text(if sound.output.is_empty() {
                            "Sound".to_string()
                        } else {
                            sound.output.clone()
                        })
                        .size(BODY)
                        .wrapping(text::Wrapping::None)
                    )
                    .width(Fill)
                    .clip(true),
                    container(track(
                        p,
                        if sound.muted { 0.0 } else { sound.volume },
                        colour
                    ))
                    .width(44),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .into()
            }
            None => row![
                look::icon(Icon::Sound, 16.0, p.on_surface_variant),
                text("?").size(BODY).color(p.on_surface_variant)
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into(),
        };
        let screen = match &self.windows.place {
            Some(Place::Preferred(name) | Place::Remembered(name) | Place::Spare(name)) => {
                (name.clone(), p.on_surface)
            }
            Some(Place::Nowhere) | None => ("No projector".to_string(), p.on_surface_variant),
        };
        body = body.push(card(
            column![
                sound,
                row![
                    look::icon(
                        if self
                            .windows
                            .place
                            .as_ref()
                            .is_some_and(|place| *place != Place::Nowhere)
                        {
                            Icon::Screen
                        } else {
                            Icon::ScreenOff
                        },
                        16.0,
                        screen.1
                    ),
                    text(screen.0).size(BODY).color(screen.1)
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .spacing(8)
            .into(),
        ));
        body.width(Length::Fill).into()
    }
}

#[cfg(test)]
mod tests {
    use lantern_engine::Action;

    use super::*;

    #[test]
    fn a_value_says_which_level_it_comes_from() {
        let usual = Look::default();
        let mut plan = Plan::new("Sabbath");
        let music = plan.section("Music", None);
        let praise = plan.section("Praise", None);
        let song = plan.push("Song", Action::Blank);
        assert!(plan.nest(praise, true));
        let field = Field::Background;
        // Nothing says: the look for all plans.
        assert_eq!(origin(&plan, &usual, Some(song), field), From::Usual);
        assert_eq!(origin(&plan, &usual, None, field), From::Usual);
        // The plan's own look, where it differs.
        plan.look = Some(Look {
            background: Rgb([1, 2, 3]),
            ..Look::default()
        });
        assert_eq!(origin(&plan, &usual, Some(song), field), From::Plan);
        assert_eq!(origin(&plan, &usual, None, field), From::Here);
        assert_eq!(origin(&plan, &usual, Some(song), Field::Font), From::Usual);
        // The outer section, then the nearer one, then the step itself.
        let mut change = LookChange::default();
        assert!(field.put(&mut change, "#102030"));
        plan.get_mut(music).unwrap().look = Some(change.clone());
        assert_eq!(
            origin(&plan, &usual, Some(song), field),
            From::Section("Music".into())
        );
        plan.get_mut(praise).unwrap().look = Some(change.clone());
        assert_eq!(
            origin(&plan, &usual, Some(song), field),
            From::Section("Praise".into())
        );
        assert_eq!(origin(&plan, &usual, Some(praise), field), From::Here);
        plan.get_mut(song).unwrap().look = Some(change);
        assert_eq!(origin(&plan, &usual, Some(song), field), From::Here);
    }

    #[test]
    fn a_lens_has_the_panel_until_another_is_shown() {
        let mut side = SidePanelState::default();
        assert!(matches!(side.slot, LeftSlot::Library), "the library first");
        side.show_lens(Lens::Check);
        assert!(matches!(side.slot, LeftSlot::Check));
        assert_eq!(side.lens(), Lens::Check);
        // The arrows going to the library bring it into sight.
        side.show_library();
        assert!(matches!(side.slot, LeftSlot::Library));
        assert!(!side.plan_settings() && side.filling().is_none());
    }

    #[test]
    fn settings_opened_for_a_name_give_the_place_back_once_it_is_typed() {
        // + New plan: the settings open for the name, over the library.
        let mut side = SidePanelState::default();
        side.open_plan_settings_for_name();
        assert!(side.plan_settings());
        assert!(matches!(
            &side.slot,
            LeftSlot::PlanSettings { return_to: Some(under) } if matches!(**under, LeftSlot::Library)
        ));
        // Enter: the library is back, not hidden behind the settings.
        assert!(side.name_done());
        assert!(matches!(side.slot, LeftSlot::Library));
        assert!(!side.name_done(), "nothing more to give back");

        // Over another lens, that one is back.
        side.show_lens(Lens::Look);
        side.open_plan_settings_for_name();
        assert_eq!(side.lens(), Lens::Look, "the lens under them");
        assert!(side.name_done());
        assert!(matches!(side.slot, LeftSlot::Look));

        // Closed by hand before the name is done, the same.
        side.open_plan_settings_for_name();
        assert!(side.close_plan_settings());
        assert!(matches!(side.slot, LeftSlot::Look));
        assert!(!side.close_plan_settings(), "they were not open");
    }

    #[test]
    fn settings_the_operator_opened_stay_when_a_name_is_typed() {
        let mut side = SidePanelState::default();
        side.show_lens(Lens::Check);
        side.open_plan_settings();
        assert!(matches!(
            side.slot,
            LeftSlot::PlanSettings { return_to: None }
        ));
        // The name is typed in them: they were not opened for it.
        side.open_plan_settings_for_name();
        assert!(matches!(
            side.slot,
            LeftSlot::PlanSettings { return_to: None }
        ));
        assert!(!side.name_done());
        assert!(side.plan_settings(), "still open");
        // Closed, the library: the one place to go back to.
        assert!(side.close_plan_settings());
        assert!(matches!(side.slot, LeftSlot::Library));
    }

    #[test]
    fn leaving_the_mode_puts_a_panel_away_and_keeps_a_lens() {
        let mut side = SidePanelState::default();
        side.show_lens(Lens::Look);
        side.put_away();
        assert!(matches!(side.slot, LeftSlot::Look));
        side.open_plan_settings_for_name();
        side.put_away();
        assert!(matches!(side.slot, LeftSlot::Look));
        side.open_plan_settings();
        side.put_away();
        assert!(matches!(side.slot, LeftSlot::Library));
    }

    #[test]
    fn a_field_takes_only_what_reads_as_its_value() {
        let mut change = LookChange::default();
        assert!(!Field::Background.put(&mut change, "#1c"));
        assert!(Field::Background.put(&mut change, "#1c2b44"));
        assert!(!Field::Largest.put(&mut change, "0"));
        assert!(Field::Largest.put(&mut change, "72"));
        assert!(!Field::Dim.put(&mut change, "140"));
        assert!(Field::Reference.put(&mut change, "hidden"));
        assert_eq!(change.max_size, Some(72));
        assert_eq!(change.reference, Some(false));
        Field::Largest.clear(&mut change);
        assert!(!Field::Largest.set_in(&change));
    }

    #[test]
    fn a_picture_is_set_taken_away_and_given_back() {
        let mut change = LookChange::default();
        assert!(!Field::Picture.set_in(&change));
        assert!(Field::Picture.put(&mut change, "/media/night.jpg"));
        assert_eq!(change.image, Some("/media/night.jpg".into()));
        assert!(!change.no_image);
        // Emptied, the level says there is no picture: that is said too.
        assert!(Field::Picture.put(&mut change, " "));
        assert!(change.image.is_none() && change.no_image);
        assert!(Field::Picture.set_in(&change));
        Field::Picture.clear(&mut change);
        assert!(change.is_empty(), "back to what the level above gives");
    }

    #[test]
    fn a_band_takes_a_colour_or_empty_for_the_theme() {
        let mut change = LookChange::default();
        assert!(!Field::Band.put(&mut change, "navy"));
        assert!(Field::Band.put(&mut change, "#16306b"));
        assert_eq!(change.band, Some(Rgb([0x16, 0x30, 0x6b])));
        assert!(Field::Band.put(&mut change, ""));
        assert_eq!(change.band, None);
        assert!(change.theme_band && Field::Band.set_in(&change));
        Field::Band.clear(&mut change);
        assert!(change.is_empty(), "back to what the level above gives");
    }
}
