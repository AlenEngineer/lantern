//! Leaf pieces every view shares: look, palette, widgets, motion, and text fitting.

pub(crate) mod drawn;
pub(crate) mod ellipsis;
pub(crate) mod length;
pub(crate) mod look;
pub(crate) mod motion;
pub(crate) mod palette;
pub(crate) mod typing;
pub(crate) mod widgets;

#[cfg(test)]
mod tests {
    use std::path::Path;

    fn visit_rs(dir: &Path, f: &mut impl FnMut(&Path, &str)) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                visit_rs(&path, f);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                f(&path, &text);
            }
        }
    }

    #[test]
    fn tooltips_go_through_lantern_ui_helpers() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut offenders = Vec::new();
        visit_rs(&src, &mut |path, text| {
            if path.ends_with("ui/mod.rs") {
                return;
            }
            for (idx, line) in text.lines().enumerate() {
                let trimmed = line.trim_start();
                if trimmed.starts_with("//") {
                    continue;
                }
                if trimmed.contains("tooltip(") {
                    offenders.push(format!("{}:{}", path.display(), idx + 1));
                }
            }
        });
        assert!(
            offenders.is_empty(),
            "use lantern_ui::hinted / IconButton instead of raw tooltip(): {offenders:?}"
        );
    }

    #[test]
    fn plan_views_use_palette_tokens_not_raw_rgb() {
        let plan_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/plan");
        let mut offenders = Vec::new();
        visit_rs(&plan_dir, &mut |path, text| {
            for (idx, line) in text.lines().enumerate() {
                let trimmed = line.trim_start();
                if trimmed.starts_with("//") {
                    continue;
                }
                if trimmed.contains("Color::from_rgb(") || trimmed.contains("Color::from_rgba(") {
                    offenders.push(format!("{}:{}", path.display(), idx + 1));
                }
            }
        });
        assert!(
            offenders.is_empty(),
            "move raw RGB literals into lantern_ui::palette: {offenders:?}"
        );
    }

    #[test]
    fn dropdowns_use_lantern_ui() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut offenders = Vec::new();
        visit_rs(&src, &mut |path, text| {
            if path.ends_with("ui/mod.rs") {
                return;
            }
            for (idx, line) in text.lines().enumerate() {
                let trimmed = line.trim_start();
                if trimmed.starts_with("//") {
                    continue;
                }
                if trimmed.contains("pick_list(") {
                    offenders.push(format!("{}:{}", path.display(), idx + 1));
                }
            }
        });
        assert!(
            offenders.is_empty(),
            "use lantern_ui::Dropdown instead of raw pick_list(): {offenders:?}"
        );
    }
}
