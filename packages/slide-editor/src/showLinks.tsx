/**
 * Links of the show on the screens that follow it (audience window, presentation display,
 * online viewers), SLIDE-ACTION-001: text of a followed link in its followed colour, the
 * flash and the sound of an action. The screens never follow a link themselves.
 */
import type { EngineHost, SlideActionTrigger, SlideShowLink } from '@blueoffice/platform';
import { useEffect, useRef, useState } from 'react';
import styles from './actions.module.css';
import { hotAreas } from './actions';
import type { AudienceTools } from './audience';
import { playActionSound, type ShowCache } from './ShowStage';

/** An action that ran: the hot area `id` of `slide`; `n` counts them. */
export interface LinkHit {
  slide: number;
  id: string;
  on: SlideActionTrigger;
  n: number;
}

/** What the presenter tells about links. */
export interface ShowLinkState {
  /** Targets followed since the show started. */
  followed: string[];
  hit?: LinkHit;
}

export const NO_LINKS: ShowLinkState = { followed: [] };

/** The state after a link was followed. */
export function withFollowed(s: ShowLinkState, key: string): ShowLinkState {
  return s.followed.includes(key) ? s : { ...s, followed: [...s.followed, key] };
}

/** The state after the action `link` of `slide` ran; only one that shows or sounds counts. */
export function withHit(
  s: ShowLinkState,
  slide: number,
  areas: SlideShowLink[],
  link: SlideShowLink,
): ShowLinkState {
  if (!link.highlight && !link.sound) return s;
  const on = link.on ?? 'click';
  const area = hotAreas(areas).find((a) => a[on] === link);
  return area ? { ...s, hit: { slide, id: area.id, on, n: (s.hit?.n ?? 0) + 1 } } : s;
}

/** Tells the screen's own engine which links were followed; their slides are drawn again. */
export function useFollowedLinks(
  engine: EngineHost,
  cache: ShowCache,
  tools: AudienceTools | null,
) {
  const told = useRef<string[]>([]);
  const followed = tools?.links?.followed;
  useEffect(() => {
    if (!followed) return;
    const again = told.current.some((k) => !followed.includes(k));
    const fresh = followed.filter((k) => again || !told.current.includes(k));
    told.current = followed;
    if (!again && fresh.length === 0) return;
    void (async () => {
      // Fewer than before: the show started again.
      if (again) await engine.slideCommand({ cmd: 'actionResetFollowed' });
      for (const key of fresh) await engine.slideCommand({ cmd: 'actionFollowed', key });
      cache.stale();
    })().catch(() => {});
  }, [engine, cache, followed]);
}

/** Flash (over the slide shown) and sound of the last action. */
export function LinkEcho({
  engine,
  cache,
  tools,
  slide,
  scale,
}: {
  engine: EngineHost;
  cache: ShowCache;
  tools: AudienceTools | null;
  slide: number;
  /** Pixels per point. */
  scale: number;
}) {
  const hit = tools?.links?.hit;
  const silent = tools?.silent ?? false;
  const n = hit?.n ?? 0;
  // What ran before this screen opened stays unseen.
  const seen = useRef<number | null>(null);
  const [flash, setFlash] = useState<LinkHit | null>(null);
  useEffect(() => {
    if (!tools) return undefined;
    const before = seen.current;
    seen.current = n;
    if (before === null || before === n || !hit) return undefined;
    const area = hotAreas(cache.peek(hit.slide)?.links ?? []).find((a) => a.id === hit.id);
    const link = area?.[hit.on];
    if (!silent) playActionSound(engine, link?.sound);
    if (!link?.highlight) return undefined;
    const show = setTimeout(() => setFlash(hit), 0);
    const hide = setTimeout(() => setFlash(null), 220);
    return () => {
      clearTimeout(show);
      clearTimeout(hide);
    };
    // One run per action: `n` says there is a new one.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [n, tools === null]);
  if (!flash || flash.slide !== slide) return null;
  const area = hotAreas(cache.peek(slide)?.links ?? []).find((a) => a.id === flash.id);
  if (!area) return null;
  const [x, y, w, h] = area.rect.map((v) => v * scale);
  return (
    <div
      className={styles.flash}
      data-testid="audience-link-flash"
      style={{ position: 'absolute', left: x, top: y, width: w, height: h, pointerEvents: 'none' }}
    />
  );
}
