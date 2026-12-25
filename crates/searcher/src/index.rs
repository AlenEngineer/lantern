use std::collections::{BTreeMap, HashMap};
use std::ops::Bound;
use std::sync::Arc;

use lantern_resource::{FolderPath, Hit, Location, Query, Resource, ResourceId, SourceId};

use crate::folders::{FolderSummary, folder_order};
use crate::normalize::{natural, tokens};

// Field weights: a word in the title matters more than one in the lyrics.
const TITLE: u8 = 3;
const LABEL: u8 = 2;
const BODY: u8 = 1;

// Match quality multipliers.
const EXACT: f32 = 2.0;
const PREFIX: f32 = 1.0;
const FUZZY: f32 = 0.5;

/// Bonus when the query's words begin the title's, in order, each word
/// the whole or the start of the title's: `ose 3` begins `Oseas 3:1`
/// (not `Oseas 1:3`), and `himno 4` begins `Himno 40`.
const TITLE_PREFIX_BONUS: f32 = 4.0;
/// Bonus when the whole query appears somewhere in the title.
const TITLE_PHRASE_BONUS: f32 = 2.0;

/// Words shorter than this never match fuzzily (too many false positives).
const FUZZY_MIN_CHARS: usize = 4;

type DocId = u32;

/// A doc in one search: which segment, then which doc in it.
type DocRef = (usize, DocId);

struct Doc {
    resource: Arc<Resource>,
    /// Title tokens joined by spaces, for phrase bonuses and stable ordering.
    title_key: String,
}

/// What one source has. Built whole, never edited.
struct Segment {
    docs: Vec<Doc>,
    /// Each term's docs, with the weight of the field it was found in.
    terms: BTreeMap<String, Box<[(DocId, u8)]>>,
}

impl Segment {
    fn new(resources: impl ExactSizeIterator<Item = Resource>) -> Self {
        let mut terms: BTreeMap<String, Vec<(DocId, u8)>> = BTreeMap::new();
        let mut docs = Vec::with_capacity(resources.len());
        let mut scratch: HashMap<String, u8> = HashMap::new();
        for (doc, resource) in (0..).zip(resources) {
            scratch.clear();
            collect_field_terms(&resource, &mut scratch);
            for (term, weight) in scratch.drain() {
                terms.entry(term).or_default().push((doc, weight));
            }
            docs.push(Doc {
                title_key: tokens(&resource.title).join(" "),
                resource: Arc::new(resource),
            });
        }
        let terms = terms
            .into_iter()
            .map(|(term, postings)| (term, postings.into_boxed_slice()))
            .collect();
        Self { docs, terms }
    }
}

/// An in-memory inverted index of resources, one segment per source.
///
/// Terms are kept in a sorted map so prefix lookups are a range scan.
///
/// The index is not synchronized; [`Searcher`](crate::Searcher) wraps it in a lock.
#[derive(Default)]
pub struct Index {
    segments: HashMap<SourceId, Segment>,
}

// Nothing asks whether an index is empty.
#[allow(clippy::len_without_is_empty)]
impl Index {
    /// An empty index.
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of indexed resources.
    pub fn len(&self) -> usize {
        self.segments.values().map(|s| s.docs.len()).sum()
    }

    /// Replaces everything `source` had with `resources`; none takes the
    /// source out. Of two with the same id, the last one stays. Returns how
    /// many resources were given.
    pub fn replace_source(
        &mut self,
        source: &SourceId,
        resources: impl IntoIterator<Item = Resource>,
    ) -> usize {
        let mut count = 0;
        let latest: HashMap<ResourceId, Resource> = resources
            .into_iter()
            .inspect(|_| count += 1)
            .map(|r| (r.id.clone(), r))
            .collect();
        if latest.is_empty() {
            self.segments.remove(source);
        } else {
            let segment = Segment::new(latest.into_values());
            self.segments.insert(source.clone(), segment);
        }
        count
    }

