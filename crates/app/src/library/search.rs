//! The launcher's search box: what was typed, the results grouped by
//! source, and which result is picked.
//!
//! A leading bang (`!b juan 3`) asks only the sources it names. Once typed
//! with a space after it, it leaves the box for a chip beside it, so the box
//! holds only what to look for. While the box is empty or holds just a bang
//! being typed (`!y`), the list offers the bangs instead of results.
//!
//! Every edit searches the in-memory index at once. The live sources (links,
//! Bible references) run after a pause, through [`Engine::search`], and only
//! the latest live search's events are kept.

use std::sync::Arc;
use std::time::Instant;

use lantern_engine::{
    Bang, Engine, Hit, Kind, Origin, Query, Resource, ResourceId, Scope, SearchEvent, SearchStream,
};

use crate::keys::{Op, Waits};
use crate::media::web_player::WebPlayer;
use crate::media::yt_titles;

/// The dashboard's search: the box and its results, whether it is open,
/// what typing does next, and the YouTube picker beside it.
#[derive(Default)]
pub(crate) struct SearchState {
    pub(crate) search: Search,
    /// The search is open in the middle pane. Closed, the middle shows
    /// the keys, and the arrows and Enter are the plan pane's.
    pub(crate) open: bool,
    /// Something just went on stage and nothing's been typed since: the
    /// arrows step its slides even with text in the search box.
    pub(crate) stepping: bool,
    /// When a letter was last typed with the search closed, where it goes
    /// nowhere.
    pub(crate) stray: Option<Instant>,
    /// Space typed into the closed search's box went on, and isn't let go
    /// of yet: the box types it again each time the held key repeats, and
    /// that is no press.
    pub(crate) held: bool,
    /// A take just put something on stage with text in the box: what's
    /// typed next starts a new search instead of adding to the old one, and
    /// the keys a text box edits with no longer wait for what's there.
    pub(crate) spent: bool,
    /// The operator typed what is in the box: the keys a text box edits
    /// with wait for it. A slot's own query isn't typed, and a search
    /// typed before the show stops counting once the show starts.
    pub(crate) typed: bool,
    /// The library's change count the search last followed.
    pub(crate) index_changes: u64,
    /// The picker, YouTube's own site in a window, while it's open, and
    /// whether its window is on the dashboard's screen yet.
    pub(crate) picker: Option<WebPlayer>,
    pub(crate) picker_placed: bool,
}

impl SearchState {
    /// Whether the box keeps a key that `waits` so for itself while there
    /// is text in it: the arrows until a press goes to the stage
    /// ([`Self::stepping`]), the keys a text box edits with while the text
    /// is the operator's typing ([`Self::typed`]) and no take has spent it
    /// ([`Self::spent`]).
    pub(crate) fn holds(&self, waits: Waits) -> bool {
        !self.search.query.is_empty()
            && match waits {
                Waits::No => false,
                Waits::Arrows => !self.stepping,
                Waits::Edits => self.typed && !self.spent,
            }
    }

    /// What text typed into the open search makes of the query: a new
    /// query once a result went on stage, else more of the one there.
    /// The arrows are the box's again.
    pub(crate) fn typed_query(&mut self, typed: String) -> String {
        self.stepping = false;
        if std::mem::take(&mut self.spent) {
            typed
        } else {
            format!("{}{typed}", self.search.query)
        }
    }
}

