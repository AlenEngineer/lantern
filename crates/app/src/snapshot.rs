//! The engine's state as the webviews and the phone read it: pure
//! conversions into the DTOs of [`crate::ipc`] and [`lantern_remote`].

use std::hash::{DefaultHasher, Hash, Hasher};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use chrono::{DateTime, Local, Timelike};
use lantern_engine::{
    Action, FadeTime, Frames, Kind, Layout, Location, Look, LookChange, Media, MediaReport, Meets,
    Phase, Place, Plan, Playback, Resource, Scene, SceneId, SectionLoop, StageEvent, StageState,
    Step, StepId, TextLayout, Timing, slide_labels, timing,
};
use lantern_source_clock::Clock;

use crate::ipc::{
    self, ClockDto, ClockMode, CompanionSoundDto, FadeOutDto, LayoutDto, LookDto, LookOverrideDto,
    MediaState, MediaTick, PlanDto, ResourceRef, StepSoundDto,
};
use crate::{config, media};

/// The meta key a clock resource keeps the line above it under.
pub const HEADING: &str = "heading";

/// A scene's id as the webviews carry it.
pub fn scene_raw(id: SceneId) -> u64 {
    serde_json::to_value(id)
        .ok()
        .and_then(|v| v.as_u64())
        .unwrap_or_default()
}

/// The scene a webview named.
pub fn scene_id(raw: u64) -> Option<SceneId> {
    serde_json::from_value(raw.into()).ok()
}

fn ms(d: Duration) -> u64 {
    u64::try_from(d.as_millis()).unwrap_or(u64::MAX)
}

/// `event` as a [`MediaTick`], when all it does to `stage` (the state before
/// it) is move the program's timeline: same playback, same duration.
pub fn position_tick(stage: &StageState, event: &StageEvent) -> Option<MediaTick> {
    let StageEvent::Media {
        scene,
        media: Media::Timed(now),
    } = event
    else {
        return None;
    };
    let program = stage.program.as_ref().filter(|p| p.id == *scene)?;
    let Media::Timed(was) = &program.media else {
        return None;
    };
    (was.playback == now.playback && was.duration == now.duration).then(|| MediaTick {
        scene_id: scene_raw(*scene),
        position_ms: ms(now.position),
        duration_ms: now.duration.map(ms),
    })
}

pub fn resource_ref(r: &Resource) -> ResourceRef {
    let from = r
        .subtitle
        .clone()
        .or_else(|| r.folder.as_ref().map(|f| f.name().to_string()));
    ResourceRef {
        id: r.id.as_str().to_string(),
        title: r.title.clone(),
        kind: r.kind.name().to_string(),
        facts: match from {
            Some(from) => format!("{from} · {}", r.kind.name()),
            None => r.kind.name().to_string(),
        },
        thumb: media::youtube_thumb(r),
        src: match r.kind {
            Kind::Image | Kind::Video | Kind::Audio | Kind::Web => media::src(r),
            _ => None,
        },
    }
}

/// How loud the background track is under another sound.
const LOWERED: f32 = 0.25;

/// Whether `scene` has ended or failed: nothing of it is heard any more.
pub fn over(scene: &Scene) -> bool {
    match &scene.media {
        Media::Timed(timed) => timed.playback == Playback::Ended,
        Media::Failed { .. } => true,
        Media::Frames(_) => false,
    }
}

/// The bed and the background track ([`StageState::bed`],
/// [`StageState::track`]) as the stage plays them. One that is over is left
/// out, so a stage window opened again doesn't start it from the top.
pub fn companions(stage: &StageState) -> [Option<CompanionSoundDto>; 2] {
    let sound = |scene: &Option<Scene>, volume| {
        let scene = scene.as_ref().filter(|scene| !over(scene))?;
        Some(CompanionSoundDto {
            scene_id: scene_raw(scene.id),
            src: media::src(&scene.resource)?,
            volume,
            fade_in_ms: scene.fade_in.map_or(0, fade_ms),
        })
    };
    let track = if stage.lowered { LOWERED } else { 1.0 };
    [sound(&stage.bed, 1.0), sound(&stage.track, track)]
}

