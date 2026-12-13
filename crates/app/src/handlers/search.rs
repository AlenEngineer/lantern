//! The search box, the live sources it asks, and the YouTube picker.

use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::Task;
use iced::widget::{operation, scrollable};
use lantern_engine::{SearchStream, SourceId};

use crate::dashboard::{RESULTS, SEARCH_BOX};
use crate::handlers::plan_edit::typed_into;
use crate::library::search::SearchMsg;
use crate::media::{web_player, yt_titles};
use crate::output::outputs;
use crate::{App, Message, after, in_thread, keys, log, stage};

impl App {
    pub(crate) fn handle_search(&mut self, message: SearchMsg) -> Task<Message> {
        match message {
            SearchMsg::PickOnYoutube => {
                if self
                    .searching
                    .picker
                    .as_mut()
                    .is_some_and(web_player::WebPlayer::alive)
                {
                    return Task::none();
                }
                let address =
                    lantern_source_youtube::key::browser_search(self.searching.search.text());
                let profile = stage::cache_dir().join("youtube-picker");
                match web_player::WebPlayer::pick(&address, &profile) {
                    Ok(picker) => {
                        self.searching.picker = Some(picker);
                        self.searching.picker_placed = false;
                    }
                    Err(err) => log(format!("picker: {err}")),
                }
            }
            SearchMsg::Picked(id) => {
                let source = SourceId::new("youtube").expect("a valid source id");
                let video = Arc::new(lantern_source_link::youtube_video(&source, &id));
                self.searching.search.add_pick(video, &self.engine.0);
                self.tell_picker(None);
                let asked = id.clone();
                return Task::perform(
                    in_thread(move || Ok(yt_titles::fetch(&asked))),
                    move |found| {
                        Message::Search(SearchMsg::PickTitled(
                            id.clone(),
                            found.and_then(|found| found),
                        ))
                    },
                );
            }
            SearchMsg::PickTitled(id, Ok(title)) => {
                let source = SourceId::new("youtube").expect("a valid source id");
                let mut video = lantern_source_link::youtube_video(&source, &id);
                video.title = title.title.clone();
                if let Some(channel) = &title.channel {
                    video.subtitle = Some(channel.clone());
                }
                let video = video.with_meta(
                    lantern_source_youtube::FETCHED,
                    yt_titles::now().to_string(),
                );
                if self.searching.search.replace(Arc::new(video)) {
                    self.tell_picker(Some(&title.title));
                }
            }
            SearchMsg::PickTitled(_, Err(err)) => log(format!("picker: {err}")),
            SearchMsg::Query(query) => {
                // The box can have the keyboard with the search closed
                // (after Esc, say). On the spine a key that acts only then,
                // typed into the empty box, does what it does with the box
                // let go: Space is the press, once however long it is held,
                // and nothing is typed. Letters open the search.
                if !self.searching.open
                    && self.searching.search.query.is_empty()
                    && self.spine_shown()
                    && let Some(op) = keys::if_closed(&query)
                {
                    if std::mem::replace(&mut self.searching.held, true) {
                        return Task::none();
                    }
                    let key = SearchMsg::KeyIfClosed { op, typed: query };
                    return self.update(Message::Search(key));
                }
                return self.query(query);
            }
            SearchMsg::Released => self.searching.held = false,
            SearchMsg::Paused(edit) => {
                if let Some(stream) = self.searching.search.start_live(edit, &self.engine.0) {
                    return live_search(stream);
                }
            }
            SearchMsg::Searched(ticket, event) => {
                // Each search hears only the ticket it is waiting on.
                self.searching
                    .search
                    .live_event(ticket, &event, &self.engine.0);
                self.phone.search.live_event(ticket, &event, &self.engine.0);
            }
            SearchMsg::Done(ticket) => {
                self.searching.search.live_done(ticket);
                self.phone.search.live_done(ticket);
            }
            SearchMsg::Pick(id) => {
                if let Some(resource) = self.searching.search.pick(&id) {
                    self.engine.0.preview(resource);
                }
            }
            SearchMsg::Bang(bang) => return self.complete(format!("!{bang} ")),
            // Typing goes to the search box, which the settings and an
            // open ring cover: what owns the keyboard says.
            SearchMsg::Type(_) | SearchMsg::KeyIfClosed { .. }
                if !self.input_scope().admits_typing() => {}
            SearchMsg::KeyIfClosed { typed, .. } if self.searching.open => {
                return self.update(Message::Search(SearchMsg::Type(typed)));
            }
            // Someone typing a search into a closed box hasn't asked for
            // the next step: the Space between their words is let go.
            SearchMsg::KeyIfClosed { op, .. } => {
                if self.searching.stray.is_some_and(|at| at.elapsed() < STRAY) {
                    self.searching.stray = Some(Instant::now());
                } else {
                    return self.op(op);
                }
            }
            // With the search closed there's nowhere to type.
            SearchMsg::Type(_) if !self.searching.open => {
                self.searching.stray = Some(Instant::now())
            }
            SearchMsg::Type(typed) => {
                let query = self.searching.typed_query(typed);
                return self.complete(query);
            }
            SearchMsg::CheckIndex => {
                let changes = self.library.0.changes();
                if changes != self.searching.index_changes {
                    self.searching.index_changes = changes;
                    self.searching.search.refresh_index(&self.engine.0);
                }
            }
        }
        Task::none()
    }