    /// Searches the index.
    ///
    /// Every word of the query must match (as a whole word, a prefix, or with
    /// one typo). An empty query returns everything that passes the filters,
    /// alphabetically, which is how the dashboard can browse e.g. "all videos".
    ///
    /// Results that match equally well come in the order of their titles,
    /// numbers counted as numbers: of the files `004`, `040` and `400`,
    /// `4` finds `004` first (the whole number) and then `040`, `400`.
    pub fn search(&self, query: &Query) -> Vec<Hit> {
        let words = tokens(&query.text);
        let segments: Vec<&Segment> = self.segments.values().collect();

        let mut ranked: Vec<(f32, &Doc)> = if words.is_empty() {
            self.docs()
                .filter(|doc| query.accepts(&doc.resource))
                .map(|doc| (0.0, doc))
                .collect()
        } else {
            let mut acc: Option<HashMap<DocRef, f32>> = None;
            for word in &words {
                let mut matches = match_word(&segments, word);
                let merged = match acc {
                    None => matches,
                    Some(prev) => prev
                        .into_iter()
                        .filter_map(|(d, s)| matches.remove(&d).map(|s2| (d, s + s2)))
                        .collect(),
                };
                if merged.is_empty() {
                    return Vec::new();
                }
                acc = Some(merged);
            }
            let phrase = words.join(" ");
            acc.unwrap_or_default()
                .into_iter()
                .filter_map(|((segment, doc), score)| {
                    let doc = &segments[segment].docs[doc as usize];
                    if !query.accepts(&doc.resource) {
                        return None;
                    }
                    let bonus = if starts_with_words(&doc.title_key, &words) {
                        TITLE_PREFIX_BONUS
                    } else if doc.title_key.contains(&phrase) {
                        TITLE_PHRASE_BONUS
                    } else {
                        0.0
                    };
                    Some((score + bonus, doc))
                })
                .collect()
        };

        ranked.sort_by(|a, b| {
            b.0.total_cmp(&a.0)
                .then_with(|| natural(&a.1.title_key, &b.1.title_key))
        });
        ranked.truncate(query.limit);
        ranked
            .into_iter()
            .map(|(score, doc)| Hit {
                resource: Arc::clone(&doc.resource),
                score,
            })
            .collect()
    }

    /// Every folder that has resources in it or below it, in the order a
    /// person reads a folder tree: a folder right before its sub-folders.
    ///
    /// A folder that only holds sub-folders is listed too, with no
    /// resources of its [own](FolderSummary::own), so the tree has no gaps.
    /// Resources that aren't in a folder are left out.
    pub fn folders(&self) -> Vec<FolderSummary> {
        let mut found: HashMap<FolderPath, FolderSummary> = HashMap::new();
        for doc in self.docs() {
            let Some(folder) = &doc.resource.folder else {
                continue;
            };
            let source = SourceId::new(doc.resource.id.source()).ok();
            for above in folder.ancestors() {
                let own = usize::from(&above == folder);
                let summary = found.entry(above).or_insert_with_key(|key| FolderSummary {
                    folder: key.clone(),
                    own: 0,
                    total: 0,
                    sources: Vec::new(),
                });
                summary.own += own;
                summary.total += 1;
                if let Some(source) = &source
                    && let Err(at) = summary.sources.binary_search(source)
                {
                    summary.sources.insert(at, source.clone());
                }
            }
        }
        let mut folders: Vec<FolderSummary> = found.into_values().collect();
        folders.sort_by(|a, b| folder_order(&a.folder, &b.folder));
        folders
    }

