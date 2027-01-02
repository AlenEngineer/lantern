//! The config file, and the Matugen colours it may point to.
//!
//! ```toml
//! # Settings come before the first [[table]], or TOML files them under it.
//! brave_api_key = "…"   # optional, for !gi image search
//! youtube = "official"  # or "yt-dlp-first", "official-first"
//! colors = "~/.config/amane/colors.json"  # Matugen roles for the dashboard
//! stage_output = "HDMI-A-1"  # the screen the stage goes on
//!
//! [[folders]]
//! path = "~/Videos"
//! label = "Videos"      # optional
//! bang = "v"            # optional: !v searches only this folder
//! names = "~/himnos.tsv" # optional: titles for its files, "004<tab>Title"
//!
//! [[bibles]]
//! lang = "es"
//! path = "~/bibles/rv1909.json"
//! name = "RV1909"       # optional, defaults to the file name
//! ```
//!
//! `~` is the home folder, and a relative path is relative to the config
//! file's folder. Unknown keys are errors, so a typo doesn't silently drop
//! a folder.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lantern_engine::{FileStamp, Look, write_whole};
use serde::{Deserialize, Serialize};

use crate::Saving;
use crate::ipc::{self, BibleLang, ConfigDto, MatugenColors, YoutubeMode};

/// The port the phone remote listens on unless the config says another.
/// Fixed, so the address on a phone's home screen keeps working.
pub const REMOTE_PORT: u16 = 7373;

/// The config file as TOML has it. Settings come before the tables.
#[derive(Debug, Default, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brave_api_key: Option<String>,
    #[serde(default, skip_serializing_if = "is_official")]
    pub youtube: YoutubeMode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub youtube_api_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colors: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage_output: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub no_motion: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub no_keep_awake: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub always_download: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub remote: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remote_port: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_service_start: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_service_end: Option<String>,
    /// Read so an older file still loads; the webview dashboard has no
    /// see-through or blur, so they are not written back.
    #[serde(default, skip_serializing)]
    see_through: Option<u8>,
    #[serde(default, skip_serializing)]
    no_blur: Option<bool>,
    #[serde(default)]
    pub folders: Vec<FolderEntry>,
    #[serde(default)]
    pub bibles: Vec<BibleEntry>,
    /// How the stage looks, as the `[stage]` table.
    #[serde(default, skip_serializing_if = "Look::is_default")]
    pub stage: Look,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub keys: BTreeMap<String, String>,
}

/// A media folder to index.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FolderEntry {
    pub path: PathBuf,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bang: Option<String>,
    /// A text file with titles for the folder's files, one a line: the
    /// file's name, a tab, its title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub names: Option<PathBuf>,
}

/// A Bible translation file, `.json` or `.tsv`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BibleEntry {
    pub lang: BibleLang,
    pub path: PathBuf,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

fn is_official(mode: &YoutubeMode) -> bool {
    *mode == YoutubeMode::Official
}

fn is_false(b: &bool) -> bool {
    !b
}

/// Where the config lives and whether it could be read.
#[derive(Debug, Clone, PartialEq)]
pub struct Loaded {
    pub config: Config,
    pub path: PathBuf,
    /// Why the file couldn't be read; the app then runs with defaults.
    pub error: Option<String>,
    /// The file as it was last read or written.
    stamp: FileStamp,
}

impl Loaded {
    /// Writes `config` to the file, and has it as the one loaded. Refused
    /// over a file that couldn't be read or that changed outside Lantern
    /// since: what it holds would be lost. One that is gone is written again.
    pub fn save(&mut self, _: &Saving, config: Config, home: Option<&Path>) -> Result<(), String> {
        let path = self.path.display();
        let fail = |err: std::io::Error| format!("{path}: {err}");
        let now = FileStamp::read(&self.path);
        if !matches!(now, Ok(FileStamp::MISSING)) {
            if let Some(error) = &self.error {
                return Err(format!(
                    "not saved, because {path} couldn't be read: fix it, then restart Lantern: {error}"
                ));
            }
            if now.map_err(fail)? != self.stamp {
                return Err(format!(
                    "not saved, because {path} was changed outside Lantern: restart Lantern to read it"
                ));
            }
        }
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(fail)?;
        }
        let text = config.to_toml(home)?;
        self.stamp = write_whole(&self.path, text.as_bytes()).map_err(fail)?;
        self.error = None;
        self.config = config;
        Ok(())
    }
}

/// The folders Lantern keeps things in, from the environment.
#[derive(Debug, Clone)]
pub struct Dirs {
    pub home: Option<PathBuf>,
    pub config_file: PathBuf,
    /// `~/.local/share/lantern`: plans, shows, the remote's paired devices.
    pub data: PathBuf,
    /// `~/.cache/lantern`: rendered pages.
    pub cache: PathBuf,
}

