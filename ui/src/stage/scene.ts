// What the stage makes of a scene: how it is drawn, which frame is up,
// and the small facts read off its resource.

import { convertFileSrc } from '@tauri-apps/api/core';
import type { Frame, LookDto, MediaReport, ResourceRef, Scene } from '../lib/types';

export type Report = (report: MediaReport) => void;

export type Drawn = 'picture' | 'video' | 'youtube' | 'text' | 'clock' | 'timer' | 'countdown' | 'none';

/** A URL the webview can load: asset URLs pass through, bare paths are converted. */
export function asset(src: string): string {
  if (src.startsWith('file://')) return convertFileSrc(decodeURI(src.slice('file://'.length)));
  if (src.startsWith('/') || /^[A-Za-z]:[\\/]/.test(src)) return convertFileSrc(src);
  return src;
}

const GENERIC_FONTS = new Set(['serif', 'sans-serif', 'monospace', 'cursive', 'system-ui', 'ui-monospace', 'ui-serif']);

/** The stage's typeface: the look's font, else the UI face. The monitors use it too, so their lines break alike.
 * A font given as a list (`Georgia, serif`) or a generic family is used as it is; a single name is quoted. */
export function textFont(look: LookDto | null | undefined): string {
  const font = look?.font?.trim();
  if (!font) return 'var(--ui)';
  const bare = font.includes(',') || GENERIC_FONTS.has(font);
  return `${bare ? font : `"${font}"`}, var(--ui)`;
}

/** What a clock scene counts (`now`, `up`, `down:300`, `until:630`), from its
 * `clock:` resource id; null for any other scene. */
export function clockSpec(scene: Scene): string | null {
  const [source, spec] = scene.resource.id.split(/:(.*)/s);
  return source === 'clock' && spec ? spec : null;
}

export function drawn(scene: Scene): Drawn {
  if (scene.media.type === 'failed') return 'none';
  const spec = clockSpec(scene);
  if (spec) return spec === 'now' ? 'clock' : spec === 'up' ? 'timer' : 'countdown';
  const kind = scene.resource.kind;
  if (kind === 'text') return 'text';
  if (kind === 'clock' || kind === 'timer' || kind === 'countdown') return kind as Drawn;
  if (kind === 'video') return youtubeId(scene) ? 'youtube' : scene.src ? 'video' : 'none';
  if (kind === 'audio') return 'none';
  if (scene.src) return 'picture';
  return frame(scene)?.text != null ? 'text' : 'none';
}

export function frame(scene: Scene): Frame | undefined {
  const at = scene.media.type === 'frames' ? scene.media.frame : 0;
  return scene.frames[at];
}

/** "Juan 3:16 · RVG" for a Bible passage; a hymn's stanza has none. */
export function reference(scene: Scene): string | null {
  const title = scene.resource.title;
  const verse = frame(scene)?.label.replace(/[a-z]+$/, '');
  const chapter = title.lastIndexOf(':');
  const at = verse && chapter > 0 && scene.frames.length > 1 ? `${title.slice(0, chapter)}:${verse}` : title;
  return cited(scene.resource, at);
}

/** `at` with its translation, when `resource` is a Bible passage. */
function cited(resource: ResourceRef, at: string): string | null {
  const [source] = resource.id.split(':', 1);
  return source.startsWith('bible-') ? `${at} · ${source.slice('bible-'.length).toUpperCase()}` : null;
}

/** How snapshot.rs sends a layout's second text: its words, in its `src`. */
const WORDS = 'data:text/plain;charset=utf-8,';

export type Second = { text: string; reference: string | null } | { picture: string };

/** What a layout's second is drawn from: its words, or its picture. One with neither, such as
 * a document not rendered yet, is named. */
export function drawnSecond(second: ResourceRef): Second {
  const { src, kind, title } = second;
  if (src?.startsWith(WORDS))
    return { text: decodeURIComponent(src.slice(WORDS.length)), reference: cited(second, title) };
  if (src && kind !== 'video' && kind !== 'audio') return { picture: src };
  return { text: title, reference: null };
}

/** The video id of a YouTube scene, from its `youtube:<id>` resource or its link. */
export function youtubeId(scene: Scene): string | null {
  const [source, key] = scene.resource.id.split(/:(.*)/s);
  if (source === 'youtube' && key) return key;
  if (!scene.src) return null;
  try {
    const url = new URL(scene.src);
    const host = url.hostname.replace(/^(www|m|music)\./, '');
    if (host === 'youtu.be') return url.pathname.slice(1) || null;
    if (host !== 'youtube.com' && host !== 'youtube-nocookie.com') return null;
    const path = url.pathname.match(/^\/(embed|shorts|live)\/([^/]+)/);
    return path ? path[2] : url.searchParams.get('v');
  } catch {
    return null;
  }
}

/** `m:ss`, or `h:mm:ss` past an hour. */
export function length(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = String(total % 60).padStart(2, '0');
  return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${s}` : `${m}:${s}`;
}