    /// Every resource in `folder` or one of its sub-folders, in the order
    /// the folder tree reads: the folder's own resources first, then each
    /// sub-folder's, every folder's by title with numbers counted as
    /// numbers.
    pub fn folder_resources(&self, folder: &FolderPath) -> Vec<Arc<Resource>> {
        let mut members: Vec<(&FolderPath, &Doc)> = self
            .docs()
            .filter_map(|doc| {
                let own = doc.resource.folder.as_ref()?;
                folder.contains(own).then_some((own, doc))
            })
            .collect();
        members.sort_by(|(a_folder, a), (b_folder, b)| {
            folder_order(a_folder, b_folder)
                .then_with(|| natural(&a.title_key, &b.title_key))
                .then_with(|| a.resource.id.cmp(&b.resource.id))
        });
        members
            .into_iter()
            .map(|(_, doc)| Arc::clone(&doc.resource))
            .collect()
    }

    /// Every doc, in no particular order.
    fn docs(&self) -> impl Iterator<Item = &Doc> {
        self.segments.values().flat_map(|s| &s.docs)
    }
}

/// Best score per doc for a single query word.
fn match_word(segments: &[&Segment], word: &str) -> HashMap<DocRef, f32> {
    let mut best = HashMap::new();
    for (n, segment) in segments.iter().enumerate() {
        let prefixed = segment
            .terms
            .range::<str, _>((Bound::Included(word), Bound::Unbounded))
            .take_while(|(term, _)| term.starts_with(word));
        for (term, postings) in prefixed {
            let quality = if term == word { EXACT } else { PREFIX };
            for &(doc, weight) in postings {
                bump(&mut best, (n, doc), quality * f32::from(weight));
            }
        }
    }

    // Only pay for a full scan when no source matched properly.
    if best.is_empty() {
        let word_chars: Vec<char> = word.chars().collect();
        if word_chars.len() >= FUZZY_MIN_CHARS {
            for (n, segment) in segments.iter().enumerate() {
                for (term, postings) in &segment.terms {
                    if fuzzy(&word_chars, term) {
                        for &(doc, weight) in postings {
                            bump(&mut best, (n, doc), FUZZY * f32::from(weight));
                        }
                    }
                }
            }
        }
    }
    best
}

/// Whether each of `words` is the start of the title word in its place.
fn starts_with_words(title_key: &str, words: &[String]) -> bool {
    let mut title = title_key.split(' ');
    words
        .iter()
        .all(|word| title.next().is_some_and(|t| t.starts_with(word.as_str())))
}

fn bump(best: &mut HashMap<DocRef, f32>, doc: DocRef, score: f32) {
    let entry = best.entry(doc).or_insert(0.0);
    if score > *entry {
        *entry = score;
    }
}

/// Every searchable term of a resource with the weight of the best field it appears in.
fn collect_field_terms(resource: &Resource, out: &mut HashMap<String, u8>) {
    fn add(out: &mut HashMap<String, u8>, text: &str, weight: u8) {
        for term in tokens(text) {
            let entry = out.entry(term).or_insert(0);
            *entry = (*entry).max(weight);
        }
    }

    add(out, &resource.title, TITLE);
    if let Some(subtitle) = &resource.subtitle {
        add(out, subtitle, LABEL);
    }
    for tag in &resource.tags {
        add(out, tag, LABEL);
    }
    for name in resource.folder.iter().flat_map(FolderPath::segments) {
        add(out, name, LABEL);
    }
    if let Location::Inline(body) = &resource.location {
        add(out, body, BODY);
    }
}

/// Whether `word` is one typo away from `term`, or from the beginning of
/// `term` (the operator may still be typing).
fn fuzzy(word: &[char], term: &str) -> bool {
    if within_one_edit(word, term) {
        return true;
    }
    let Some((prefix_end, _)) = term.char_indices().nth(word.len()) else {
        return false;
    };
    within_one_edit(word, &term[..prefix_end])
}

