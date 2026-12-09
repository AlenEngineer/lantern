//! What is done on the rail beside the plan's steps: loops, drawn orders,
//! joins, ends and section colours.

use iced::Task;
use lantern_engine::{Edit, Flow, FlowOf, SpanError};

use crate::handlers::pointer::pointer_at;
use crate::plan::rail;
use crate::{App, Message};

impl App {
    pub(crate) fn handle_rail(&mut self, message: rail::Act) -> Task<Message> {
        match message {
            rail::Act::Press { step, toggle } => {
                self.carry.take_if(|carry| carry.is_rows());
                self.rail.pull = Some(rail::Pull::new(step, toggle));
            }
            rail::Act::PressOrder(step, line) => {
                self.carry.take_if(|carry| carry.is_rows());
                self.rail.pull = Some(rail::Pull::on_order(step, line));
            }
            rail::Act::PressLoop(step, line) => {
                self.carry.take_if(|carry| carry.is_rows());
                self.rail.pull = Some(rail::Pull::on_loop(step, line));
            }
            // A ring changes the plan: where it is locked (a run not
            // unlocked, Live) none opens, whatever asked for it.
            rail::Act::Ring(_) if !self.can_edit() => {}
            rail::Act::Ring(on) => {
                self.rail.pull = None;
                self.carry.take_if(|carry| carry.is_rows());
                self.hovered = None;
                // What the ring is on is what is selected: a step by its
                // dot, a section by its header. Its keys act on it once
                // the ring is closed.
                if let rail::RingOn::Dot(id) | rail::RingOn::All(id) = on {
                    self.selected = Some(id);
                    self.plan_edit.picked.clear();
                    self.rail.line_picked = None;
                }
                self.rail.ring = Some(rail::Ring {
                    on,
                    at: pointer_at(),
                    colors: false,
                });
                self.rail.repeat_until.clear();
                self.motion.picked_up();
                self.motion.ring_opens();
            }
            rail::Act::Colors => {
                if let Some(ring) = &mut self.rail.ring {
                    ring.colors = !ring.colors;
                }
            }
            rail::Act::RingClose => {
                self.rail.ring = None;
                self.rail.repeat_until.clear();
            }
            rail::Act::Do(id, op) => {
                self.rail.ring = None;
                self.rail.repeat_until.clear();
                self.selected = Some(id);
                self.plan_edit.picked.clear();
                self.rail.line_picked = None;
                return self.op(op);
            }
            rail::Act::Ends(of, ending) => self.set_flow(of, |flow| flow.ends = ending),
            rail::Act::Unloop(of) => {
                // Its line was pressed twice: the steps the first press
                // picked are let go.
                self.plan_edit.picked.clear();
                self.rail.ring = None;
                self.rail.repeat_until.clear();
                self.engine
                    .0
                    .edit_plan_as(Edit::new("Stop repeating"), |plan| plan.unloop(of));
                return self.preload();
            }
            rail::Act::Unshuffle(of) => {
                // Its line was pressed twice: the steps the first press
                // picked are let go.
                self.plan_edit.picked.clear();
                self.rail.ring = None;
                self.engine
                    .0
                    .edit_plan_as(Edit::new("Stop shuffling"), |plan| plan.unshuffle(of));
                return self.preload();
            }
            rail::Act::Over(step) => {
                self.rail.over = Some(step);
                self.aim_pull();
            }
            rail::Act::Left(step) => {
                if self.rail.over == Some(step) {
                    self.rail.over = None;
                }
                self.aim_pull();
            }
            rail::Act::SetRepeat(of, repeat) => self.set_flow(of, |flow| flow.repeat = repeat),
            rail::Act::SetShuffle(of, on) => self.set_flow(of, |flow| flow.shuffle = on),
            rail::Act::SectionColor(id, slot) => {
                self.engine.0.edit_plan_as(Edit::new("Set colour"), |plan| {
                    plan.set_section_color(id, slot)
                });
                if let Some(ring) = &mut self.rail.ring {
                    ring.colors = false;
                }
            }
            rail::Act::RepeatUntil(typed) => {
                self.rail.repeat_until = typed
                    .chars()
                    .filter(|c| c.is_ascii_digit() || *c == ':')
                    .take(5)
                    .collect();
                // Whose it is: what the open ring is about.
                let of = match self.rail.ring.map(|ring| ring.on) {
                    Some(rail::RingOn::Dot(id)) => Some(lantern_engine::FlowOf::Step(id)),
                    Some(rail::RingOn::Loop(of)) => Some(of),
                    _ => None,
                };
                // A whole time of day, hour and minutes: 10:3 is not yet.
                let time = Some(self.rail.repeat_until.as_str())
                    .filter(|typed| typed.contains(':'))
                    .and_then(lantern_engine::TimeOfDay::parse);
                if let (Some(of), Some(time)) = (of, time) {
                    return self.update(Message::Rail(rail::Act::SetRepeat(
                        of,
                        lantern_engine::Repeat::Until(time),
                    )));
                }
            }
            rail::Act::SetJoined(of, on) => self.set_flow(of, |flow| flow.joined = on),
        }
        Task::none()
    }

    /// Has `of` move as `change` leaves its flow, or says why it can't.
    fn set_flow(&mut self, of: FlowOf, change: impl FnOnce(&mut Flow)) {
        self.try_edit("Set flow", |plan| {
            let mut flow = plan.flow_of(of).ok_or(SpanError::Missing)?;
            change(&mut flow);
            plan.set_flow(of, flow)
        });
    }
}