/// `fade` in milliseconds.
pub fn fade_ms(fade: FadeTime) -> u32 {
    u32::try_from(ms(fade.duration())).unwrap_or(u32::MAX)
}

/// What is on fading out, if it is. `ends_apart`: the bed ends with the
/// step. Under a picture that fades it always goes, as the stage is cleared
/// then.
pub fn fade_out(stage: &StageState, ends_apart: bool) -> Option<FadeOutDto> {
    stage.fading_out.map(|fade| FadeOutDto {
        duration_ms: fade_ms(fade.over),
        picture: fade.picture,
        bed: fade.picture || ends_apart,
    })
}

/// Why `r` can't be shown, if it can't: its file is gone.
pub fn problem(r: &Resource) -> Option<String> {
    let path = r.location.as_path()?;
    (!path.exists()).then(|| format!("{} is missing", path.display()))
}

/// What `resource` is called wherever it is on or comes up: the name of the
/// `step` it is shown for, which a rename changes, or its own title. `None`
/// with neither.
pub fn title(step: Option<&Step>, resource: Option<&Resource>) -> Option<String> {
    let own = resource.map(|resource| &resource.title);
    step.map(|step| &step.label).or(own).cloned()
}

/// A scene as the webviews draw it, shown for `step`. `pages` gives a
/// document's rendered pages, once they are.
pub fn scene(
    scene: &Scene,
    step: Option<&Step>,
    queued: bool,
    pages: &dyn Fn(&Resource) -> Option<Vec<PathBuf>>,
) -> ipc::Scene {
    let resource = &scene.resource;
    let (src, frames) = match &resource.location {
        Location::Inline(_) => (None, text_frames(scene)),
        _ if media::is_paged(resource) => match pages(resource) {
            Some(pages) => (
                pages.get(scene.frame()).map(|page| media::file_url(page)),
                (1..=pages.len())
                    .map(|n| ipc::Frame {
                        label: n.to_string(),
                        text: None,
                        titled: false,
                    })
                    .collect(),
            ),
            None => (None, Vec::new()),
        },
        _ => (media::src(resource), Vec::new()),
    };
    ipc::Scene {
        id: scene_raw(scene.id),
        title: title(step, Some(resource)).unwrap_or_default(),
        resource: resource_ref(resource),
        src,
        media: media_state(&scene.media),
        page: scene.position().and_then(Frames::label),
        frames,
        layout: match &scene.layout {
            Layout::One => LayoutDto::One,
            Layout::Beside(second) => LayoutDto::Beside {
                second: second_ref(second, pages),
            },
            Layout::LowerThird(second) => LayoutDto::LowerThird {
                second: second_ref(second, pages),
            },
        },
        fade_in_ms: scene.fade_in.map(|fade| ms(fade.duration())),
        step_id: step.map(|step| step.id.get()),
        queued,
        text_layout: TextLayout::of(resource),
        clock_heading: resource.meta.get(HEADING).cloned(),
    }
}

/// A layout's second thing, with what the stage draws it from in `src`: a
/// text's own words as a `data:` URL, the first of a document's pages it shows
/// (its own, for a page opened out of its file) once they are rendered, and a
/// picture's URL as ever.
fn second_ref(second: &Resource, pages: &dyn Fn(&Resource) -> Option<Vec<PathBuf>>) -> ResourceRef {
    let listed = resource_ref(second);
    let src = match &second.location {
        Location::Inline(words) => Some(text_url(words)),
        _ if media::is_paged(second) => {
            pages(second).and_then(|pages| pages.first().map(|page| media::file_url(page)))
        }
        _ => listed.src,
    };
    ResourceRef { src, ..listed }
}

/// `words` as a URL that holds them.
fn text_url(words: &str) -> String {
    let mut url = String::from("data:text/plain;charset=utf-8,");
    for byte in words.bytes() {
        match byte.is_ascii_alphanumeric() {
            true => url.push(char::from(byte)),
            false => url.push_str(&format!("%{byte:02X}")),
        }
    }
    url
}