    /// Index results now, the live sources once typing pauses.
    pub(crate) fn query(&mut self, query: String) -> Task<Message> {
        // A search from anywhere (a bang row, a live slot, a script) opens it.
        self.searching.open = true;
        self.end_inline_edit(true);
        self.searching.stepping = false;
        // Typed, but for a live slot's own query (`arrive`).
        self.searching.typed = true;
        // What was searched is on stage: typing starts the next search.
        let fresh = std::mem::take(&mut self.searching.spent)
            .then(|| typed_into(&self.searching.search.query, &query))
            .flatten();
        let restarted = fresh.is_some();
        let had_bang = self.searching.search.bang().is_some();
        let edit = self
            .searching
            .search
            .edit(fresh.unwrap_or(query), &self.engine.0);
        let searched = self.searched(edit);
        if restarted {
            return Task::batch([searched, operation::move_cursor_to_end(SEARCH_BOX)]);
        }
        // A bang just became the chip: the box got shorter under the cursor.
        if !had_bang && self.searching.search.bang().is_some() {
            return Task::batch([searched, operation::move_cursor_to_end(SEARCH_BOX)]);
        }
        searched
    }

    /// After an edit of the search: the live search once typing pauses,
    /// and the results scrolled to the top.
    pub(crate) fn searched(&mut self, edit: Option<u64>) -> Task<Message> {
        let Some(edit) = edit else {
            return Task::none();
        };
        let pause = Task::perform(after(LIVE_SEARCH_PAUSE), move |()| {
            Message::Search(SearchMsg::Paused(edit))
        });
        Task::batch([
            pause,
            operation::snap_to(RESULTS, scrollable::RelativeOffset::START),
        ])
    }

    /// Puts `text` in the search box, with the cursor after it, and searches it.
    pub(crate) fn complete(&mut self, text: String) -> Task<Message> {
        Task::batch([
            self.query(text),
            operation::focus(SEARCH_BOX),
            operation::move_cursor_to_end(SEARCH_BOX),
        ])
    }

    /// Whether a search is under way: the arrows and Enter are its, and
    /// otherwise the plan pane's.
    pub(crate) fn searching(&self) -> bool {
        self.searching.open
    }

    /// The list of saved plans, when it is the one that takes the arrows
    /// and Enter (no search under way). In a show the spine draws it only
    /// then, so the list on screen is always the one Enter acts on.
    pub(crate) fn plans_listed(&self) -> Option<&[crate::plan::files::Entry]> {
        match &self.plan_files.plans.mode {
            crate::plan::files::Mode::Browsing(entries) if !self.searching() => Some(entries),
            _ => None,
        }
    }

    /// On each tick of a running service: moves a still step that goes on
    /// by itself once its time is up.
    /// Takes in what the picker said: a video picked, or that it's done.
    pub(crate) fn take_picks(&mut self) -> Task<Message> {
        let Some(picker) = &mut self.searching.picker else {
            return Task::none();
        };
        let alive = picker.alive();
        // On the operator's screen, by the dashboard, once it appears. A
        // desktop that can't be asked places it itself.
        if !self.searching.picker_placed {
            self.searching.picker_placed =
                outputs::put_beside_dashboard(picker.pid()).unwrap_or(true);
        }
        let mut tasks = Vec::new();
        for event in picker.events() {
            match event {
                web_player::Event::Picked { id } => {
                    tasks.push(Task::done(Message::Search(SearchMsg::Picked(id))))
                }
                web_player::Event::Done => self.searching.picker = None,
                _ => {}
            }
        }
        if !alive {
            self.searching.picker = None;
        }
        Task::batch(tasks)
    }

    /// Says in the picker's strip how many videos are picked, and the one
    /// just named.
    pub(crate) fn tell_picker(&mut self, added: Option<&str>) {
        let Some(picker) = &mut self.searching.picker else {
            return;
        };
        let picked = self
            .searching
            .search
            .groups()
            .iter()
            .filter(|group| group.picked)
            .map(|group| group.hits.len())
            .sum::<usize>();
        let text = match added {
            Some(title) => format!("{picked} picked · added “{title}”"),
            None => format!("{picked} picked"),
        };
        picker.send(web_player::Command::Strip { text });
    }
}

