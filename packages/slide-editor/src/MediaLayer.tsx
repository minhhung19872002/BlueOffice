import type { EngineHost, SlideMediaInfo } from '@blueoffice/platform';
import { Pause, Play } from 'lucide-react';
import { useRef, useState } from 'react';
import { MediaPlayer, type MediaPlayerLink } from './mediaBar';
import { canPlay, useClipUrl } from './mediaClip';
import styles from './SlideEditor.module.css';

export { canPlay, useClipUrl };

export interface MediaClipProps {
  engine: EngineHost;
  clip: SlideMediaInfo;
  /** CSS px per point. */
  scale: number;
  autoPlay?: boolean;
  labels?: { play: string; unsupported: string };
}

/**
 * A playable clip over its poster frame: a `<video>` in the picture frame or
 * an `<audio>` bar under the icon. The poster drawn by the engine stays visible
 * until the clip has data, and when the platform cannot decode it.
 */
export function MediaClip({ engine, clip, scale, autoPlay = false, labels }: MediaClipProps) {
  const playable = !!clip.part && canPlay(clip.mime, clip.kind);
  const url = useClipUrl(engine, clip, playable);
  const [ready, setReady] = useState(false);
  const [failed, setFailed] = useState(false);
  const [x, y, w, h] = clip.rect;
  const stop = (e: { stopPropagation: () => void }) => e.stopPropagation();
  const common = {
    'data-testid': `media-${clip.kind}`,
    'data-ready': ready,
    'data-playable': playable && !failed,
    title: playable ? clip.name : labels?.unsupported,
    onClick: stop,
    onMouseDown: stop,
    onPointerDown: stop,
    onContextMenu: stop,
  };
  if (!playable || failed) {
    // Poster only: a marker says the clip cannot be played here.
    return (
      <div
        className={styles.mediaUnsupported}
        style={{ left: x * scale, top: (y + h) * scale - 22 }}
        {...common}
      >
        {labels?.unsupported}
      </div>
    );
  }
  if (clip.kind === 'video') {
    return (
      <video
        className={styles.mediaVideo}
        style={{
          left: x * scale,
          top: y * scale,
          width: w * scale,
          height: h * scale,
          opacity: ready ? 1 : 0,
        }}
        src={url ?? undefined}
        controls
        autoPlay={autoPlay}
        playsInline
        preload="auto"
        onLoadedData={() => setReady(true)}
        onError={() => setFailed(true)}
        {...common}
      />
    );
  }
  return (
    <audio
      className={styles.mediaAudio}
      style={{ left: Math.max(0, x * scale - 100), top: (y + h) * scale + 4 }}
      src={url ?? undefined}
      controls
      autoPlay={autoPlay}
      preload="metadata"
      onLoadedMetadata={() => setReady(true)}
      onError={() => setFailed(true)}
      {...common}
    />
  );
}

export interface MediaButtonsProps {
  engine: EngineHost;
  media: SlideMediaInfo[];
  scale: number;
  labels: { play: string; stop: string; unsupported: string };
  /** The clip playing (Playback › Play starts it too). */
  playing: number | null;
  onPlay: (id: number | null) => void;
  /** The selected clip has its player under it; without a link every clip has only a button. */
  link?: MediaPlayerLink;
  selected?: number | null;
  /** Size of the slide, CSS px. */
  slide?: { width: number; height: number };
}

/**
 * Normal view: a play button on each clip of the slide; the selected one and the one playing
 * have the player under them instead.
 */
export function MediaButtons({
  engine,
  media,
  scale,
  labels,
  playing,
  onPlay,
  link,
  selected = null,
  slide,
}: MediaButtonsProps) {
  const [failed, setFailed] = useState<number[]>([]);
  const ref = useRef<HTMLDivElement>(null);
  // A clip that left the slide stops.
  const active = media.some((m) => m.id === playing) ? playing : null;
  return (
    <div ref={ref} className={styles.mediaButtons}>
      {media.map((m) => {
        const [x, y, , h] = m.rect;
        const on = active === m.id;
        const plays = !!m.part && canPlay(m.mime, m.kind) && !failed.includes(m.id);
        if (link && plays && (on || selected === m.id)) {
          return (
            <div key={m.id}>
              <MediaPlayer
                // Another file in the frame starts anew.
                key={m.part}
                engine={engine}
                clip={m}
                scale={scale}
                slide={slide}
                playing={on}
                onPlay={onPlay}
                onFail={() => setFailed((f) => [...f, m.id])}
                link={link}
              />
            </div>
          );
        }
        return (
          <div key={m.id}>
            {on && <MediaClip engine={engine} clip={m} scale={scale} autoPlay labels={labels} />}
            <button
              type="button"
              className={styles.mediaButton}
              style={{ left: x * scale + 4, top: (y + h) * scale - 30 }}
              data-testid={`media-play-${m.id}`}
              aria-pressed={on}
              aria-label={on ? labels.stop : labels.play}
              title={on ? labels.stop : labels.play}
              onMouseDown={(e) => e.stopPropagation()}
              onPointerDown={(e) => e.stopPropagation()}
              onClick={(e) => {
                e.stopPropagation();
                onPlay(on ? null : m.id);
              }}
            >
              {on ? <Pause size={14} /> : <Play size={14} />}
            </button>
          </div>
        );
      })}
    </div>
  );
}