/// What a clock resource counts, and its heading; `None` for any other.
pub fn clock_dto(resource: &Resource) -> Option<ClockDto> {
    let clock = Clock::of(resource)?;
    let (mode, seconds, minutes_of_day) = match clock {
        Clock::Now => (ClockMode::Now, None, None),
        Clock::Up => (ClockMode::Up, None, None),
        Clock::Down(length) => (ClockMode::Down, Some(length.as_secs()), None),
        Clock::Until(time) => (ClockMode::Until, None, Some(time.as_secs() / 60)),
    };
    Some(ClockDto {
        mode,
        seconds,
        minutes_of_day,
        heading: resource.meta.get(HEADING).cloned(),
    })
}

/// The words of a text the operator can edit: inline text that isn't a
/// clock.
pub fn text_body(resource: &Resource) -> Option<String> {
    let editable = resource.kind == Kind::Text && Clock::of(resource).is_none();
    editable
        .then(|| resource.location.as_text().map(str::to_string))
        .flatten()
}

/// `path` as the dashboard shows it, home as `~`.
fn shown_path(path: &Path, home: Option<&Path>) -> String {
    home.map_or_else(|| path.to_path_buf(), |home| config::tilde(path, home))
        .display()
        .to_string()
}

/// What a section or a step changes of the look. `None` when nothing.
pub fn look_change(change: Option<&LookChange>, home: Option<&Path>) -> Option<LookOverrideDto> {
    let change = change.filter(|change| !change.is_empty())?;
    Some(LookOverrideDto {
        background: change.background.map(|c| c.to_string()),
        image: change.image.as_deref().map(|path| shown_path(path, home)),
        image_url: change.image.as_deref().map(media::file_url),
        no_image: change.no_image,
        dim: change.dim,
        text: change.text.map(|c| c.to_string()),
        font: change.font.clone(),
        max_size: change.max_size,
    })
}

/// What the plan's own look changes of `usual`, the look for all plans.
/// `None` when it has none, or one the same as `usual`.
pub fn plan_look(own: Option<&Look>, usual: &Look, home: Option<&Path>) -> Option<LookOverrideDto> {
    let own = own.filter(|own| *own != usual)?;
    let image = own.image.as_deref().filter(|_| own.image != usual.image);
    Some(LookOverrideDto {
        background: (own.background != usual.background).then(|| own.background.to_string()),
        image: image.map(|path| shown_path(path, home)),
        image_url: image.map(media::file_url),
        no_image: own.image.is_none() && usual.image.is_some(),
        dim: (own.dim != usual.dim).then_some(own.dim),
        text: (own.text != usual.text).then(|| own.text.to_string()),
        font: own.font.clone().filter(|_| own.font != usual.font),
        max_size: (own.max_size != usual.max_size).then_some(own.max_size),
    })
}

/// What `scene`'s rendered pages ([`media::pages_of`]) say of it: how many
/// there are, where it isn't counted yet, or that a page opened out of its
/// file is no longer in it. `None` when that is nothing new.
pub fn pages_report(scene: &Scene, pages: &[PathBuf]) -> Option<MediaReport> {
    scene.position()?;
    match (NonZeroUsize::new(pages.len()), scene.resource.page_of()) {
        (Some(count), _) => scene.uncounted().then_some(MediaReport::Frames(count)),
        (None, Some(n)) => Some(MediaReport::Failed {
            reason: format!("its file has no page {} any more", n + 1),
        }),
        (None, None) => None,
    }
}

