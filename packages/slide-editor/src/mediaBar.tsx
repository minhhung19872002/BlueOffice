import type { EngineHost, SlideMediaInfo } from '@blueoffice/platform';
import { ChevronLeft, ChevronRight, Pause, Play, Volume2, VolumeX } from 'lucide-react';
import { useCallback, useEffect, useRef, useState } from 'react';
import { useTranslation } from '@blueoffice/i18n';
import styles from './mediaBar.module.css';
import { useClipUrl } from './mediaClip';
import { formatClock, MediaController, trimEnd } from './mediaControl';
import { DEFAULT_PLAYBACK } from './showMedia';

/** One step of the back and forward buttons, ms. */
export const MEDIA_STEP_MS = 250;

/** Keys of the bar's controls: they do not move or delete the clip. */
const OWN_KEYS = new Set(
  'ArrowLeft ArrowRight ArrowUp ArrowDown Home End PageUp PageDown Delete Backspace Enter'
    .split(' ')
    .concat(' '),
);

/** Where the player of the selected clip stands; read when a bookmark is added. */
export class MediaPosition {
  private clip: number | null = null;
  private ms = 0;
  set(clip: number, ms: number): void {
    this.clip = clip;
    this.ms = ms;
  }
  /** Position of `clip` in its file, ms; `start` before it was played. */
  of(clip: number, start: number): number {
    return this.clip === clip ? Math.round(this.ms) : start;
  }
}

const BAR_HEIGHT = 32;

/** Where the bar stands (CSS px): under the clip; above a small one at the foot of the slide,
 * clear of its rotation handle; over the foot of a large one. */
export function barPlace(
  [x, y, w, h]: [number, number, number, number],
  width: number,
  slide?: { width: number; height: number },
): { left: number; top: number } {
  const left = x + w / 2 - width / 2;
  const below = y + h + 4;
  if (!slide) return { left: Math.max(0, left), top: below };
  const above = y - 34 - BAR_HEIGHT;
  const last = slide.height - BAR_HEIGHT - 2;
  return {
    left: Math.max(0, Math.min(left, slide.width - width)),
    top: below <= last ? below : h < 3 * BAR_HEIGHT && above >= 0 ? above : last,
  };
}

/** What the player under a clip shares with the Playback tab. */
export interface MediaPlayerLink {
  position: MediaPosition;
  /** The bookmark chosen on the time line. */
  mark: { clip: number; name: string } | null;
  onMark: (mark: { clip: number; name: string } | null) => void;
  onMute: (clip: number, mute: boolean) => void;
}

export interface MediaPlayerProps {
  engine: EngineHost;
  clip: SlideMediaInfo;
  /** CSS px per point. */
  scale: number;
  /** Size of the slide, CSS px: the bar never leaves it. */
  slide?: { width: number; height: number };
  playing: boolean;
  onPlay: (id: number | null) => void;
  onFail: () => void;
  link: MediaPlayerLink;
}

/**
 * Normal view: a clip played in its frame with its own options (trim, fades, volume), and the
 * bar under it: play, time line with the bookmarks as dots, a step back and forward, mute.
 */