/// One insertion, deletion, substitution or swap of adjacent letters.
/// Zero-allocation: compares `word` against `term.chars()` directly.
fn within_one_edit(word: &[char], term: &str) -> bool {
    if term.len() + 1 < word.len() || term.len() > (word.len() + 1) * 4 {
        return false;
    }
    let term_len = term.chars().count();
    if word.len().abs_diff(term_len) > 1 {
        return false;
    }
    let mut b = term.chars();
    let mut i = 0;
    while i < word.len() {
        let Some(bc) = b.next() else {
            return i + 1 == word.len();
        };
        if word[i] == bc {
            i += 1;
            continue;
        }
        return match word.len().cmp(&term_len) {
            std::cmp::Ordering::Equal => {
                let mut rest_a = word[i + 1..].iter().copied();
                let mut rest_b = b;
                let Some(next_a) = rest_a.next() else {
                    return true;
                };
                let Some(next_b) = rest_b.next() else {
                    return false;
                };
                if next_a == next_b {
                    rest_a.eq(rest_b)
                } else {
                    next_a == bc && next_b == word[i] && rest_a.eq(rest_b)
                }
            }
            std::cmp::Ordering::Greater => word[i + 1..]
                .iter()
                .copied()
                .eq(std::iter::once(bc).chain(b)),
            std::cmp::Ordering::Less => word[i..].iter().copied().eq(b),
        };
    }
    true
}

#[cfg(test)]
mod tests {
    use lantern_resource::Kind;

    use super::*;

    fn source(id: &str) -> SourceId {
        SourceId::new(id).unwrap()
    }

    fn file(src: &str, title: &str, kind: Kind) -> Resource {
        let path = format!("/{title}");
        Resource::new(
            ResourceId::new(&source(src), &path),
            title,
            kind,
            Location::File(path.into()),
        )
    }

    fn titles(hits: &[Hit]) -> Vec<&str> {
        hits.iter().map(|h| h.resource.title.as_str()).collect()
    }

    fn index_of(resources: impl IntoIterator<Item = Resource>) -> Index {
        let mut by_source: HashMap<SourceId, Vec<Resource>> = HashMap::new();
        for r in resources {
            let owner = source(r.id.source());
            by_source.entry(owner).or_default().push(r);
        }
        let mut index = Index::new();
        for (owner, items) in by_source {
            index.replace_source(&owner, items);
        }
        index
    }

    fn sample_items() -> Vec<Resource> {
        vec![
            file("local", "Canción de alabanza", Kind::Audio),
            file("local", "Aleluya", Kind::Audio),
            file("local", "Video de bienvenida", Kind::Video),
            file("local", "Anuncios", Kind::Presentation).with_tag("Domingo"),
        ]
    }

    fn sample() -> Index {
        index_of(sample_items())
    }

    fn sample_and(extra: Resource) -> Index {
        index_of(sample_items().into_iter().chain([extra]))
    }

    #[test]
    fn ignores_accents_and_case() {
        let index = sample();
        assert_eq!(
            titles(&index.search(&Query::new("CANCION"))),
            ["Canción de alabanza"]
        );
    }

    #[test]
    fn matches_prefixes_while_typing() {
        let index = sample();
        assert_eq!(titles(&index.search(&Query::new("alel"))), ["Aleluya"]);
    }

    #[test]
    fn every_word_must_match() {
        let index = sample();
        assert_eq!(
            titles(&index.search(&Query::new("de bienv"))),
            ["Video de bienvenida"]
        );
        assert!(index.search(&Query::new("aleluya bienvenida")).is_empty());
    }

    #[test]
    fn forgives_one_typo() {
        let index = sample();
        assert_eq!(titles(&index.search(&Query::new("aleluia"))), ["Aleluya"]);
        assert_eq!(titles(&index.search(&Query::new("anucnios"))), ["Anuncios"]);
    }

    #[test]
    fn searches_tags_and_inline_text() {
        let index = sample_and(Resource::new(
            ResourceId::new(&source("hymnal"), "1"),
            "Santo, santo, santo",
            Kind::Text,
            Location::Inline("¡Santo, santo, santo!\nSeñor omnipotente".into()),
        ));
        assert_eq!(titles(&index.search(&Query::new("domingo"))), ["Anuncios"]);
        assert_eq!(
            titles(&index.search(&Query::new("omnipotente"))),
            ["Santo, santo, santo"]
        );
    }

