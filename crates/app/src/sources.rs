//! The sources Lantern searches, as the config and the open plan say:
//! links, clocks and typed text always; YouTube and image search; one
//! local source per folder bang; one source per Bible; and the open
//! plan's own folders.

use std::path::{Path, PathBuf};
use std::process::Command;

use lantern_engine::{Engine, FolderSummary, SourceId};
use lantern_source_bible::{Bible, BibleSource, Language, Translation};
use lantern_source_brave::BraveImages;
use lantern_source_clock::ClockSource;
use lantern_source_link::LinkSource;
use lantern_source_local::{Folder, LocalSource};
use lantern_source_text::TextSource;
use lantern_source_youtube::YoutubeSource;

use crate::config::{Config, FolderEntry, folder_bang};
use crate::ipc::{BibleLang, FolderTreeNode, YoutubeMode};

fn id(text: &str) -> Option<SourceId> {
    SourceId::new(text).ok()
}

/// Registers the sources no setting changes. Once, at start.
pub fn register_fixed(engine: &Engine) -> Vec<String> {
    let made = [
        id("link").map(|id| engine.add_source(LinkSource::new(id))),
        id("clock").map(|id| engine.add_source(ClockSource::new(id))),
        id("text").map(|id| engine.add_source(TextSource::new(id))),
    ];
    made.into_iter()
        .flatten()
        .filter_map(|made| made.err().map(|err| err.to_string()))
        .collect()
}

/// What [`register`] did: the sources it registered, to take out before
/// the next time, why any couldn't be, and the folders to watch with the
/// source each belongs to.
#[derive(Default)]
pub struct Registered {
    pub ids: Vec<SourceId>,
    pub problems: Vec<String>,
    pub watched: Vec<(PathBuf, SourceId)>,
}

impl Registered {
    fn add(&mut self, source: Option<SourceId>, made: Result<(), String>) {
        match (source, made) {
            (Some(source), Ok(())) => self.ids.push(source),
            (_, Err(err)) => self.problems.push(err),
            (None, Ok(())) => {}
        }
    }
}

/// Registers the sources `config` and the open plan's `plan_folders` call
/// for. Nothing is scanned: reindex afterwards.
pub fn register(engine: &Engine, config: &Config, plan_folders: &[PathBuf]) -> Registered {
    let mut done = Registered::default();

    let images = id("images");
    let made = images.clone().map_or(Ok(()), |id| {
        engine
            .add_source(BraveImages::new(id, config.brave_api_key.clone()))
            .map_err(|err| err.to_string())
    });
    done.add(images, made);

    let youtube = id("youtube");
    let made = youtube.clone().map_or(Ok(()), |id| {
        let source = YoutubeSource::new(id).with_key(config.youtube_api_key.clone());
        let source = match config.youtube {
            YoutubeMode::Official => source,
            YoutubeMode::YtDlpFirst | YoutubeMode::OfficialFirst => {
                source.with_yt_dlp(|| Command::new("yt-dlp"))
            }
        };
        engine.add_source(source).map_err(|err| err.to_string())
    });
    done.add(youtube, made);

    for (source, local) in folder_sources(&config.folders) {
        let made = engine.add_source(local).map_err(|err| err.to_string());
        done.add(Some(source), made);
    }
    for entry in &config.folders {
        done.watched
            .push((entry.path.clone(), folder_source(entry)));
    }

    if !plan_folders.is_empty()
        && let Some(plan) = id("plan")
    {
        let local = plan_folders.iter().fold(
            LocalSource::new(plan.clone(), "This plan's folders"),
            |local, path| local.with_folder(Folder::new(path)),
        );
        let made = engine.add_source(local).map_err(|err| err.to_string());
        done.add(Some(plan.clone()), made);
        for path in plan_folders {
            done.watched.push((path.clone(), plan.clone()));
        }
    }

    for entry in &config.bibles {
        let name = bible_name(entry.name.as_deref(), &entry.path);
        let source = id(&format!("bible-{}", slug(&name)));
        let made = source
            .clone()
            .ok_or_else(|| format!("{name}: can't be a source's name"))
            .and_then(|id| {
                let language = match entry.lang {
                    BibleLang::Es => Language::Spanish,
                    BibleLang::En => Language::English,
                };
                let translation = Translation::new(name.clone(), name.clone(), language);
                let bible = Bible::load(translation, &entry.path)
                    .map_err(|err| format!("{}: {err}", entry.path.display()))?;
                engine
                    .add_source(BibleSource::new(id, bible))
                    .map_err(|err| err.to_string())
            });
        done.add(source, made);
    }
    done
}