/// What is typed into the search, what it finds, and the YouTube picker.
#[derive(Debug, Clone)]
pub(crate) enum SearchMsg {
    /// The search box changed.
    Query(String),
    /// The pause after this edit of the query is over.
    Paused(u64),
    /// An event from the live search with this ticket.
    Searched(u64, Arc<SearchEvent>),
    /// Every source answered the live search with this ticket.
    Done(u64),
    /// A result was picked, which previews it.
    Pick(ResourceId),
    /// A bang was clicked: start a query with it.
    Bang(String),
    /// Text typed while the search box didn't have focus: it goes there.
    Type(String),
    /// A key that types while the search is open and acts once it is
    /// closed: Space, which goes on to what is next.
    KeyIfClosed { op: Op, typed: String },
    /// That key was let go of.
    Released,
    /// Time to see whether a watched folder changed the index.
    CheckIndex,
    /// Open the picker on YouTube's search for what's typed.
    PickOnYoutube,
    /// A video picked on YouTube's site, by id (from the picker, or a script).
    Picked(String),
    /// What YouTube says a picked video is called.
    PickTitled(String, Result<yt_titles::Title, String>),
}

/// Results from one source, under its display name.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub name: String,
    source: String,
    pub hits: Vec<Arc<Resource>>,
    /// Why the source failed, if it did.
    pub error: Option<String>,
    /// Its hits are videos picked on YouTube's own site, not search results.
    pub picked: bool,
}

impl Group {
    /// The id of the source the group's hits came from.
    pub fn source(&self) -> &str {
        &self.source
    }
}

/// Where the live part of the current query stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Live {
    /// Nothing to search, or the search finished.
    Idle,
    /// Waiting out the pause after edit `n`.
    Waiting(u64),
    /// The bang's sources are on request: they're asked when Enter is
    /// pressed, not after a pause.
    OnEnter,
    /// Live search `ticket` is running.
    Running(u64),
}

#[derive(Debug)]
pub struct Search {
    /// What the search box holds: the text after the bang, once the bang
    /// has become a chip.
    pub query: String,
    /// The bang shown as a chip, without its `!`.
    bang: Option<String>,
    /// Which sources the typed query asks.
    pub scope: Scope,
    /// The bang being typed, without its `!`, while the box is empty or
    /// holds only a bang. The list then offers the bangs that start with it.
    typing_bang: Option<String>,
    /// The query the live search will run: the text after the bang, limited
    /// to its sources.
    asked: Query,
    groups: Vec<Group>,
    /// Kept by id, not position, so live results arriving above it don't
    /// move the pick to another row.
    picked: Option<ResourceId>,
    /// Results picked together, with Ctrl or Shift, in the list's order.
    many: Vec<ResourceId>,
    edits: u64,
    pub live: Live,
}

impl Default for Search {
    fn default() -> Self {
        Search {
            query: String::new(),
            bang: None,
            scope: Scope::Everything,
            typing_bang: Some(String::new()),
            asked: Query::new(""),
            groups: Vec::new(),
            picked: None,
            many: Vec::new(),
            edits: 0,
            live: Live::Idle,
        }
    }
}

/// The dashboard can't show web pages yet, so they can't be picked.
pub fn supported(resource: &Resource) -> bool {
    resource.kind != Kind::Web
}

impl Search {
    /// The operator changed the query. Shows index results (or the bangs
    /// that match) right away, and returns the edit number to start the
    /// live search with after a pause.
    pub fn edit(&mut self, query: String, engine: &Engine) -> Option<u64> {
        self.query = query;
        self.edits += 1;
        // The pick's preview goes with it: under a new query, or none
        // found, it would still offer to show what is no longer listed.
        if let Some(picked) = self.picked.take()
            && engine
                .stage()
                .preview
                .is_some_and(|scene| scene.resource.id == picked)
        {
            engine.clear_preview();
        }
        self.many.clear();
        self.groups.clear();
        self.live = Live::Idle;
        self.scope = Scope::Everything;
        let full = match &self.bang {
            Some(bang) => format!("!{bang} {}", self.query),
            None => self.query.clone(),
        };
        self.typing_bang = typing_bang(&full);
        if self.typing_bang.is_some() {
            return None;
        }
        let parsed = engine.searcher().parse(&full);
        // A bang the sources answer becomes the chip; the box keeps the rest.
        if let (None, Scope::Bang(bang)) = (&self.bang, &parsed.scope) {
            self.bang = Some(bang.bang.clone());
            self.query = parsed.query.text.clone();
        }
        self.scope = parsed.scope;
        self.asked = parsed.query;
        if matches!(self.scope, Scope::Unknown(_)) || self.asked.text.is_empty() {
            return None;
        }
        if matches!(&self.scope, Scope::Bang(bang) if bang.on_request) {
            self.live = Live::OnEnter;
            return None;
        }
        let names = source_names(engine);
        for hit in engine.search_index(&self.asked) {
            let source = hit.resource.id.source().to_string();
            self.group(&source, &names).hits.push(hit.resource);
        }
        self.live = Live::Waiting(self.edits);
        Some(self.edits)
    }

