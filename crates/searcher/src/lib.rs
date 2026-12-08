//! Finding things to show.
//!
//! Two layers:
//!
//! - [`Index`]: an in-memory inverted index over everything that
//!   [indexed sources](lantern_resource::Capabilities::scan) have. It folds
//!   accents and case (`cancion` finds *Canción*), matches word prefixes
//!   (`ale` finds *Aleluya*) and forgives one typo.
//! - [`Searcher`]: the registry of sources. It keeps the index up to date and
//!   runs *federated* searches: the index answers instantly, and each
//!   [live source](lantern_resource::Capabilities::search) answers on its
//!   own thread as soon as it can, through a [`SearchStream`].
//!
//! Resources that a source keeps in a folder tree (local folders) carry a
//! [`FolderPath`](lantern_resource::FolderPath). A [`Query`](lantern_resource::Query)
//! can be scoped to folders, and [`Searcher::folders`] and
//! [`Searcher::folder_resources`] list the tree and what is in it.
//!
//! A query can start with a bang, `!b juan 3`, to ask only the sources
//! whose [bang](lantern_resource::Source::bang) it is. See [`Searcher::parse`].

mod bang;
mod folders;
mod index;
mod normalize;
mod searcher;

pub use bang::{Bang, Parsed, Scope};
pub use folders::{FolderSummary, folder_order};
pub use index::Index;
pub use normalize::{fold, natural, tokens};
pub use searcher::{
    Origin, Polled, ReindexReport, SearchError, SearchEvent, SearchStream, Searcher,
};