/// Something coming up that isn't in the engine's preview: the queue's
/// front or the plan's next step, as it would come on, from its start, its
/// pages counted once rendered, or failed where its page is gone or its pages
/// couldn't be rendered, as `failed` says. Its id is made from what it is,
/// past any id the stage gives a scene.
pub fn upcoming(
    resource: &Resource,
    step: Option<&Step>,
    queued: bool,
    look: &Look,
    failed: Option<String>,
    pages: &dyn Fn(&Resource) -> Option<Vec<PathBuf>>,
) -> Option<ipc::Scene> {
    let mut hasher = DefaultHasher::new();
    let step_id = step.map(|step| step.id.get());
    (resource.id.as_str(), step_id, queued).hash(&mut hasher);
    let mut scene = Scene {
        id: scene_id(hasher.finish() | 1 << 63)?,
        resource: Arc::new(resource.clone()),
        media: Media::guess(resource),
        fade_in: None,
        layout: Layout::One,
        slides: Vec::new(),
    }
    .split_for(look);
    // The engine has no scene to report to until it comes on.
    let failed = failed.map(|reason| MediaReport::Failed { reason });
    match failed.or_else(|| pages_report(&scene, &pages(resource)?)) {
        Some(MediaReport::Failed { reason }) => scene.media = Media::Failed { reason },
        Some(MediaReport::Frames(count)) => scene.media = Media::Frames(Frames::new(Some(count))),
        _ => {}
    }
    Some(self::scene(&scene, step, queued, pages))
}

/// Inline text's slides. A Bible passage's are named after its verses.
fn text_frames(scene: &Scene) -> Vec<ipc::Frame> {
    let pieces: Vec<usize> = scene.slides.iter().map(Vec::len).collect();
    let verses: Vec<String> = scene
        .resource
        .meta
        .get("verses")
        .map(|verses| verses.split(',').map(|v| v.trim().to_string()).collect())
        .unwrap_or_default();
    let labels = slide_labels(&pieces, &verses);
    scene
        .slides
        .iter()
        .flatten()
        .zip(labels)
        .zip(scene.titled())
        .map(|((text, label), titled)| ipc::Frame {
            label,
            text: Some(text.clone()),
            titled,
        })
        .collect()
}

fn media_state(m: &Media) -> MediaState {
    match m {
        Media::Frames(frames) => MediaState::Frames {
            frame: frames.current(),
            count: frames.count().map(NonZeroUsize::get),
        },
        Media::Timed(timed) => MediaState::Timed {
            playback: match timed.playback {
                Playback::Paused => ipc::Playback::Paused,
                Playback::Playing => ipc::Playback::Playing,
                Playback::Ended => ipc::Playback::Ended,
            },
            position_ms: ms(timed.position),
            duration_ms: timed.duration.map(ms),
        },
        Media::Failed { reason } => MediaState::Failed {
            reason: reason.clone(),
        },
    }
}

/// What a stage webview reported, as the engine takes it. `None` for a
/// count of no frames, which no stage can mean.
pub fn media_report(report: ipc::MediaReport) -> Option<MediaReport> {
    Some(match report {
        ipc::MediaReport::Frames { count } => MediaReport::Frames(NonZeroUsize::new(count)?),
        ipc::MediaReport::Timeline { duration_ms } => MediaReport::Timeline {
            duration: duration_ms.map(Duration::from_millis),
        },
        ipc::MediaReport::Position { position_ms } => {
            MediaReport::Position(Duration::from_millis(position_ms))
        }
        ipc::MediaReport::Ended => MediaReport::Ended,
        ipc::MediaReport::Failed { reason } => MediaReport::Failed { reason },
    })
}

pub fn look(l: &Look) -> LookDto {
    LookDto {
        background: l.background.to_string(),
        image: l.image.as_deref().map(media::file_url),
        text: l.text.to_string(),
        font: l.font.clone(),
        max_size: l.max_size,
        min_size: l.min_size,
        dim: l.dim,
        no_reference: l.no_reference,
        band: l.band.map(|band| band.to_string()),
    }
}

