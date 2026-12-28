/**
 * Keys of the running show beyond moving on and back (`showAction`): its menu, the list of its
 * keys, all slides, ink, captions, and the clip on the slide.
 */
import type { MediaController } from './mediaControl';

export type ShowKey =
  'menu' | 'help' | 'grid' | 'ink' | 'pointer' | 'captions' | { media: ShowMediaKey };

export type ShowMediaKey =
  | 'toggle'
  | 'stop'
  | 'nextMark'
  | 'prevMark'
  | 'louder'
  | 'quieter'
  | 'mute'
  | 'forward'
  | 'back'
  | 'stepForward'
  | 'stepBack';

type Key = Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'altKey' | 'shiftKey'> &
  Partial<Pick<KeyboardEvent, 'code'>>;

const ALT: Record<string, ShowMediaKey> = {
  p: 'toggle',
  q: 'stop',
  End: 'nextMark',
  Home: 'prevMark',
  ArrowUp: 'louder',
  ArrowDown: 'quieter',
  u: 'mute',
};
const ALT_SHIFT: Record<string, ShowMediaKey> = {
  PageDown: 'forward',
  PageUp: 'back',
  ArrowRight: 'stepForward',
  ArrowLeft: 'stepBack',
};

/** What `e` asks of the show; null: nothing of these. */
export function showKey(e: Key): ShowKey | null {
  const mod = e.ctrlKey || e.metaKey;
  // With Alt some layouts type another letter: the key itself counts.
  const letter = /^Key([A-Z])$/.exec(e.code ?? '')?.[1]?.toLowerCase();
  const k =
    e.key.length === 1 ? ((mod || e.altKey) && letter ? letter : e.key.toLowerCase()) : e.key;
  if (e.altKey) {
    if (mod) return null;
    const media = (e.shiftKey ? ALT_SHIFT : ALT)[k];
    return media ? { media } : null;
  }
  if (e.key === 'ContextMenu' || (e.key === 'F10' && e.shiftKey && !mod)) return 'menu';
  if (mod) {
    if (e.shiftKey) return null;
    if (k === 's') return 'grid';
    if (k === 'm') return 'ink';
    return k === ' ' ? { media: 'toggle' } : null;
  }
  if (k === 'F1') return 'help';
  if (k === 'j') return 'captions';
  return k === 'a' || k === '=' ? 'pointer' : null;
}

/** The clips of the slide shown. */
const clips = new Set<MediaController>();

export function registerShowClip(c: MediaController): () => void {
  clips.add(c);
  return () => clips.delete(c);
}

const SKIP_MS = 3000;
const STEP_MS = 250;

/** Runs a clip key on what plays, else on the first clip of the slide. */
export function runShowMediaKey(k: ShowMediaKey): boolean {
  const all = [...clips];
  const c = all.find((x) => x.isPlaying) ?? all[0];
  if (!c) return false;
  const step = (ms: number) => {
    c.pause();
    c.seekBy(ms);
  };
  const act: Record<ShowMediaKey, () => void> = {
    toggle: () => c.toggle(),
    stop: () => c.stop(),
    nextMark: () => c.toBookmark(1),
    prevMark: () => c.toBookmark(-1),
    louder: () => c.louder(0.1),
    quieter: () => c.louder(-0.1),
    mute: () => c.toggleMute(),
    forward: () => c.seekBy(SKIP_MS),
    back: () => c.seekBy(-SKIP_MS),
    stepForward: () => step(STEP_MS),
    stepBack: () => step(-STEP_MS),
  };
  act[k]();
  return true;
}
