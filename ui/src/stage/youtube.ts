// Loads YouTube's IFrame Player API once, when a YouTube scene first needs it.

export interface YTPlayer {
  playVideo(): void;
  pauseVideo(): void;
  seekTo(seconds: number, allowSeekAhead: boolean): void;
  getCurrentTime(): number;
  getDuration(): number;
  getPlayerState(): number;
  setVolume(volume: number): void;
  destroy(): void;
}

interface YTEvent {
  target: YTPlayer;
  data: number;
}

interface YT {
  Player: new (
    host: HTMLElement,
    options: {
      videoId: string;
      width: string;
      height: string;
      playerVars: Record<string, number | string>;
      events: {
        onReady: (e: YTEvent) => void;
        onStateChange: (e: YTEvent) => void;
        onError: (e: YTEvent) => void;
      };
    },
  ) => YTPlayer;
}

declare global {
  interface Window {
    YT?: YT;
    onYouTubeIframeAPIReady?: () => void;
  }
}

export const State = { ended: 0, playing: 1, paused: 2, buffering: 3 } as const;

const ANSWER_MS = 10_000;
let loading: Promise<YT> | null = null;

export function loadYouTube(): Promise<YT> {
  if (window.YT?.Player) return Promise.resolve(window.YT);
  loading ??= new Promise<YT>((resolve, reject) => {
    if (!navigator.onLine) throw new Error('offline');
    const timer = setTimeout(() => reject(new Error('YouTube did not answer')), ANSWER_MS);
    window.onYouTubeIframeAPIReady = () => {
      clearTimeout(timer);
      resolve(window.YT!);
    };
    const script = document.createElement('script');
    script.src = 'https://www.youtube.com/iframe_api';
    script.onerror = () => {
      clearTimeout(timer);
      script.remove();
      reject(new Error('YouTube could not be reached'));
    };
    document.head.append(script);
  }).catch((e: unknown) => {
    loading = null;
    throw e;
  });
  return loading;
}
