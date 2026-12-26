/**
 * Links in the editor (SLIDE-ACTION-001): the link lines of the context menus and "Open
 * link", which follows a link of the selection without starting the show. The same policy
 * as in the show: jumps go to the slide, web and mail addresses are asked about first,
 * programs, macros and files are never opened.
 */
import type { SlideActionInfo, SlideActionOut } from '@blueoffice/platform';
import { SLIDE_MENUS, type SlideMenuContext } from '@blueoffice/ui';
import { actionPolicy, type ActionPolicy } from './actions';

/** What "Open link" does. */
export type LinkOpening =
  { kind: 'goTo'; slide: number } | Exclude<ActionPolicy, { kind: 'internal' }>;

/** The click link of the selection, if it has one (a sound or highlight alone is none). */
export function linkOf(info: SlideActionInfo | null | undefined): SlideActionOut | null {
  const c = info?.click;
  return c && !c.locked && c.target.kind !== 'none' ? c : null;
}

/** Where a link leads from slide `current` of `count`; null: nowhere outside a show. */
export function openLink(link: SlideActionOut, current: number, count: number): LinkOpening | null {
  const policy = actionPolicy({ action: link.target, safety: link.safety });
  if (policy.kind !== 'internal') return policy;
  const to = {
    slide: link.target.kind === 'slide' ? link.target.slide : -1,
    first: 0,
    last: count - 1,
    next: current + 1,
    prev: current - 1,
  }[link.target.kind as string];
  return to !== undefined && to >= 0 && to < count ? { kind: 'goTo', slide: to } : null;
}

/** The commands of a context menu: opening and removing a link only where there is one. */
export function slideMenuSpec(
  context: SlideMenuContext,
  info: SlideActionInfo | null | undefined,
  current: number,
  count: number,
): readonly string[] {
  const link = linkOf(info);
  const opens = !!link && openLink(link, current, count) !== null;
  return SLIDE_MENUS[context].filter(
    (id) => (id !== 'link.remove' || link) && (id !== 'link.open' || opens),
  );
}