/// The plan as rows under their sections, each where `place` says
/// ([`lantern_engine::Engine::place_of`]), its resources as `listed` gives
/// them.
pub fn plan(
    plan: &Plan,
    id: String,
    place: &dyn Fn(StepId) -> Place,
    timing: &Timing,
    listed: &dyn Fn(&Resource) -> ResourceRef,
    usual: &Look,
    home: Option<&Path>,
) -> PlanDto {
    let mut sections: Vec<ipc::Section> = Vec::new();
    let mut steps: Vec<ipc::Step> = Vec::new();
    for (row, step) in plan.steps().iter().enumerate() {
        if let Action::Section {
            budget,
            auto_advance,
            loop_mode,
            shuffle,
        } = &step.action
        {
            let timed = timing.sections.iter().find(|s| s.id == step.id);
            sections.push(ipc::Section {
                id: step.id.get(),
                lock: section_lock(&id, step.id),
                title: step.label.clone(),
                first_step: steps.len(),
                step_count: 0,
                auto: *auto_advance,
                r#loop: *loop_mode != SectionLoop::Once,
                shuffle: *shuffle,
                planned_ms: budget.map(ms),
                elapsed_ms: timed.and_then(|s| match s.phase {
                    Phase::Running { elapsed, .. } => Some(ms(elapsed)),
                    Phase::Done { took } => took.map(ms),
                    Phase::Coming { .. } => None,
                }),
                loop_mode: match loop_mode {
                    SectionLoop::Once => ipc::LoopMode::Once,
                    SectionLoop::Forever => ipc::LoopMode::Forever,
                    SectionLoop::Count(_) => ipc::LoopMode::Count,
                },
                loop_count: match loop_mode {
                    SectionLoop::Count(n) => Some(*n),
                    _ => None,
                },
                look: look_change(step.look.as_ref(), home),
                effective_look: look(&plan.look_at(row, usual)),
            });
            continue;
        }
        let estimate = timing::estimate(step, None);
        let (kind, resource, detail) = match &step.action {
            Action::Show { resource } => (
                ipc::StepKind::Show,
                Some(resource),
                match estimate.basis {
                    timing::Basis::Guess => resource.kind.name().to_string(),
                    _ => clock(estimate.length),
                },
            ),
            Action::Live { .. } => (ipc::StepKind::Live, None, "live".to_string()),
            Action::Blank => (ipc::StepKind::Blank, None, "black".to_string()),
            Action::Note | Action::Section { .. } => {
                (ipc::StepKind::Blank, None, "note".to_string())
            }
        };
        if let Some(section) = sections.last_mut() {
            section.step_count += 1;
        }
        steps.push(ipc::Step {
            id: step.id.get(),
            section: sections.len().checked_sub(1),
            kind,
            title: step.label.clone(),
            resource: resource.map(listed),
            place: match place(step.id) {
                Place::Done => ipc::Place::Done,
                Place::Skipped => ipc::Place::Skipped,
                Place::Current => ipc::Place::Current,
                Place::Ahead => ipc::Place::Ahead,
            },
            detail,
            duration_ms: (estimate.basis != timing::Basis::Guess).then(|| ms(estimate.length)),
            auto: plan.goes_on(step.id),
            own_auto: step.goes_on,
            problem: resource.and_then(problem),
            text_body: resource.and_then(text_body),
            text_layout: resource.map(TextLayout::of).unwrap_or_default(),
            clock: resource.and_then(clock_dto),
            sound: step.sound.as_ref().map(|sound| StepSoundDto {
                resource: listed(&sound.resource),
                keep_playing: sound.until.is_some(),
                duck: sound.meets == Meets::Under,
            }),
            look: look_change(step.look.as_ref(), home),
            effective_look: look(&plan.look_at(row, usual)),
        });
    }
    PlanDto {
        id,
        name: plan.title.clone(),
        sections,
        steps,
        look: plan_look(plan.look.as_ref(), usual, home),
        effective_look: look(plan.look.as_ref().unwrap_or(usual)),
    }
}

/// What a phone kept to the section headed `heading` of the plan `plan`
/// ([`PlanDto::id`]) names it by, whatever it is called. Every plan counts its
/// steps from 0, so the plan is part of it; one in no file has no name to
/// give, and its sections can't be kept to.
pub fn section_lock(plan: &str, heading: StepId) -> Option<String> {
    (!plan.is_empty()).then(|| format!("{plan}#{}", heading.get()))
}

/// `3:07`, `1:02:07`.
pub fn clock(d: Duration) -> String {
    let s = d.as_secs();
    match s / 3600 {
        0 => format!("{}:{:02}", s / 60, s % 60),
        h => format!("{h}:{:02}:{:02}", s / 60 % 60, s % 60),
    }
}