/// The source a folder belongs to: `local-h` for one with `!h`, `local`
/// without a bang or with one that can't be.
fn folder_source(entry: &FolderEntry) -> SourceId {
    let bang = entry.bang.as_deref().and_then(|b| folder_bang(b).ok());
    bang.and_then(|bang| id(&format!("local-{bang}")))
        .or_else(|| id("local"))
        .unwrap_or_else(|| unreachable!("`local` is a valid source id"))
}

/// One local source for the folders without a bang (left out when every
/// folder has one), then one per bang, in the order each first appears.
fn folder_sources(folders: &[FolderEntry]) -> Vec<(SourceId, LocalSource)> {
    let mut groups: Vec<(SourceId, Option<String>, Vec<&FolderEntry>)> = Vec::new();
    for entry in folders {
        let source = folder_source(entry);
        match groups.iter_mut().find(|(id, ..)| *id == source) {
            Some((.., entries)) => entries.push(entry),
            None => {
                let bang = entry.bang.as_deref().and_then(|b| folder_bang(b).ok());
                groups.push((source, bang, vec![entry]));
            }
        }
    }
    groups
        .into_iter()
        .map(|(source, bang, entries)| {
            let local = match bang {
                None => LocalSource::new(source.clone(), "Local folders"),
                Some(bang) => {
                    let names: Vec<String> = entries.iter().map(|e| folder_name(e)).collect();
                    LocalSource::new(source.clone(), names.join(", ")).with_bang(bang)
                }
            };
            let local = entries.into_iter().fold(local, |local, entry| {
                let mut folder = Folder::new(&entry.path);
                if let Some(names) = &entry.names {
                    folder = folder.named_by(names);
                }
                if let Some(label) = &entry.label {
                    folder = folder.labeled(label);
                }
                local.with_folder(folder)
            });
            (source, local)
        })
        .collect()
}

fn folder_name(entry: &FolderEntry) -> String {
    entry.label.clone().unwrap_or_else(|| {
        entry.path.file_name().map_or_else(
            || entry.path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        )
    })
}

/// A Bible's name: the one it was given, or else its file's, in capitals.
fn bible_name(name: Option<&str>, path: &Path) -> String {
    match name.map(str::trim).filter(|name| !name.is_empty()) {
        Some(name) => name.to_string(),
        None => path
            .file_stem()
            .map_or("bible".into(), |s| s.to_string_lossy().to_uppercase()),
    }
}

fn slug(name: &str) -> String {
    name.to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

/// The folders the index has, a folder right before its sub-folders, as
/// a tree.
pub fn folder_tree(folders: Vec<FolderSummary>) -> Vec<FolderTreeNode> {
    // Each open node waits on the stack until a folder that isn't inside
    // it comes; then it goes into its parent, or the roots.
    let mut roots: Vec<FolderTreeNode> = Vec::new();
    let mut open: Vec<(usize, FolderTreeNode)> = Vec::new();
    let close = |open: &mut Vec<(usize, FolderTreeNode)>, roots: &mut Vec<FolderTreeNode>| {
        if let Some((_, node)) = open.pop() {
            match open.last_mut() {
                Some((_, parent)) => parent.children.push(node),
                None => roots.push(node),
            }
        }
    };
    for summary in folders {
        let folder = summary.folder;
        let depth = folder.path.len();
        while open.last().is_some_and(|(open_depth, node)| {
            *open_depth >= depth || !is_within(&node.path, &folder.root, &folder.path)
        }) {
            close(&mut open, &mut roots);
        }
        let path = std::iter::once(folder.root.as_str())
            .chain(folder.path.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join("/");
        let name = folder.path.last().unwrap_or(&folder.root).clone();
        let node = FolderTreeNode {
            path,
            name,
            own: summary.own,
            total: summary.total,
            children: Vec::new(),
        };
        open.push((depth, node));
    }
    while !open.is_empty() {
        close(&mut open, &mut roots);
    }
    roots
}

fn is_within(parent: &str, root: &str, path: &[String]) -> bool {
    let child = std::iter::once(root)
        .chain(path.iter().map(String::as_str))
        .collect::<Vec<_>>()
        .join("/");
    child.starts_with(&format!("{parent}/"))
}