    #[test]
    fn title_matches_rank_first() {
        let index = sample_and(file("local", "Otra", Kind::Audio).with_tag("aleluya"));
        assert_eq!(
            titles(&index.search(&Query::new("aleluya"))),
            ["Aleluya", "Otra"]
        );
    }

    #[test]
    fn empty_query_browses_with_filters() {
        let index = sample();
        let hits = index.search(&Query::new("").with_kind(Kind::Audio));
        assert_eq!(titles(&hits), ["Aleluya", "Canción de alabanza"]);
    }

    #[test]
    fn a_number_finds_the_smallest_first() {
        let titled = ["400", "041", "004", "040", "104", "Himno 004", "Himno 40"];
        let index = index_of(titled.map(|title| file("local", title, Kind::Video)));
        assert_eq!(
            titles(&index.search(&Query::new("4"))),
            ["004", "Himno 004", "040", "041", "400", "Himno 40"]
        );
        assert_eq!(
            titles(&index.search(&Query::new("himno 4"))),
            ["Himno 004", "Himno 40"]
        );
        assert_eq!(
            titles(&index.search(&Query::new("04"))),
            titles(&index.search(&Query::new("4")))
        );
    }

    #[test]
    fn a_book_and_chapter_find_that_chapter_first() {
        let titled = ["Oseas 1:3", "Oseas 3:3", "Oseas 3:1", "Oseas 3"];
        let index = index_of(titled.map(|title| file("bible", title, Kind::Text)));
        assert_eq!(
            titles(&index.search(&Query::new("ose 3"))),
            ["Oseas 3", "Oseas 3:1", "Oseas 3:3", "Oseas 1:3"]
        );
    }

    #[test]
    fn browsing_counts_numbers() {
        let titled = ["10", "9", "100", "1"];
        let index = index_of(titled.map(|title| file("local", title, Kind::Video)));
        assert_eq!(
            titles(&index.search(&Query::new(""))),
            ["1", "9", "10", "100"]
        );
    }

    #[test]
    fn respects_limit() {
        let index = sample();
        assert_eq!(index.search(&Query::new("").with_limit(2)).len(), 2);
    }

    #[test]
    fn replacing_a_source_leaves_others_alone() {
        let mut index = sample_and(file("other", "Aleluya remix", Kind::Audio));
        // The same file twice, as two overlapping folders list it.
        let twice = [(); 2].map(|()| file("local", "Nuevo", Kind::Image));
        index.replace_source(&source("local"), twice);
        assert_eq!(index.len(), 2);
        assert_eq!(
            titles(&index.search(&Query::new("aleluya"))),
            ["Aleluya remix"]
        );
        assert_eq!(titles(&index.search(&Query::new("nuevo"))), ["Nuevo"]);
    }

    #[test]
    fn a_typo_is_forgiven_only_when_no_source_has_the_word() {
        let index = index_of([
            file("local", "Santos", Kind::Audio),
            file("other", "Santa", Kind::Audio),
        ]);
        assert_eq!(titles(&index.search(&Query::new("santo"))), ["Santos"]);
    }

    fn filed(title: &str, folder: FolderPath) -> Resource {
        file("local", title, Kind::Audio).with_folder(folder)
    }

    fn library() -> Index {
        let music = FolderPath::new("Music");
        let hymns = music.clone().child("Hymns");
        index_of([
            filed("Intro", music.clone()),
            filed("Himno 10", hymns.clone()),
            filed("Himno 2", hymns.clone()),
            filed("Cristo me ama", hymns.child("Kids")),
            filed("Bienvenida", FolderPath::new("Videos")),
            file("other", "Outro", Kind::Audio).with_folder(music),
            file("local", "Sin carpeta", Kind::Audio),
        ])
    }