fn time_of_day(at: SystemTime) -> (String, Duration) {
    let local = DateTime::<Local>::from(at);
    let since = Duration::from_secs(u64::from(local.num_seconds_from_midnight()));
    (format!("{:02}:{:02}", local.hour(), local.minute()), since)
}

/// The clock's side of the plan: when it starts and ends, and how the
/// service keeps to it. `None` with nothing to say.
pub fn timing_dto(
    plan: &Plan,
    timing: &Timing,
    live_since: Option<SystemTime>,
) -> Option<ipc::Timing> {
    let starts = plan.starts;
    let total = plan
        .target
        .unwrap_or_else(|| timing::schedule(plan, &|_| None).total);
    let planned_end = starts.map(|starts| starts.plus(total));
    let expected = timing.end.map(time_of_day);
    let behind = match (starts, expected.as_ref()) {
        (Some(starts), Some((_, since))) => {
            let day = 24 * 3600;
            let planned = (starts.since_midnight() + total).as_secs() as i64;
            Some((since.as_secs() as i64 - planned + day / 2).rem_euclid(day) - day / 2)
        }
        _ => None,
    };
    let pace = timing
        .running()
        .and_then(|s| s.pace())
        .map(|pace| match pace {
            lantern_engine::Pace::OnTrack => ipc::Pace::OnTrack,
            lantern_engine::Pace::Tight => ipc::Pace::Tight,
            lantern_engine::Pace::Over => ipc::Pace::Over,
        });
    let dto = ipc::Timing {
        starts_at: starts.map(String::from),
        ends_at: planned_end.map(String::from),
        expected_end_at: expected.map(|(text, _)| text),
        live_since_ms: live_since
            .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
            .map(ms),
        pace,
        pace_label: behind.map(|secs| match secs {
            -59..=59 => "on time".to_string(),
            s if s > 0 => format!("+{}", clock(Duration::from_secs(s as u64))),
            s => format!("-{}", clock(Duration::from_secs(s.unsigned_abs()))),
        }),
    };
    (dto != ipc::Timing::default()).then_some(dto)
}

/// The phone's copy of the plan, its sections as rows of their own, those
/// with no steps too.
pub fn phone_plan(plan: &PlanDto) -> lantern_remote::Plan {
    use lantern_remote::{Place, Step, StepKind};
    let headings = |n: usize| {
        let here = plan.sections.iter().filter(move |s| s.first_step == n);
        here.map(|section| Step {
            id: section.id,
            label: section.title.clone(),
            kind: StepKind::Section,
            place: Place::Ahead,
            detail: section
                .planned_ms
                .map_or_else(String::new, |planned| clock(Duration::from_millis(planned))),
            problem: None,
            lock: section.lock.clone(),
        })
    };
    let mut steps = Vec::new();
    for (n, step) in plan.steps.iter().enumerate() {
        steps.extend(headings(n));
        steps.push(Step {
            id: step.id,
            label: step.title.clone(),
            kind: match step.kind {
                ipc::StepKind::Show => StepKind::Show,
                ipc::StepKind::Live => StepKind::Live,
                ipc::StepKind::Blank => StepKind::Blank,
            },
            place: match step.place {
                ipc::Place::Done => Place::Done,
                ipc::Place::Skipped => Place::Skipped,
                ipc::Place::Current => Place::Current,
                ipc::Place::Ahead => Place::Ahead,
            },
            detail: step.detail.clone(),
            problem: step.problem.clone(),
            lock: None,
        });
    }
    steps.extend(headings(plan.steps.len()));
    lantern_remote::Plan {
        name: plan.name.clone(),
        steps,
    }
}

/// What is on stage for `step`, for the phone.
pub fn phone_live(scene: &Scene, step: Option<&Step>) -> lantern_remote::Live {
    let listed = resource_ref(&scene.resource);
    lantern_remote::Live {
        id: listed.id,
        title: title(step, Some(&scene.resource)).unwrap_or_default(),
        facts: listed.facts,
        playing: scene.timed().map(|on| on.playback == Playback::Playing),
        slides: scene.position().and_then(Frames::label),
        failed: match &scene.media {
            Media::Failed { reason } => Some(reason.clone()),
            Media::Frames(_) | Media::Timed(_) => None,
        },
    }
}

