//! What is done on the rail beside the plan's steps: loops, drawn orders,
//! joins, ends and section colours.

use iced::Task;

use crate::handlers::pointer::pointer_at;
use crate::plan::rail;
use crate::{App, Message};

impl App {
    pub(crate) fn handle_rail(&mut self, message: rail::Act) -> Task<Message> {
        match message {
            rail::Act::Press { step, toggle } => {
                self.drag = None;
                self.rail.pull = Some(rail::Pull::new(step, toggle));
            }
            rail::Act::PressOrder(step, line) => {
                self.drag = None;
                self.rail.pull = Some(rail::Pull::on_order(step, line));
            }
            rail::Act::PressLoop(step, line) => {
                self.drag = None;
                self.rail.pull = Some(rail::Pull::on_loop(step, line));
            }
            rail::Act::Ring(on) => {
                self.rail.pull = None;
                self.drag = None;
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
            rail::Act::Ends(of, ending) => {
                self.remember(None);
                self.engine.0.edit_plan(|plan| {
                    if let Some(mut flow) = plan.flow_of(of) {
                        flow.ends = ending;
                        plan.set_flow(of, flow).ok();
                    }
                });
            }
            rail::Act::Unloop(of) => {
                // Its line was pressed twice: the steps the first press
                // picked are let go.
                self.plan_edit.picked.clear();
                self.rail.ring = None;
                self.rail.repeat_until.clear();
                self.remember(None);
                self.engine.0.edit_plan(|plan| plan.unloop(of));
                return self.preload();
            }
            rail::Act::Unshuffle(of) => {
                // Its line was pressed twice: the steps the first press
                // picked are let go.
                self.plan_edit.picked.clear();
                self.rail.ring = None;
                self.remember(None);
                self.engine.0.edit_plan(|plan| plan.unshuffle(of));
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
            rail::Act::SetRepeat(of, repeat) => {
                self.remember(None);
                self.engine.0.edit_plan(|plan| {
                    if let Some(mut flow) = plan.flow_of(of) {
                        flow.repeat = repeat;
                        plan.set_flow(of, flow).ok();
                    }
                });
            }
            rail::Act::SetShuffle(of, on) => {
                self.remember(None);
                let drawn = self.engine.0.edit_plan(|plan| {
                    let mut flow = plan.flow_of(of).unwrap_or_default();
                    flow.shuffle = on;
                    plan.set_flow(of, flow)
                });
                if drawn.is_err() {
                    self.refuse("a drawn order takes three steps or more, in one section");
                }
            }
            rail::Act::SectionColor(id, slot) => {
                self.remember(None);
                self.engine
                    .0
                    .edit_plan(|plan| plan.set_section_color(id, slot));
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
            rail::Act::SetJoined(of, on) => {
                self.remember(None);
                self.engine.0.edit_plan(|plan| {
                    if let Some(mut flow) = plan.flow_of(of) {
                        flow.joined = on;
                        plan.set_flow(of, flow).ok();
                    }
                });
            }
        }
        Task::none()
    }
}
