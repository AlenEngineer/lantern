# Lantern

`CONTRIBUTING.md` is how a change gets merged, and the `ship` skill runs it.

Never run `lantern` or `cargo test -p lantern-app` with the environment you were given: it reaches
the developer's session bus, Hyprland and real shows. The `run-lantern` skill (`.claude/skills/`)
says how to run either isolated and how to prove it.

Fix a finding at its cause. When findings issues pile up, look for the cause several share before
fixing one (the `root-causes` skill does this), and search the open issues before filing one.

A local `merge=union` for `CHANGELOG.md` in `.git/info/attributes` resolves merges GitHub still
reports as conflicts: check a PR's mergeability on GitHub after a sibling merges.
