/**
 * Responsive ribbon layout: decides how far each group collapses so the row of
 * groups fits the available width. Pure (no DOM) so it can be unit-tested.
 *
 * Levels, applied progressively from the rightmost group leftwards:
 *  - `full`: icons + labels;
 *  - `compact`: labels hidden (icon-only buttons, label in the tooltip);
 *  - `collapsed`: the whole group becomes one dropdown button listing its commands.
 * When even every group collapsed does not fit, the trailing groups move into a
 * single "more" dropdown, so the ribbon never overflows horizontally.
 */

export type CollapseLevel = 'full' | 'compact' | 'collapsed';

/** Measured (or estimated) width in CSS px of one group at each level. */
export interface GroupWidths {
  full: number;
  compact: number;
  collapsed: number;
  /**
   * Goes compact before the groups without it, together with the others that have it, and
   * gets its labels back after them, together again.
   */
  compactFirst?: boolean;
  /** Folds into its dropdown before any other group loses a label. */
  collapseFirst?: boolean;
  /** Folded in any row narrower than this, whatever room there is. */
  collapseBelow?: number;
}

export interface RibbonLayoutPlan {
  levels: CollapseLevel[];
  /** Index of the first group shown in the overflow menu; `levels.length` when none. */
  overflowFrom: number;
}

const ORDER: CollapseLevel[] = ['full', 'compact', 'collapsed'];

function widthAt(w: GroupWidths, level: CollapseLevel): number {
  return w[level];
}

/**
 * Plans the collapse levels. `available` is the inner width of the panel and
 * `overflowButton` the width reserved for the "more" button when it is needed.
 * Each step only applies when it makes the group narrower.
 */
export function planRibbonLayout(
  groups: readonly GroupWidths[],
  available: number,
  overflowButton = 48,
  options: { overflowFirst?: boolean } = {},
): RibbonLayoutPlan {
  if (options.overflowFirst) {
    const plan = planOverflowFirst(groups, available, overflowButton);
    if (plan) return plan;
  }
  const levels: CollapseLevel[] = groups.map(() => 'full');
  const folded = (i: number) => available < (groups[i]?.collapseBelow ?? 0);
  for (const i of groups.keys()) if (folded(i)) levels[i] = 'collapsed';
  let total = groups.reduce((sum, g, i) => sum + widthAt(g, levels[i] ?? 'full'), 0);
  const fits = () => total <= available;

  // Step 0: secondary groups fold at once, right to left.
  for (let i = groups.length - 1; i >= 0 && !fits(); i--) {
    const g = groups[i];
    if (!g?.collapseFirst || levels[i] === 'collapsed' || g.collapsed >= g.full) continue;
    levels[i] = 'collapsed';
    total += g.collapsed - g.full;
  }

  const together = [...groups.keys()].filter((i) => {
    const g = groups[i];
    return g?.compactFirst && levels[i] === 'full' && g.compact < g.full;
  });
  const togetherGain = together.reduce(
    (sum, i) => sum + (groups[i]?.full ?? 0) - (groups[i]?.compact ?? 0),
    0,
  );
  if (!fits()) {
    for (const i of together) levels[i] = 'compact';
    total -= togetherGain;
  }

  // Steps 1 and 2: hide labels, then collapse into a dropdown, right to left.
  const rightToLeft = groups.map((_, i) => groups.length - 1 - i);
  const first = (i: number) => (groups[i]?.compactFirst ? 0 : 1);
  const compactOrder = [...rightToLeft].sort((a, b) => first(a) - first(b));
  for (const target of ORDER.slice(1)) {
    for (const i of target === 'compact' ? compactOrder : rightToLeft) {
      if (fits()) break;
      const g = groups[i];
      const from = levels[i];
      if (!g || !from || ORDER.indexOf(from) >= ORDER.indexOf(target)) continue;
      const before = widthAt(g, from);
      const after = widthAt(g, target);
      if (after < before) {
        levels[i] = target;
        total += after - before;
      }
    }
  }

  // A narrow group's step can leave room over: give it back, left to right, to groups
  // that went further than needed (labels back first), as the desktop apps keep the
  // leading groups whole.
  if (fits()) {
    for (const target of ['compact', 'full'] as const) {
      for (const i of target === 'full' ? [...compactOrder].reverse() : groups.keys()) {
        const g = groups[i];
        const from = levels[i];
        if (!g || !from || ORDER.indexOf(from) <= ORDER.indexOf(target)) continue;
        if (folded(i) || (g.collapseFirst && target === 'compact')) continue;
        if (g.compactFirst && target === 'full') continue;
        const grow = widthAt(g, target) - widthAt(g, from);
        if (total + grow <= available) {
          levels[i] = target;
          total += grow;
        }
      }
    }
  }

  // The groups that went compact together come back together, once nobody else waits.
  if (
    together.length > 0 &&
    total + togetherGain <= available &&
    levels.every((l, i) => l === (together.includes(i) ? 'compact' : 'full'))
  ) {
    for (const i of together) levels[i] = 'full';
    total += togetherGain;
  }

  // Step 3: move trailing groups into the overflow menu until the rest fits.
  let overflowFrom = groups.length;
  if (!fits()) {
    let shown = total;
    while (overflowFrom > 0 && shown + overflowButton > available) {
      overflowFrom -= 1;
      const g = groups[overflowFrom];
      const level = levels[overflowFrom];
      if (g && level) shown -= widthAt(g, level);
    }
  }
  return { levels, overflowFrom };
}