    /// The index changed under the search (a watched folder changed): its
    /// index results again, keeping the live ones and the pick while it's
    /// still there. Nothing for a search that shows no index results.
    pub fn refresh_index(&mut self, engine: &Engine) {
        let on_request = matches!(&self.scope, Scope::Bang(bang) if bang.on_request);
        if self.asked.text.is_empty()
            || self.typing_bang.is_some()
            || on_request
            || matches!(self.scope, Scope::Unknown(_))
        {
            return;
        }
        let indexed: Vec<String> = engine
            .searcher()
            .sources()
            .iter()
            .filter(|s| s.capabilities().scan)
            .map(|s| s.id().to_string())
            .collect();
        let live: Vec<Group> = std::mem::take(&mut self.groups)
            .into_iter()
            .filter(|group| !indexed.contains(&group.source))
            .collect();
        let names = source_names(engine);
        for hit in engine.search_index(&self.asked) {
            let source = hit.resource.id.source().to_string();
            self.group(&source, &names).hits.push(hit.resource);
        }
        self.groups.extend(live);
        if let Some(picked) = &self.picked
            && !self.results().any(|r| &r.id == picked)
        {
            self.picked = None;
        }
        let found: Vec<ResourceId> = self.results().map(|r| r.id.clone()).collect();
        self.many.retain(|id| found.contains(id));
    }

    /// The bangs to offer: every one while the box is empty, the matching
    /// ones while a bang is typed, none otherwise.
    pub fn bangs(&self, engine: &Engine) -> Vec<Bang> {
        let Some(prefix) = &self.typing_bang else {
            return Vec::new();
        };
        let mut bangs = engine.searcher().bangs();
        bangs.retain(|b| b.bang.starts_with(prefix.as_str()));
        bangs
    }

    /// The bang shown as a chip beside the box, without its `!`.
    pub fn bang(&self) -> Option<&str> {
        self.bang.as_deref()
    }

    /// Takes the chip away, searching the box's text everywhere again.
    pub fn drop_bang(&mut self, engine: &Engine) -> Option<u64> {
        self.bang = None;
        let query = std::mem::take(&mut self.query);
        self.edit(query, engine)
    }

    /// Empties the box and keeps the chip: the next search asks the same
    /// source, for several verses or videos in a row.
    pub fn empty(&mut self, engine: &Engine) {
        self.edit(String::new(), engine);
    }

    /// Empties the box and takes the chip away.
    pub fn clear(&mut self, engine: &Engine) {
        self.bang = None;
        self.edit(String::new(), engine);
    }

    /// The text being searched for, without the bang.
    pub fn text(&self) -> &str {
        &self.asked.text
    }

    /// The bang being typed, without its `!`, or `None` once there's text.
    pub fn typing_bang(&self) -> Option<&str> {
        self.typing_bang.as_deref()
    }

    /// What Enter turns a half-typed bang into: the first match, ready for
    /// the text (`!y` → `!yt `).
    pub fn completion(&self, engine: &Engine) -> Option<String> {
        if self.query.trim().is_empty() {
            return None;
        }
        let first = self.bangs(engine).into_iter().next()?;
        Some(format!("!{} ", first.bang))
    }