/// How long typing must pause before the live sources are asked.
pub(crate) const LIVE_SEARCH_PAUSE: Duration = Duration::from_millis(250);

/// How long after a letter typed into a closed search Space is taken for
/// part of what was being typed, and not for "go on".
pub(crate) const STRAY: Duration = Duration::from_millis(1500);

/// A live search's events as messages, tagged with its ticket. The stream
/// blocks, so a thread drains it.
pub(crate) fn live_search(stream: SearchStream) -> Task<Message> {
    let ticket = stream.ticket();
    let (send, events) = iced::futures::channel::mpsc::unbounded();
    std::thread::spawn(move || {
        for event in stream {
            if send
                .unbounded_send(Message::Search(SearchMsg::Searched(
                    ticket,
                    Arc::new(event),
                )))
                .is_err()
            {
                return;
            }
        }
        let _ = send.unbounded_send(Message::Search(SearchMsg::Done(ticket)));
    });
    Task::run(events, |message| message)
}

#[cfg(test)]
mod tests {
    use lantern_engine::Action;

    use crate::handlers::PlanEditMsg;
    use crate::handlers::tests::app;
    use crate::input::InputScope;
    use crate::keys::Op;
    use crate::library::search::SearchMsg;
    use crate::plan::edit::Part;
    use crate::plan::files::{self, PlanFilesMsg};
    use crate::{App, Message};

    /// A key as the keyboard sends it: only what the scope on top admits.
    fn key(app: &mut App, op: Op) {
        let _ = app.update(Message::Key {
            op,
            waits: crate::keys::Waits::No,
        });
    }

    #[test]
    fn a_search_source_pressed_ends_a_rename_and_has_the_keys_at_once() {
        let home = tempfile::tempdir().unwrap();
        let mut app = app(home.path());
        app.plan_files.plans.mode = files::Mode::Steps;
        let step = app.engine.0.add(None, "Prayer", Action::Blank);
        let _ = app.update(Message::PlanEdit(PlanEditMsg::EditStep(Some((
            step,
            Part::Name,
        )))));
        let _ = app.update(Message::PlanEdit(PlanEditMsg::Rename(
            step,
            "Welcome".into(),
        )));
        assert_eq!(app.input_scope(), InputScope::InlineEdit);

        // A source's row in the library.
        let _ = app.update(Message::Search(SearchMsg::Bang("yt".into())));
        assert_eq!(app.plan_edit.editing, None, "the rename is done");
        assert_eq!(app.input_scope(), InputScope::Workspace);
        let label = app.engine.0.plan().get(step).map(|step| step.label.clone());
        assert_eq!(label.as_deref(), Some("Welcome"), "kept as it was typed");

        // Down, Ctrl+Enter and Escape are the search's, with no Escape
        // first to let go of the rename.
        let _ = app.update(Message::Search(SearchMsg::Picked("dQw4w9WgXcQ".into())));
        key(&mut app, Op::PickNext);
        assert!(app.searching.search.picked().is_some(), "Down picks");
        key(&mut app, Op::AddToPlan);
        assert_eq!(app.engine.0.plan().steps().len(), 2, "Ctrl+Enter adds");
        key(&mut app, Op::ClearSearch);
        assert!(
            app.searching.search.groups().is_empty(),
            "Escape lets go of what was found"
        );
    }

    #[test]
    fn opening_the_search_ends_whatever_was_typed_in_a_row() {
        let home = tempfile::tempdir().unwrap();
        let mut app = app(home.path());
        app.plan_files.plans.mode = files::Mode::Steps;
        let step = app.engine.0.add(None, "Prayer", Action::Blank);
        // Every field that makes the scope: none of them outlasts the
        // search taking the keyboard.
        for open in [
            Message::PlanEdit(PlanEditMsg::EditStep(Some((step, Part::Length)))),
            Message::PlanEdit(PlanEditMsg::EditStarts),
            Message::PlanEdit(PlanEditMsg::EditTarget),
            Message::PlanFiles(PlanFilesMsg::EditName),
        ] {
            let _ = app.update(open.clone());
            assert_eq!(app.input_scope(), InputScope::InlineEdit, "{open:?}");
            key(&mut app, Op::Search);
            assert_eq!(app.input_scope(), InputScope::Workspace, "{open:?}");
            let _ = app.op(Op::ClearSearch);
        }

        // The plan's name is kept as typed, as a step's is.
        let _ = app.update(Message::PlanFiles(PlanFilesMsg::EditName));
        let _ = app.update(Message::PlanFiles(PlanFilesMsg::Name("Easter".into())));
        let _ = app.update(Message::Search(SearchMsg::Query("hymn".into())));
        assert_eq!(app.input_scope(), InputScope::Workspace);
        assert_eq!(app.engine.0.plan().title, "Easter");
    }
}