export function MediaPlayer({
  engine,
  clip,
  scale,
  slide,
  playing,
  onPlay,
  onFail,
  link,
}: MediaPlayerProps) {
  const { t } = useTranslation();
  const pb = clip.playback ?? DEFAULT_PLAYBACK;
  const url = useClipUrl(engine, clip, true);
  const el = useRef<HTMLVideoElement & HTMLAudioElement>(null);
  const ctrl = useRef<MediaController | null>(null);
  const [dur, setDur] = useState(NaN);
  const [pos, setPos] = useState(pb.trimStartMs);
  const { position, onMark } = link;
  const known = Number.isFinite(dur);
  const from = pb.trimStartMs;
  const end = known ? trimEnd(pb, dur) : from;
  const at = Math.min(Math.max(pos, from), Math.max(end, from));

  const opts = useRef(pb);
  const done = useRef(onPlay);
  useEffect(() => {
    opts.current = pb;
    done.current = onPlay;
    ctrl.current?.update(pb);
  });
  const moved = useCallback(
    (ms: number) => {
      setPos(ms);
      position.set(clip.id, ms);
    },
    [clip.id, position],
  );
  useEffect(() => {
    const m = el.current;
    if (!m || !url) return;
    const c = new MediaController(m, opts.current, {
      onPlaying: (p) => {
        if (!p) done.current(null);
      },
    });
    ctrl.current = c;
    return () => {
      ctrl.current = null;
      m.pause();
      c.dispose();
    };
  }, [url]);
  useEffect(() => {
    const c = ctrl.current;
    if (!c || !known) return;
    if (!playing) {
      if (c.isPlaying) c.pause();
      return;
    }
    c.resume();
    const timer = setInterval(() => moved((el.current?.currentTime ?? 0) * 1000), 100);
    return () => clearInterval(timer);
  }, [playing, known, moved]);

  const seek = (ms: number) => {
    const to = Math.min(Math.max(ms, from), end);
    if (el.current) el.current.currentTime = to / 1000;
    moved(to);
    onMark(null);
  };
  const [x, y, w, h] = clip.rect;
  const media = {
    ref: el,
    src: url ?? undefined,
    preload: 'auto' as const,
    'data-testid': playing ? `media-${clip.kind}` : 'media-paused',
    'data-ready': known,
    'data-playable': true,
    onLoadedMetadata: () => setDur((el.current?.duration ?? NaN) * 1000),
    onError: onFail,
  };
  const width = Math.max(260, clip.kind === 'video' ? w * scale : 0);
  const quiet = (e: { stopPropagation: () => void }) => e.stopPropagation();
  const muted = pb.mute || pb.volume === 0;
  const marks = known ? pb.bookmarks.filter((b) => b.timeMs >= from && b.timeMs <= end) : [];
  const label = (text: string) => ({ 'aria-label': text, title: text });
  return (
    <>
      {clip.kind === 'video' ? (
        <video
          {...media}
          className={styles.video}
          // The picture of the clip until it has been played or moved.
          style={{
            left: x * scale,
            top: y * scale,
            width: w * scale,
            height: h * scale,
            opacity: known && (playing || at > from) ? 1 : 0,
          }}
          playsInline
        />
      ) : (
        <audio {...media} />
      )}
      <div
        className={styles.bar}
        role="group"
        aria-label={t('slideMedia.bar')}
        data-testid="media-bar"
        style={{
          ...barPlace([x * scale, y * scale, w * scale, h * scale], width, slide),
          width,
        }}
        onMouseDown={quiet}
        onPointerDown={quiet}
        onDoubleClick={quiet}
        onClick={quiet}
        onKeyDown={(e) => {
          if (OWN_KEYS.has(e.key)) e.stopPropagation();
        }}
      >
        <button
          type="button"
          data-testid={`media-play-${clip.id}`}
          aria-pressed={playing}
          {...label(t(playing ? 'slideMedia.pause' : 'slideMedia.play'))}
          onClick={() => {
            onMark(null);
            onPlay(playing ? null : clip.id);
          }}
        >
          {playing ? <Pause size={14} /> : <Play size={14} />}
        </button>
        <div className={styles.line}>
          <input
            type="range"
            data-testid="media-bar-position"
            aria-label={t('slideMedia.position')}
            aria-valuetext={formatClock(at - from)}
            min={from}
            max={Math.max(end, from)}
            step={10}
            value={at}
            disabled={!known}
            onChange={(e) => seek(Number(e.target.value))}
          />
          {marks.map((b) => (
            <button
              key={b.name}
              type="button"
              className={styles.mark}
              data-testid="media-bar-bookmark"
              aria-pressed={link.mark?.clip === clip.id && link.mark.name === b.name}
              {...label(`${b.name} ${formatClock(b.timeMs - from)}`)}
              style={{ left: `${((b.timeMs - from) / Math.max(1, end - from)) * 100}%` }}
              onClick={() => {
                seek(b.timeMs);
                onMark({ clip: clip.id, name: b.name });
              }}
            />
          ))}
        </div>
        <button
          type="button"
          data-testid="media-bar-back"
          disabled={!known}
          {...label(t('slideMedia.stepBack'))}
          onClick={() => seek(at - MEDIA_STEP_MS)}
        >
          <ChevronLeft size={14} />
        </button>
        <button
          type="button"
          data-testid="media-bar-forward"
          disabled={!known}
          {...label(t('slideMedia.stepForward'))}
          onClick={() => seek(at + MEDIA_STEP_MS)}
        >
          <ChevronRight size={14} />
        </button>
        <span className={styles.clock} data-testid="media-bar-clock">
          {formatClock(at - from)}
        </span>
        <button
          type="button"
          data-testid="media-bar-mute"
          aria-pressed={pb.mute}
          {...label(t('slideMedia.mute'))}
          onClick={() => link.onMute(clip.id, !pb.mute)}
        >
          {muted ? <VolumeX size={14} /> : <Volume2 size={14} />}
        </button>
      </div>
    </>
  );
}
