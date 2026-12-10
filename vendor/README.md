# Patched upstream crates

Each directory here is a crate from crates.io with a small change Lantern
needs, put in place of the published one by `[patch.crates-io]` in the
workspace's `Cargo.toml`. Keep each change marked `PATCHED (Lantern)` in the
source, so it can be found and carried to a newer version, and drop the copy
once upstream has the change.

## iced_wgpu 0.14.0

Upstream: <https://github.com/iced-rs/iced>, MIT licensed.

- `src/window/compositor.rs`: a window's surface is also configured with
  `COPY_SRC` when the GPU allows it there. A custom primitive's `render`
  runs with everything under it already drawn into the frame; with this it
  can copy that part of the frame and draw over it. The liquid glass in
  `lantern-ui` (`widgets/glass.rs`) uses it to bend and blur whatever is
  under it, not only a picture it is handed. Where the surface doesn't
  allow it, the glass is its own tint, solid, and what is on it reads as
  on a card. ARCHITECTURE.md's ADR 12 has the rest.