impl Dirs {
    /// The phones paired with the remote.
    pub fn remote_devices(&self) -> PathBuf {
        self.data.join("remote-devices.json")
    }

    /// From `env`: `LANTERN_CONFIG`, the XDG folders, and `HOME`.
    pub fn from_env(env: impl Fn(&str) -> Option<String>) -> Dirs {
        let home = env("HOME").map(PathBuf::from);
        let xdg = |var: &str, fallback: &str| match (env(var), &home) {
            (Some(dir), _) if !dir.is_empty() => PathBuf::from(dir).join("lantern"),
            (_, Some(home)) => home.join(fallback).join("lantern"),
            (_, None) => PathBuf::from(fallback).join("lantern"),
        };
        Dirs {
            config_file: env("LANTERN_CONFIG")
                .map(PathBuf::from)
                .unwrap_or_else(|| xdg("XDG_CONFIG_HOME", ".config").join("config.toml")),
            data: xdg("XDG_DATA_HOME", ".local/share"),
            cache: xdg("XDG_CACHE_HOME", ".cache"),
            home,
        }
    }

    pub fn plans(&self) -> PathBuf {
        self.data.join("plans")
    }

    pub fn shows(&self) -> PathBuf {
        self.data.join("shows")
    }
}

impl Config {
    /// Parses a config file's text. Relative paths are resolved against
    /// `dir`, and `~` against `home`.
    pub fn parse(source: &str, dir: &Path, home: Option<&Path>) -> Result<Config, String> {
        let mut config: Config =
            toml::from_str(source).map_err(|err| err.to_string().trim_end().to_string())?;
        for path in config.paths_mut() {
            *path = resolve(path, dir, home);
        }
        Ok(config)
    }

    /// Reads the config file. Never fails: a missing file is the default
    /// config, and a broken one the default with its error.
    pub fn load(dirs: &Dirs) -> Loaded {
        let path = dirs.config_file.clone();
        let mut stamp = FileStamp::MISSING;
        let read = match std::fs::read_to_string(&path) {
            Ok(source) => {
                stamp = FileStamp::of(source.as_bytes());
                let dir = path.parent().unwrap_or(Path::new("."));
                Config::parse(&source, dir, dirs.home.as_deref())
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
            Err(err) => Err(err.to_string()),
        };
        let (config, error) = match read {
            Ok(config) => (config, None),
            Err(error) => (Config::default(), Some(error)),
        };
        Loaded {
            config,
            path,
            error,
            stamp,
        }
    }

    fn paths_mut(&mut self) -> impl Iterator<Item = &mut PathBuf> {
        self.folders
            .iter_mut()
            .flat_map(|f| std::iter::once(&mut f.path).chain(f.names.as_mut()))
            .chain(self.bibles.iter_mut().map(|b| &mut b.path))
            .chain(self.colors.as_mut())
            .chain(self.stage.image.as_mut())
    }

    /// The file's text, with paths under `home` written as `~/…`.
    pub fn to_toml(&self, home: Option<&Path>) -> Result<String, String> {
        let mut written = self.clone();
        if let Some(home) = home {
            for path in written.paths_mut() {
                *path = tilde(path, home);
            }
        }
        let body = toml::to_string(&written).map_err(|err| err.to_string())?;
        Ok(format!(
            "# Lantern's config, written by its settings.\n\n{body}"
        ))
    }

    /// The editable part, as the settings show it: paths as `~/…`.
    pub fn to_dto(&self, home: Option<&Path>) -> ConfigDto {
        let shown = |path: &Path| match home {
            Some(home) => tilde(path, home).display().to_string(),
            None => path.display().to_string(),
        };
        ConfigDto {
            brave_api_key: self.brave_api_key.clone(),
            youtube: self.youtube,
            youtube_api_key: self.youtube_api_key.clone(),
            colors: self.colors.as_deref().map(shown),
            stage_output: self.stage_output.clone(),
            no_motion: self.no_motion,
            no_keep_awake: self.no_keep_awake,
            always_download: self.always_download,
            remote: self.remote,
            remote_port: self.remote_port,
            on_service_start: self.on_service_start.clone(),
            on_service_end: self.on_service_end.clone(),
            folders: self
                .folders
                .iter()
                .map(|f| ipc::FolderEntry {
                    path: shown(&f.path),
                    label: f.label.clone(),
                    bang: f.bang.clone(),
                })
                .collect(),
            bibles: self
                .bibles
                .iter()
                .map(|b| ipc::BibleEntry {
                    lang: b.lang,
                    path: shown(&b.path),
                    name: b.name.clone(),
                })
                .collect(),
            keys: self.keys.clone(),
        }
    }

    /// This config with the settings' edits. What the settings don't show
    /// (a folder's names file, the stage's look) is kept from `self`.
    pub fn with_dto(
        &self,
        dto: ConfigDto,
        dir: &Path,
        home: Option<&Path>,
    ) -> Result<Config, String> {
        let path = |text: &str| resolve(Path::new(text.trim()), dir, home);
        let blank = |text: Option<String>| text.filter(|t| !t.trim().is_empty());
        let folders = dto
            .folders
            .into_iter()
            .map(|f| {
                let at = path(&f.path);
                let names = self
                    .folders
                    .iter()
                    .find(|old| old.path == at)
                    .and_then(|old| old.names.clone());
                let bang = blank(f.bang).map(|b| folder_bang(&b)).transpose()?;
                Ok(FolderEntry {
                    path: at,
                    label: blank(f.label),
                    bang,
                    names,
                })
            })
            .collect::<Result<_, String>>()?;
        Ok(Config {
            brave_api_key: blank(dto.brave_api_key),
            youtube: dto.youtube,
            youtube_api_key: blank(dto.youtube_api_key),
            colors: blank(dto.colors).map(|c| path(&c)),
            stage_output: blank(dto.stage_output),
            no_motion: dto.no_motion,
            no_keep_awake: dto.no_keep_awake,
            always_download: dto.always_download,
            remote: dto.remote,
            remote_port: dto.remote_port,
            on_service_start: blank(dto.on_service_start),
            on_service_end: blank(dto.on_service_end),
            see_through: None,
            no_blur: None,
            folders,
            bibles: dto
                .bibles
                .into_iter()
                .map(|b| BibleEntry {
                    lang: b.lang,
                    path: path(&b.path),
                    name: blank(b.name),
                })
                .collect(),
            stage: self.stage.clone(),
            keys: dto.keys,
        })
    }
}

/// A folder's bang as typed (`h`, `!H`), lowercased without its `!`, or
/// why it can't be one.
pub fn folder_bang(text: &str) -> Result<String, String> {
    let bang = text.trim().trim_start_matches('!').to_lowercase();
    if bang.is_empty() || bang.len() > 8 || !bang.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(format!(
            "“!{bang}” can't be a bang: use 1 to 8 letters or digits, like !h."
        ));
    }
    Ok(bang)
}

