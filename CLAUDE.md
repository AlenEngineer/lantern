# Lantern

`CONTRIBUTING.md` is how a change gets merged, and the `ship` skill runs it.

Never run `lantern` or `cargo test -p lantern-app` in the environment you were given: the app
opens its windows on the developer's screen, talks to their Hyprland and session bus, and writes
to their real config, shows and cache; the tests talk to Hyprland. `.claude/skills/run-lantern`
says how to run either isolated and how to prove it.

Fix a finding at its cause. When findings pile up, look for the cause several share before fixing
one, and search the open issues before filing one.