/// The dashboard's colours, for the phone's page.
pub fn phone_colors(colors: Option<&ipc::MatugenColors>) -> lantern_remote::Colors {
    let c = colors.cloned().unwrap_or_else(|| ipc::MatugenColors {
        surface: "#141218".into(),
        surface_container: "#211f26".into(),
        surface_container_high: "#2b2930".into(),
        on_surface: "#e6e0e9".into(),
        on_surface_variant: "#cac4d0".into(),
        primary: "#d0bcff".into(),
        on_primary: "#381e72".into(),
        ..ipc::MatugenColors::default()
    });
    lantern_remote::Colors {
        ground: c.surface,
        card: c.surface_container,
        raised: c.surface_container_high,
        text: c.on_surface,
        dim: c.on_surface_variant,
        accent: c.primary,
        on_accent: c.on_primary,
        live: "#4caf50".into(),
        danger: "#ffb4ab".into(),
    }
}

/// A search as the phone lists it, by source.
pub fn phone_found(response: &ipc::SearchResponse, waiting: bool) -> lantern_remote::Found {
    lantern_remote::Found {
        text: response.text.clone(),
        busy: response.busy,
        waiting,
        groups: response
            .groups
            .iter()
            .map(|group| lantern_remote::Group {
                name: group.name.clone(),
                error: group.error.clone(),
                hits: response
                    .results
                    .iter()
                    .filter(|hit| hit.source_id == group.source_id)
                    .map(|hit| lantern_remote::Hit {
                        id: hit.resource.id.clone(),
                        title: hit.resource.title.clone(),
                        facts: hit.resource.facts.clone(),
                        warning: hit.warning.clone(),
                    })
                    .collect(),
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lantern_engine::{ResourceId, SourceId};

    fn resource(kind: Kind, location: Location) -> Resource {
        let source = SourceId::new("t").unwrap();
        Resource::new(ResourceId::new(&source, "r"), "Title", kind, location)
    }

    #[test]
    fn the_phone_counts_slides_from_one_and_only_where_there_are_several() {
        let deck = resource(Kind::Document, Location::File("a.pdf".into()));
        let engine = lantern_engine::Engine::new();
        engine.show_now(Arc::new(deck));
        let on = || engine.stage().program.unwrap();
        let slides = || {
            let on = on();
            let page = scene(&on, None, false, &|_| None).page;
            let phone = phone_live(&on, None).slides;
            assert_eq!(page, phone, "the dashboard says the same");
            phone
        };
        let count = |n| engine.report(on().id, MediaReport::Frames(NonZeroUsize::new(n).unwrap()));
        assert_eq!(slides().as_deref(), Some("1 / …"), "not counted yet");
        count(3);
        engine.next();
        assert_eq!(slides().as_deref(), Some("2 / 3"));
        count(1);
        assert_eq!(slides(), None, "a single page");

        // A text too long for one slide: as many as the monitors draw.
        let long = Location::Inline("Tu palabra es lámpara. ".repeat(100));
        let long = resource(Kind::Text, long);
        engine.show_now(Arc::new(long.clone()));
        let drawn = scene(&on(), None, false, &|_| None).frames;
        assert!(drawn.len() > 1, "{}", drawn.len());
        assert!(drawn.iter().all(|f| f.titled), "a line by itself");
        let of = format!("1 / {}", drawn.len());
        assert_eq!(slides().as_ref(), Some(&of));
        let look = Look::default();
        let next = upcoming(&long, None, false, &look, None, &|_| Some(vec![])).unwrap();
        assert_eq!(next.page, Some(of), "coming up");

        let lines = Location::Inline("Una línea\n".repeat(100));
        engine.show_now(Arc::new(resource(Kind::Text, lines)));
        let drawn = scene(&on(), None, false, &|_| None).frames;
        assert!(drawn.len() > 1 && drawn[0].titled, "{drawn:?}");
        assert!(drawn[1..].iter().all(|f| !f.titled), "{drawn:?}");
    }

    #[test]
    fn rendered_pages_count_a_document_and_fail_a_page_that_is_gone() {
        let file = resource(Kind::Document, Location::File("a.pdf".into()));
        let gone = || "its file has no page 9 any more".to_string();
        let count = |n| MediaReport::Frames(NonZeroUsize::new(n).unwrap());
        for (resource, pages, report) in [
            (file.clone(), 3, Some(count(3))),
            (file.page(1), 1, None),
            (
                file.page(8),
                0,
                Some(MediaReport::Failed { reason: gone() }),
            ),
        ] {
            let scene = Scene {
                id: scene_id(1).unwrap(),
                media: Media::guess(&resource),
                resource: Arc::new(resource),
                fade_in: None,
                layout: Layout::One,
                slides: Vec::new(),
            };
            let pages = vec![PathBuf::new(); pages];
            assert_eq!(pages_report(&scene, &pages), report, "{:?}", scene.resource);
        }
        let look = Look::default();
        let next = upcoming(&file.page(8), None, false, &look, None, &|_| Some(vec![])).unwrap();
        assert_eq!(next.media, MediaState::Failed { reason: gone() }, "next");
        let three = vec![PathBuf::new(); 3];
        let next = upcoming(&file, None, false, &look, None, &|_| Some(three.clone())).unwrap();
        assert_eq!(next.page.as_deref(), Some("1 / 3"), "counted once rendered");
    }

    #[test]
    fn a_renamed_step_is_called_by_its_name_on_every_screen() {
        let shown = resource(Kind::Image, Location::File("portrait.png".into()));
        let step = Step::new(
            "Psalm",
            Action::Show {
                resource: shown.clone(),
            },
        );
        for (step, name) in [(Some(&step), "Psalm"), (None, "Title")] {
            let next = upcoming(&shown, step, false, &Look::default(), None, &|_| None).unwrap();
            assert_eq!(next.title, name);
            let engine = lantern_engine::Engine::new();
            engine.show_now(Arc::new(shown.clone()));
            let on = engine.stage().program.unwrap();
            assert_eq!(scene(&on, step, false, &|_| None).title, name);
            assert_eq!(phone_live(&on, step).title, name);
        }
    }

    #[test]
    fn the_phone_lists_every_heading_those_with_no_steps_too() {
        let section = |title: &str, first_step| ipc::Section {
            title: title.into(),
            first_step,
            ..ipc::Section::default()
        };
        let plan = PlanDto {
            sections: vec![
                section("Empty", 0),
                section("Music", 0),
                section("Later", 1),
                section("Last", 1),
            ],
            steps: vec![ipc::Step {
                title: "Song".into(),
                place: ipc::Place::Skipped,
                ..ipc::Step::default()
            }],
            ..PlanDto::default()
        };
        let rows = phone_plan(&plan).steps;
        let labels: Vec<&str> = rows.iter().map(|row| row.label.as_str()).collect();
        assert_eq!(labels, ["Empty", "Music", "Song", "Later", "Last"]);
        let skipped = lantern_remote::Place::Skipped;
        assert_eq!(rows[2].place, skipped, "jumped over, not done");
    }

    #[test]
    fn a_layouts_second_carries_what_the_stage_draws_it_from() {
        let src = |kind, location| second_ref(&resource(kind, location), &|_| None).src;
        assert_eq!(
            src(Kind::Text, Location::Inline("Fe, 100%\nsí".into())).as_deref(),
            Some("data:text/plain;charset=utf-8,Fe%2C%20100%25%0As%C3%AD")
        );
        let picture = "https://example.org/a.jpg";
        for kind in [Kind::Image, Kind::Web] {
            let src = src(kind.clone(), Location::Url(picture.into()));
            assert_eq!(src.as_deref(), Some(picture), "{kind:?}");
        }
        assert_eq!(
            src(Kind::Document, Location::File("a.pdf".into())),
            None,
            "its pages aren't rendered yet"
        );
    }
}