    /// The pause after edit `edit` is over. Starts the live search unless
    /// the operator kept typing.
    pub fn start_live(&mut self, edit: u64, engine: &Engine) -> Option<SearchStream> {
        (self.live == Live::Waiting(edit)).then(|| self.run(engine))
    }

    /// Enter was pressed. Starts the search an on-request bang waits for.
    pub fn start_on_enter(&mut self, engine: &Engine) -> Option<SearchStream> {
        (self.live == Live::OnEnter).then(|| self.run(engine))
    }

    fn run(&mut self, engine: &Engine) -> SearchStream {
        let stream = engine.search(self.asked.clone());
        self.live = Live::Running(stream.ticket());
        stream
    }

    /// An event from live search `ticket`. Ignored unless it is the latest.
    pub fn live_event(&mut self, ticket: u64, event: &SearchEvent, engine: &Engine) {
        if self.live != Live::Running(ticket) {
            return;
        }
        match event {
            // The edit already showed the index's results for this query.
            SearchEvent::Hits {
                origin: Origin::Index,
                ..
            } => {}
            SearchEvent::Hits {
                origin: Origin::Source(source),
                hits,
            } => self.merge(source.as_str(), hits, &source_names(engine)),
            SearchEvent::Failed { source, error } => {
                self.group(source.as_str(), &source_names(engine)).error = Some(error.clone());
            }
        }
    }

    /// Live search `ticket` has heard from every source.
    pub fn live_done(&mut self, ticket: u64) {
        if self.live == Live::Running(ticket) {
            self.live = Live::Idle;
        }
    }

    /// A live source's hits go first in its group: a parsed Bible reference
    /// or a pasted link is exactly what was asked for.
    fn merge(&mut self, source: &str, hits: &[Hit], names: &[(String, String)]) {
        if hits.is_empty() {
            return;
        }
        let group = self.group(source, names);
        let fresh: Vec<Arc<Resource>> = hits.iter().map(|hit| hit.resource.clone()).collect();
        group
            .hits
            .retain(|old| !fresh.iter().any(|new| new.id == old.id));
        group.hits.splice(0..0, fresh);
    }

    fn group(&mut self, source: &str, names: &[(String, String)]) -> &mut Group {
        let index = match self.groups.iter().position(|g| g.source == source) {
            Some(index) => index,
            None => {
                let name = names
                    .iter()
                    .find(|(id, _)| id == source)
                    .map_or(source, |(_, name)| name.as_str());
                self.groups.push(Group {
                    name: name.to_string(),
                    source: source.to_string(),
                    hits: Vec::new(),
                    error: None,
                    picked: false,
                });
                self.groups.len() - 1
            }
        };
        &mut self.groups[index]
    }

    /// A video picked on YouTube's own site: it joins the YouTube group,
    /// last, once. It stays until the query changes, like any result.
    pub fn add_pick(&mut self, video: Arc<Resource>, engine: &Engine) {
        let source = video.id.source().to_string();
        let group = self.group(&source, &source_names(engine));
        group.picked = true;
        if !group.hits.iter().any(|hit| hit.id == video.id) {
            group.hits.push(video);
        }
    }

    /// Puts `resource` in place of the result with its id (a picked video
    /// that now has its title). Whether there was one.
    pub fn replace(&mut self, resource: Arc<Resource>) -> bool {
        for group in &mut self.groups {
            if let Some(hit) = group.hits.iter_mut().find(|hit| hit.id == resource.id) {
                *hit = resource;
                return true;
            }
        }
        false
    }

    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    pub fn picked(&self) -> Option<&Arc<Resource>> {
        let id = self.picked.as_ref()?;
        self.results().find(|r| &r.id == id)
    }

    pub fn is_picked(&self, resource: &Resource) -> bool {
        self.picked.as_ref() == Some(&resource.id) || self.many.contains(&resource.id)
    }