    #[test]
    fn a_folder_scope_finds_only_what_is_in_it_or_below() {
        let index = library();
        let music = FolderPath::new("Music");
        let in_music = Query::new("").with_folder(music.clone());
        assert_eq!(
            titles(&index.search(&in_music)),
            ["Cristo me ama", "Himno 2", "Himno 10", "Intro", "Outro"]
        );
        let hymns = Query::new("himno").with_folder(music.clone().child("Hymns"));
        assert_eq!(titles(&index.search(&hymns)), ["Himno 2", "Himno 10"]);
        let kids = Query::new("himno").with_folder(music.join(["Hymns", "Kids"]));
        assert!(index.search(&kids).is_empty());
        let videos = Query::new("").with_folder(FolderPath::new("Videos"));
        assert_eq!(titles(&index.search(&videos)), ["Bienvenida"]);
        let scoped_and_sourced = Query::new("")
            .with_folder(FolderPath::new("Music"))
            .with_source(source("other"));
        assert_eq!(titles(&index.search(&scoped_and_sourced)), ["Outro"]);
    }

    #[test]
    fn folder_names_are_searched_without_tags() {
        let index = library();
        assert_eq!(
            titles(&index.search(&Query::new("kids"))),
            ["Cristo me ama"]
        );
        assert_eq!(
            titles(&index.search(&Query::new("hymns cristo"))),
            ["Cristo me ama"]
        );
    }

    #[test]
    fn folders_list_the_tree_with_counts() {
        let index = library();
        let folders = index.folders();
        let listed: Vec<(String, usize, usize, Vec<&str>)> = folders
            .iter()
            .map(|f| {
                (
                    f.folder.to_string(),
                    f.own,
                    f.total,
                    f.sources.iter().map(SourceId::as_str).collect(),
                )
            })
            .collect();
        assert_eq!(
            listed,
            [
                ("Music".into(), 2, 5, vec!["local", "other"]),
                ("Music / Hymns".into(), 2, 3, vec!["local"]),
                ("Music / Hymns / Kids".into(), 1, 1, vec!["local"]),
                ("Videos".into(), 1, 1, vec!["local"]),
            ]
        );
    }

    #[test]
    fn a_folder_with_only_sub_folders_is_still_listed() {
        let index = index_of([filed("Deep", FolderPath::new("Root").join(["A", "B"]))]);
        let listed: Vec<(String, usize, usize)> = index
            .folders()
            .into_iter()
            .map(|f| (f.folder.to_string(), f.own, f.total))
            .collect();
        assert_eq!(
            listed,
            [
                ("Root".into(), 0, 1),
                ("Root / A".into(), 0, 1),
                ("Root / A / B".into(), 1, 1),
            ]
        );
    }

    #[test]
    fn folder_resources_read_like_the_tree() {
        let index = library();
        let music: Vec<String> = index
            .folder_resources(&FolderPath::new("Music"))
            .iter()
            .map(|r| r.title.clone())
            .collect();
        assert_eq!(
            music,
            ["Intro", "Outro", "Himno 2", "Himno 10", "Cristo me ama"],
            "own files first, then each sub-folder's, numbers as numbers"
        );
        let kids = index.folder_resources(&FolderPath::new("Music").join(["Hymns", "Kids"]));
        assert_eq!(kids.len(), 1);
        assert_eq!(kids[0].title, "Cristo me ama");
        assert!(index.folder_resources(&FolderPath::new("Nope")).is_empty());
    }

    #[test]
    fn removing_a_source_takes_it_out_of_its_folders() {
        let mut index = library();
        index.replace_source(&source("other"), []);
        let music = &index.folders()[0];
        assert_eq!((music.own, music.total), (1, 4));
        assert_eq!(music.sources, [source("local")]);
    }
}
