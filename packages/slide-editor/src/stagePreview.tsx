/**
 * Preview of transitions and animations on the slide itself (Transitions / Animations › Preview,
 * and AutoPreview after an effect was picked): the player of the slide show, over the editor.
 */
import type { EngineHost, SlideShowInfo } from '@blueoffice/platform';
import type { GlyphStore, ImageStore } from '@blueoffice/canvas-host';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { ShowPos } from './player';
import { ShowCache, ShowStage } from './ShowStage';
import styles from './SlideEditor.module.css';

export interface PreviewRequest {
  slide: number;
  /** Tells two requests apart. */
  run: number;
  /** `slide`: its transition and every effect; `effects`: the effects; a number: that click. */
  what: 'slide' | 'effects' | 'transition' | number;
}

/** How long the end of the preview stays on the slide. */
const HOLD_MS = 500;

/** Where a preview starts, once it is known what the slide plays. */
export function firstPosition(
  { slide, what }: Pick<PreviewRequest, 'slide' | 'what'>,
  show: Pick<SlideShowInfo, 'animations'>,
): ShowPos {
  if (typeof what === 'number' && what > 0) return { slide, click: what, enter: 'click' };
  if (what === 'effects' && !show.animations.some((a) => a.click === 0))
    return { slide, click: 1, enter: 'click' };
  return { slide, click: 0, enter: 'transition' };
}

/** The last click a preview plays. */
export function lastClick(what: PreviewRequest['what'], clicks: number): number {
  if (typeof what === 'number') return what;
  return what === 'transition' ? 0 : clicks;
}

const AUTO = 'bo.slide.autoPreview';

/** Effects are played as soon as they are picked (AutoPreview). */
export function autoPreview(): boolean {
  try {
    return localStorage.getItem(AUTO) !== '0';
  } catch {
    return true;
  }
}

export function setAutoPreview(on: boolean): void {
  try {
    localStorage.setItem(AUTO, on ? '1' : '0');
  } catch {
    // Private windows: for this command only.
  }
}

export interface StagePreviewProps {
  engine: EngineHost;
  glyphs: GlyphStore;
  images: ImageStore;
  request: PreviewRequest;
  slide: { width: number; height: number };
  width: number;
  label: string;
  onEnd: () => void;
}

export function StagePreview({
  engine,
  glyphs,
  images,
  request,
  slide,
  width,
  label,
  onEnd,
}: StagePreviewProps) {
  const cache = useMemo(
    () => new ShowCache(engine, `preview:${request.run}`),
    [engine, request.run],
  );
  const [pos, setPos] = useState<ShowPos | null>(null);
  const end = useRef(onEnd);
  useEffect(() => {
    end.current = onEnd;
  });
  const hold = useRef<ReturnType<typeof setTimeout> | null>(null);
  useEffect(() => {
    let live = true;
    void cache.get(request.slide).then((show) => {
      if (!live) return;
      const first = show && firstPosition(request, show);
      if (!first || (first.click > 0 && first.click > show.clicks)) end.current();
      else setPos(first);
    });
    return () => {
      live = false;
      if (hold.current) clearTimeout(hold.current);
    };
  }, [cache, request]);
  // Any press or key goes on editing.
  useEffect(() => {
    const stop = () => end.current();
    window.addEventListener('pointerdown', stop, true);
    window.addEventListener('keydown', stop, true);
    return () => {
      window.removeEventListener('pointerdown', stop, true);
      window.removeEventListener('keydown', stop, true);
    };
  }, []);
  const { what } = request;
  const onIdle = useCallback(
    (show: SlideShowInfo) => {
      setPos((p) => {
        if (!p || p.slide !== show.slide) return p;
        if (p.click < lastClick(what, show.clicks))
          return { ...p, click: p.click + 1, enter: 'click' };
        if (!hold.current) hold.current = setTimeout(() => end.current(), HOLD_MS);
        return p;
      });
    },
    [what],
  );
  if (!pos) return null;
  return (
    <div className={styles.stagePreview} data-testid="stage-preview">
      <ShowStage
        engine={engine}
        glyphs={glyphs}
        images={images}
        cache={cache}
        pos={pos}
        from={pos.enter === 'transition' && pos.slide > 0 ? pos.slide - 1 : null}
        slide={slide}
        width={width}
        media={false}
        onIdle={onIdle}
        label={label}
      />
    </div>
  );
}