/// `path` with `home` written as `~`.
pub fn tilde(path: &Path, home: &Path) -> PathBuf {
    match path.strip_prefix(home) {
        Ok(rest) => PathBuf::from(rest.components().fold(String::from("~"), |mut at, part| {
            at.push('/');
            at.push_str(&part.as_os_str().to_string_lossy());
            at
        })),
        Err(_) => path.to_path_buf(),
    }
}

/// `path` as the config reads it: `~` is `home`, and relative is relative
/// to `dir`.
pub fn resolve(path: &Path, dir: &Path, home: Option<&Path>) -> PathBuf {
    let path = match (path.strip_prefix("~"), home) {
        (Ok(rest), Some(home)) => home.join(rest),
        _ => path.to_path_buf(),
    };
    dir.join(path)
}

/// The Material roles in a Matugen `colors.json`: a flat map of role to
/// `#rrggbb` (as amane writes it), or Matugen's own `{"colors": {"dark":
/// {role: …}}}`. `None` when it has no surface, text or accent colour.
pub fn parse_matugen(json: &str) -> Option<MatugenColors> {
    let root: serde_json::Value = serde_json::from_str(json).ok()?;
    let role = |name: &str| -> Option<String> {
        [
            root.get(name),
            root.pointer(&format!("/colors/dark/{name}")),
            root.pointer(&format!("/colors/{name}/dark")),
        ]
        .into_iter()
        .flatten()
        .find_map(|v| v.as_str())
        .filter(|hex| hex.starts_with('#') && matches!(hex.len(), 4 | 7))
        .map(str::to_lowercase)
    };
    let surface = role("surface")?;
    let on_surface = role("on_surface")?;
    let primary = role("primary")?;
    let or = |name: &str, fallback: &str| role(name).unwrap_or_else(|| fallback.to_string());
    Some(MatugenColors {
        surface_container_lowest: or("surface_container_lowest", &surface),
        surface_dim: or("surface_dim", &surface),
        surface_container_low: or("surface_container_low", &surface),
        surface_container: or("surface_container", &surface),
        surface_container_high: or("surface_container_high", &surface),
        surface_container_highest: or("surface_container_highest", &surface),
        on_surface_variant: or("on_surface_variant", &on_surface),
        outline: or("outline", &on_surface),
        outline_variant: or("outline_variant", &surface),
        on_primary: or("on_primary", &surface),
        primary_container: or("primary_container", &primary),
        on_primary_container: or("on_primary_container", &on_surface),
        surface,
        on_surface,
        primary,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: &str = "/home/ana";

    fn parse(source: &str) -> Result<Config, String> {
        Config::parse(source, Path::new("/etc/cq"), Some(Path::new(HOME)))
    }

    #[test]
    fn paths_resolve_and_a_saved_config_reads_back_the_same() {
        let config = parse(
            r#"
            colors = "~/.config/amane/colors.json"
            remote = true
            see_through = 40
            [[folders]]
            path = "~/Music"
            label = "Music"
            bang = "m"
            names = "~/Music/names.tsv"
            [[folders]]
            path = "media"
            [[bibles]]
            lang = "es"
            path = "/srv/rv1909.tsv"
            [stage]
            font = "DejaVu Serif"
            "#,
        )
        .unwrap();
        assert_eq!(config.folders[0].path, Path::new("/home/ana/Music"));
        assert_eq!(config.folders[1].path, Path::new("/etc/cq/media"));
        let text = config.to_toml(Some(Path::new(HOME))).unwrap();
        assert!(text.contains("path = \"~/Music\""), "{text}");
        assert!(!text.contains("see_through"), "{text}");
        let mut back = parse(&text).unwrap();
        back.see_through = config.see_through;
        assert_eq!(back, config);
    }

    #[test]
    fn a_config_is_saved_only_over_the_file_that_was_read() {
        let dir = std::env::temp_dir().join(format!("lantern-config-{}", std::process::id()));
        let file = dir.join("config.toml");
        // What the file held at the start, what it holds at the save, and
        // whether the save goes through. The folder is there once a file is.
        let cases = [
            (None, None, true),
            (Some("remote = false"), Some("remote = false"), true),
            (Some("remote = false"), None, true),
            (Some("remote = maybe"), Some("remote = maybe"), false),
            (Some("remote = maybe"), None, true),
            (Some("remote = false"), Some("no_motion = true"), false),
            (None, Some("no_motion = true"), false),
        ];
        let put = |text: Option<&str>| match text {
            Some(text) => {
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(&file, text).unwrap();
            }
            None => drop(std::fs::remove_file(&file)),
        };
        let saving = &Saving::default();
        for case @ (start, now, saves) in cases {
            put(start);
            let mut loaded = Config::load(&Dirs::from_env(|var| {
                (var == "LANTERN_CONFIG").then(|| file.display().to_string())
            }));
            put(now);
            let mut on = loaded.config.clone();
            on.remote = true;
            assert_eq!(
                loaded.save(saving, on.clone(), None).is_ok(),
                saves,
                "{case:?}"
            );
            let held = std::fs::read_to_string(&file).unwrap();
            if saves {
                assert!(held.contains("remote = true"), "{case:?}");
                assert_eq!(
                    loaded.save(saving, on, None),
                    Ok(()),
                    "its own save, {case:?}"
                );
            } else {
                assert_eq!(Some(&*held), now, "{case:?}");
            }
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn unknown_keys_are_errors() {
        let err = parse("[[folders]]\npath = \"a\"\nlabl = \"A\"").unwrap_err();
        assert!(err.contains("labl"), "{err}");
    }

    #[test]
    fn the_settings_edit_keeps_what_they_dont_show() {
        let home = Some(Path::new(HOME));
        let config = parse(
            "[[folders]]\npath = \"~/Music\"\nnames = \"~/n.tsv\"\n[stage]\nfont = \"Serif\"\n",
        )
        .unwrap();
        let mut dto = config.to_dto(home);
        assert_eq!(dto.folders[0].path, "~/Music");
        dto.folders[0].bang = Some("!M".into());
        let edited = config
            .with_dto(dto.clone(), Path::new("/etc/cq"), home)
            .unwrap();
        assert_eq!(edited.folders[0].bang.as_deref(), Some("m"));
        assert_eq!(edited.folders[0].names, config.folders[0].names);
        assert_eq!(edited.stage, config.stage);
        dto.folders[0].bang = Some("no way".into());
        assert!(config.with_dto(dto, Path::new("/etc/cq"), home).is_err());
    }

    #[test]
    fn matugen_roles_read_flat_or_nested_and_fill_gaps() {
        let flat = r##"{"surface":"#151218","on_surface":"#E8E0E8","primary":"#dabaf9"}"##;
        let colors = parse_matugen(flat).unwrap();
        assert_eq!(colors.on_surface, "#e8e0e8");
        assert_eq!(colors.surface_dim, "#151218");
        let nested = r##"{"colors":{"dark":{"surface":"#000000","on_surface":"#ffffff","primary":"#ff0000","outline":"#777777"}}}"##;
        assert_eq!(parse_matugen(nested).unwrap().outline, "#777777");
        assert_eq!(parse_matugen(r##"{"primary":"#ff0000"}"##), None);
        assert_eq!(parse_matugen("not json"), None);
    }
}