    /// A press on the result `id` with Ctrl adds it to those picked
    /// together, or drops it; with Shift, takes all from the picked one
    /// to it; with neither, leaves it picked alone.
    pub fn pick_many(&mut self, id: &ResourceId, ctrl: bool, shift: bool) {
        if !ctrl && !shift {
            self.many.clear();
            return;
        }
        let order: Vec<ResourceId> = self.pickable().map(|r| r.id.clone()).collect();
        let at = |want: &ResourceId| order.iter().position(|id| id == want);
        if shift {
            if let (Some(from), Some(to)) = (self.picked.as_ref().and_then(at), at(id)) {
                self.many = order[from.min(to)..=from.max(to)].to_vec();
            }
            return;
        }
        if self.many.is_empty()
            && let Some(first) = self.picked.clone()
        {
            self.many.push(first);
        }
        match self.many.iter().position(|picked| picked == id) {
            Some(at) => {
                self.many.remove(at);
            }
            None => self.many.push(id.clone()),
        }
        self.many.sort_by_key(|picked| at(picked));
    }

    /// The results picked together, in the list's order: none unless
    /// there are two or more.
    pub fn together(&self) -> Vec<Arc<Resource>> {
        let all: Vec<Arc<Resource>> = self
            .pickable()
            .filter(|r| self.many.contains(&r.id))
            .cloned()
            .collect();
        match all.len() {
            0 | 1 => Vec::new(),
            _ => all,
        }
    }

    /// Picks a result, if it can be shown. Returns it.
    pub fn pick(&mut self, id: &ResourceId) -> Option<Arc<Resource>> {
        let resource = self
            .results()
            .find(|r| &r.id == id && supported(r))?
            .clone();
        self.picked = Some(resource.id.clone());
        Some(resource)
    }

    /// Picks the `n`th result that can be shown, counted from 0.
    pub fn pick_nth(&mut self, n: usize) -> Option<Arc<Resource>> {
        let id = self.pickable().nth(n)?.id.clone();
        self.pick(&id)
    }

    /// Picks the result after (or before) the picked one, stopping at the ends.
    pub fn step(&mut self, forward: bool) -> Option<Arc<Resource>> {
        let pickable: Vec<&Arc<Resource>> = self.pickable().collect();
        let at = self
            .picked
            .as_ref()
            .and_then(|id| pickable.iter().position(|r| &r.id == id));
        let next = match (at, forward) {
            (None, _) => 0,
            (Some(i), true) => (i + 1).min(pickable.len().saturating_sub(1)),
            (Some(i), false) => i.saturating_sub(1),
        };
        let id = pickable.get(next)?.id.clone();
        self.pick(&id)
    }

    /// The first result that can be shown.
    pub fn first(&self) -> Option<Arc<Resource>> {
        self.pickable().next().cloned()
    }

    /// Forgets the pick, e.g. once it went on program.
    pub fn unpick(&mut self) {
        self.picked = None;
        self.many.clear();
    }

    /// Where the picked result is in the list, from 0.0 (top) to 1.0, for scrolling to it.
    pub fn picked_offset(&self) -> Option<f32> {
        let id = self.picked.as_ref()?;
        let rows = self.results().count();
        let at = self.results().position(|r| &r.id == id)?;
        Some(if rows > 1 {
            at as f32 / (rows - 1) as f32
        } else {
            0.0
        })
    }

    fn results(&self) -> impl Iterator<Item = &Arc<Resource>> {
        self.groups.iter().flat_map(|g| g.hits.iter())
    }

    fn pickable(&self) -> impl Iterator<Item = &Arc<Resource>> {
        self.results().filter(|r| supported(r))
    }
}

