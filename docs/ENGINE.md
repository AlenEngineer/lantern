# Using the Lantern engine on its own

The engine is the part of Lantern a UI embeds: sources, search, plans and
the stage model, with no window of its own. The desktop app is one front
end for it; see the [operator guide](GUIDE.md) for that, and
[ARCHITECTURE.md](../ARCHITECTURE.md) for the design.

## Try the engine alone

```sh
env -u HYPRLAND_INSTANCE_SIGNATURE cargo test --workspace  # the app's tests would read your Hyprland
cargo run --example demo -- ~/Music ~/Videos ~/Pictures
cargo run --example demo -- --bible es:sources/bible/fixtures/sample.tsv ~/Music
```

The demo is a small terminal "dashboard". A background thread acts as the
stage window and prints what the audience would see. Type a word to search,
paste a YouTube link, or type a reference like `jn 3 16-17`. Then try
`:pre 0`, `:take`, `:add 0`, `:n`, `:plan`, or `:help` for everything else.

### Bible translations

No translation text is bundled, because most modern translations are
copyrighted. Use a file you're allowed to use: Reina-Valera 1909 and the King
James Version are public domain. The source reads a JSON layout (an array of
66 books, each with `chapters`) and a simple TSV (`book⇥chapter⇥verse⇥text`).
See the `lantern-source-bible` crate docs. `sources/bible/fixtures/sample.tsv`
has a handful of verses to play with.

## Using the engine

```rust
use std::sync::Arc;
use lantern_engine::{Engine, Query, SourceId};
use lantern_source_local::{Folder, LocalSource};

let engine = Arc::new(Engine::new());
engine.add_source(
    LocalSource::new(SourceId::new("local")?, "Media")
        .with_folder(Folder::new("/media/church/Videos"))
        .with_folder(Folder::new("/media/church/Music").labeled("Música")),
)?;
engine.reindex();

let feed = engine.subscribe(); // the stage window starts from feed.state

let hits = engine.search_index(&Query::new("cancion"));
engine.preview(hits[0].resource.clone()); // operator checks it
engine.take();                            // audience sees it
engine.next();                            // next stanza or next step
```
