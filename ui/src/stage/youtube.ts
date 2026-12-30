// The stage's end of YouTube's player, which runs on a page of its own that
// Rust serves (crates/app/src/youtube.html): commands go to it, and how the
// player is comes back, as messages checked for who sent them.

export const State = { ended: 0, playing: 1, paused: 2, buffering: 3 } as const;

export interface YouTube {
  /** How the player is, as its page last said. */
  how: { state: number; seconds: number; duration: number };
  send(command: 'playVideo' | 'pauseVideo' | 'seekTo' | 'setVolume', ...args: number[]): void;
  close(): void;
}

type Message = { type: 'loaded' } | { type: 'failed'; reason: string } | ({ type: 'ready' | 'state' | 'time' } & YouTube['how']);

const ANSWER_MS = 10_000;

/** Whether `src` is the page Rust serves YouTube's player on. */
export const isPlayerPage = (src?: string | null) => /^http:\/\/127\.0\.0\.1:\d+\/yt\//.test(src ?? '');

/** Opens the player page `src` in `frame`. `heard` is told it is ready, and each new state. Neither is called after `failed`. */
export function openYouTube(
  frame: HTMLIFrameElement,
  src: string,
  heard: (yt: YouTube, what: 'ready' | 'state') => void,
  failed: (reason: string) => void,
): YouTube {
  const page = new URL(src).origin;
  const fail = (reason: string) => {
    yt.close();
    failed(reason);
  };
  const hear = (e: MessageEvent<Message>) => {
    if (e.source !== frame.contentWindow || e.origin !== page) return;
    clearTimeout(timer);
    const said = e.data;
    if (said.type === 'failed') return fail(said.reason);
    if (said.type === 'loaded') return;
    yt.how = said;
    if (said.type !== 'time') heard(yt, said.type);
  };
  const yt: YouTube = {
    how: { state: -1, seconds: 0, duration: 0 },
    send: (command, ...args) => frame.contentWindow?.postMessage({ command, args }, page),
    close() {
      clearTimeout(timer);
      window.removeEventListener('message', hear);
    },
  };
  const timer = setTimeout(() => fail('YouTube did not answer'), ANSWER_MS);
  window.addEventListener('message', hear);
  frame.src = `${src}#${location.origin}`;
  return yt;
}