/// The bang being typed, without its `!`: `Some("")` for an empty box or a
/// lone `!`, `Some("y")` for `!y`. `None` once a space follows the bang, or
/// for text without one.
fn typing_bang(query: &str) -> Option<String> {
    let query = query.trim_start();
    if query.is_empty() {
        return Some(String::new());
    }
    let bang = query.strip_prefix('!')?;
    (!bang.contains(char::is_whitespace)).then(|| bang.to_lowercase())
}

/// (id, display name) of every registered source.
fn source_names(engine: &Engine) -> Vec<(String, String)> {
    engine
        .searcher()
        .sources()
        .iter()
        .map(|s| (s.id().to_string(), s.name().to_string()))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::Duration;

    use super::*;
    use crate::config::Config;
    use crate::library::Library;

    fn engine() -> Arc<Engine> {
        let repo = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
        let config = Config::parse(
            r#"
            [[folders]]
            path = "scripts/e2e/fixtures"
            [[bibles]]
            lang = "es"
            path = "sources/bible/fixtures/sample.tsv"
            name = "RV1909"
            "#,
            repo,
            None,
        )
        .unwrap();
        let engine = Arc::new(Engine::new());
        let library = Library::start(engine.clone(), config);
        assert!(library.settle(Duration::from_secs(30)));
        engine
    }

    fn names(search: &Search) -> Vec<(String, Vec<String>)> {
        search
            .groups()
            .iter()
            .map(|g| {
                let titles = g.hits.iter().map(|r| r.title.clone()).collect();
                (g.name.clone(), titles)
            })
            .collect()
    }

    fn run_live(search: &mut Search, edit: u64, engine: &Engine) {
        let stream = search.start_live(edit, engine).unwrap();
        let ticket = stream.ticket();
        for event in stream {
            search.live_event(ticket, &event, engine);
        }
        search.live_done(ticket);
    }

    #[test]
    fn index_results_are_grouped_by_source_name_at_once() {
        let engine = engine();
        let mut search = Search::default();
        search.edit("pa".into(), &engine);
        let groups = names(&search);
        let local = groups.iter().find(|(name, _)| name == "Local folders");
        assert!(
            local.unwrap().1.contains(&"pages".to_string()),
            "{groups:?}"
        );
        assert!(
            groups.iter().any(|(name, _)| name == "RV1909"),
            "{groups:?}"
        );
    }

    #[test]
    fn a_live_reference_goes_first_in_its_group() {
        let engine = engine();
        let mut search = Search::default();
        let edit = search.edit("juan 3:16-17".into(), &engine).unwrap();
        run_live(&mut search, edit, &engine);
        let groups = names(&search);
        let bible = groups.iter().find(|(name, _)| name == "RV1909").unwrap();
        assert_eq!(bible.1[0], "Juan 3:16-17", "{groups:?}");
        assert_eq!(search.live, Live::Idle);
    }

    #[test]
    fn a_pasted_link_appears_under_links_after_the_pause() {
        let engine = engine();
        let mut search = Search::default();
        let edit = search
            .edit("https://youtu.be/jNQXAC9IVRw".into(), &engine)
            .unwrap();
        assert!(search.groups().is_empty(), "nothing before the pause");
        run_live(&mut search, edit, &engine);
        let link = (
            "Links".to_string(),
            vec!["YouTube video jNQXAC9IVRw".to_string()],
        );
        assert_eq!(names(&search), [link]);
    }

    #[test]
    fn videos_picked_on_youtube_join_its_group_once_and_take_their_titles() {
        let engine = engine();
        let mut search = Search::default();
        search.edit("!yt himno".into(), &engine);
        let source = lantern_engine::SourceId::new("youtube").unwrap();
        let video = Arc::new(lantern_source_link::youtube_video(&source, "jNQXAC9IVRw"));
        search.add_pick(video.clone(), &engine);
        search.add_pick(video.clone(), &engine);
        let group = &search.groups()[0];
        assert!(group.picked);
        assert_eq!(group.hits.len(), 1, "picked twice, listed once");
        let mut titled = (*video).clone();
        titled.title = "Me at the zoo".into();
        assert!(search.replace(Arc::new(titled)));
        assert_eq!(search.groups()[0].hits[0].title, "Me at the zoo");
        assert_eq!(
            search.pick_nth(0).unwrap().id,
            video.id,
            "picked like any result"
        );
        search.edit("!yt otro".into(), &engine);
        assert!(search.groups().is_empty(), "a new query starts afresh");
    }

    #[test]
    fn stale_live_results_are_dropped() {
        let engine = engine();
        let mut search = Search::default();
        let old = search
            .edit("https://youtu.be/jNQXAC9IVRw".into(), &engine)
            .unwrap();
        let stream = search.start_live(old, &engine).unwrap();
        let ticket = stream.ticket();
        let late: Vec<SearchEvent> = stream.collect();

        let newer = search.edit("pa".into(), &engine).unwrap();
        assert!(
            search.start_live(old, &engine).is_none(),
            "the old pause is over"
        );
        let before = names(&search);
        for event in &late {
            search.live_event(ticket, event, &engine);
        }
        assert_eq!(names(&search), before);
        assert_eq!(search.live, Live::Waiting(newer));
    }

    #[test]
    fn picking_skips_web_pages_and_survives_new_rows() {
        let engine = engine();
        let mut search = Search::default();
        let edit = search.edit("pa".into(), &engine).unwrap();
        let web = search
            .groups()
            .iter()
            .flat_map(|g| &g.hits)
            .find(|r| r.kind == Kind::Web)
            .expect("page.html matches")
            .id
            .clone();
        assert!(search.pick(&web).is_none());
        let stepped: Vec<Arc<Resource>> =
            std::iter::from_fn(|| search.step(true)).take(30).collect();
        assert!(stepped.len() > 2);
        assert!(stepped.iter().all(|r| r.kind != Kind::Web), "{stepped:?}");

        let first = search.pick_nth(0).unwrap();
        run_live(&mut search, edit, &engine);
        assert_eq!(search.picked().map(|r| &r.id), Some(&first.id));
    }

    #[test]
    fn results_are_picked_together_with_ctrl_and_shift() {
        let engine = engine();
        let mut search = Search::default();
        search.edit("pa".into(), &engine);
        let ids: Vec<ResourceId> = search.pickable().map(|r| r.id.clone()).collect();
        assert!(ids.len() > 2);
        let together = |search: &Search| -> Vec<ResourceId> {
            search
                .together()
                .into_iter()
                .map(|r| r.id.clone())
                .collect()
        };
        search.pick(&ids[0]);
        // One alone is not picked together.
        search.pick_many(&ids[0], false, false);
        assert!(together(&search).is_empty());
        // Ctrl adds the next to the one picked, and drops it again.
        search.pick_many(&ids[2], true, false);
        assert_eq!(together(&search), [ids[0].clone(), ids[2].clone()]);
        search.pick_many(&ids[2], true, false);
        assert!(together(&search).is_empty());
        // Shift takes all from the picked one, in the list's order.
        search.pick_many(&ids[2], false, true);
        assert_eq!(together(&search), ids[..3]);
        // A new search starts again.
        search.edit("p".into(), &engine);
        assert!(together(&search).is_empty());
    }

    fn bang_names(search: &Search, engine: &Engine) -> Vec<String> {
        search.bangs(engine).into_iter().map(|b| b.bang).collect()
    }

    #[test]
    fn an_empty_box_offers_every_bang_and_a_half_typed_one_completes() {
        let engine = engine();
        let mut search = Search::default();
        assert_eq!(
            bang_names(&search, &engine),
            ["b", "f", "gi", "t", "x", "yt"],
            "before any typing"
        );
        assert_eq!(search.edit(String::new(), &engine), None);
        assert_eq!(
            bang_names(&search, &engine),
            ["b", "f", "gi", "t", "x", "yt"]
        );
        assert_eq!(search.completion(&engine), None, "nothing typed yet");

        search.edit("!F".into(), &engine);
        assert_eq!(bang_names(&search, &engine), ["f"]);
        assert_eq!(search.completion(&engine).as_deref(), Some("!f "));
        assert!(search.groups().is_empty());
    }

    #[test]
    fn a_bang_searches_only_its_sources() {
        let engine = engine();
        let mut search = Search::default();
        let edit = search.edit("!f pa".into(), &engine).unwrap();
        assert!(search.bangs(&engine).is_empty());
        let Scope::Bang(bang) = &search.scope else {
            panic!("{:?}", search.scope);
        };
        assert_eq!(bang.sources, ["Local folders"]);
        run_live(&mut search, edit, &engine);
        let groups: Vec<String> = names(&search).into_iter().map(|(name, _)| name).collect();
        assert_eq!(groups, ["Local folders"]);

        search.clear(&engine);
        let edit = search.edit("!b juan 3:16".into(), &engine).unwrap();
        run_live(&mut search, edit, &engine);
        assert_eq!(names(&search)[0].1[0], "Juan 3:16");
    }

    #[test]
    fn an_unknown_bang_or_a_bare_one_searches_nothing() {
        let engine = engine();
        let mut search = Search::default();
        assert_eq!(search.edit("!zz pa".into(), &engine), None);
        assert_eq!(search.scope, Scope::Unknown("zz".into()));
        assert_eq!(search.edit("!b ".into(), &engine), None);
        assert_eq!((search.bang(), search.query.as_str()), (Some("b"), ""));
        assert!(matches!(search.scope, Scope::Bang(_)));
        assert!(search.groups().is_empty() && search.bangs(&engine).is_empty());
    }

    #[test]
    fn an_on_request_bang_waits_for_enter() {
        let engine = engine();
        let mut search = Search::default();
        // Image search without a key fails at once, without the network.
        assert_eq!(search.edit("!gi cross".into(), &engine), None);
        assert_eq!(search.live, Live::OnEnter);
        assert_eq!(search.text(), "cross");
        assert!(search.start_on_enter(&engine).is_some());
        assert!(matches!(search.live, Live::Running(_)));
        assert!(search.start_on_enter(&engine).is_none(), "once");
    }

    #[test]
    fn a_typed_bang_becomes_the_chip_and_backspace_takes_it_away() {
        let engine = engine();
        let mut search = Search::default();
        search.edit("!F pa".into(), &engine);
        assert_eq!((search.bang(), search.query.as_str()), (Some("f"), "pa"));
        assert!(matches!(&search.scope, Scope::Bang(b) if b.bang == "f"));

        // Typing goes on after the chip.
        search.edit("pag".into(), &engine);
        assert_eq!(search.text(), "pag");
        assert!(matches!(&search.scope, Scope::Bang(_)));

        // An unknown bang stays as text.
        let mut other = Search::default();
        other.edit("!zz pa".into(), &engine);
        assert_eq!((other.bang(), other.query.as_str()), (None, "!zz pa"));

        search.drop_bang(&engine);
        assert_eq!((search.bang(), search.query.as_str()), (None, "pag"));
        assert_eq!(search.scope, Scope::Everything);
        search.clear(&engine);
        assert_eq!(search.query, "");
    }

    #[test]
    fn typing_after_a_result_went_on_stage_starts_a_new_query() {
        let mut state = SearchState::default();
        state.search.query = "amazing".into();
        state.stepping = true;
        assert_eq!(
            state.typed_query(" g".into()),
            "amazing g",
            "more of the query"
        );
        assert!(!state.stepping, "the arrows are the box's again");
        state.spent = true;
        assert_eq!(state.typed_query("h".into()), "h", "a new query");
        assert!(!state.spent, "only the first letter after starts anew");
        assert_eq!(state.typed_query("o".into()), "amazingo");
    }
}