/**
 * The one-row ribbon of the online office apps: trailing groups move into the "more" menu
 * before any group folds into a dropdown, so the groups on the left keep their commands.
 * Labels still hide first (right to left). At most half the groups go to the menu; null
 * when that is not enough (the classic plan then applies).
 */
function planOverflowFirst(
  groups: readonly GroupWidths[],
  available: number,
  overflowButton: number,
): RibbonLayoutPlan | null {
  const n = groups.length;
  for (let k = 0; k <= Math.floor(n / 2); k += 1) {
    const shown = n - k;
    const room = k > 0 ? available - overflowButton : available;
    const levels: CollapseLevel[] = groups.map(() => 'full');
    let total = 0;
    for (let i = 0; i < shown; i += 1) total += groups[i]?.full ?? 0;
    for (let i = shown - 1; i >= 0 && total > room; i -= 1) {
      const g = groups[i];
      if (g && g.compact < g.full) {
        levels[i] = 'compact';
        total += g.compact - g.full;
      }
    }
    if (total <= room) return { levels, overflowFrom: shown };
  }
  return null;
}

/** Estimates widths not measured yet from the ones that are (first layout pass). */
export function estimateWidths(known: Partial<GroupWidths>): GroupWidths {
  const full = known.full ?? known.compact ?? 120;
  const compact = known.compact ?? Math.min(full, Math.max(40, full * 0.6));
  const collapsed = known.collapsed ?? Math.min(compact, 72);
  return { full, compact, collapsed };
}

/** True when two plans render identically (avoids layout ping-pong). */
export function samePlan(a: RibbonLayoutPlan, b: RibbonLayoutPlan): boolean {
  return (
    a.overflowFrom === b.overflowFrom &&
    a.levels.length === b.levels.length &&
    a.levels.every((l, i) => l === b.levels[i])
  );
}

/**
 * The name of a large button with a line break where its two lines come out most even
 * (`Table of⏎Contents`, `Side⏎to Side`); `arrow`: a menu arrow follows the second line. A sign
 * such as `&` stays on the first line. One word: unchanged.
 */
export function breakName(label: string, arrow = false): string {
  const words = label.trim().split(/\s+/);
  let best = label;
  let width = Infinity;
  for (let i = 1; i < words.length; i++) {
    if (!/[\p{L}\p{N}]/u.test(words[i] ?? '')) continue;
    const first = words.slice(0, i).join(' ');
    const second = words.slice(i).join(' ');
    const w = Math.max(first.length, second.length + (arrow ? 2 : 0));
    if (w < width) {
      width = w;
      best = `${first}\n${second}`;
    }
  }
  return best;
}
