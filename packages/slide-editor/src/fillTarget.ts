/**
 * Where an inserted object goes: an empty placeholder that takes its kind (ECMA-376 Part 1,
 * §19.7.10 ST_PlaceholderType), as the reference app does it; without one it lies free.
 */
import type { SlideEditResult } from '@blueoffice/platform';

export type InsertKind = 'picture' | 'media' | 'model' | 'chart' | 'table' | 'diagram';

/** Placeholder types that take each kind of object, besides the content placeholder `obj`. */
const TAKES: Record<InsertKind, readonly string[]> = {
  picture: ['obj', 'pic', 'clipArt'],
  media: ['obj', 'media'],
  model: ['obj'],
  chart: ['obj', 'chart'],
  table: ['obj', 'tbl'],
  diagram: ['obj', 'dgm'],
};

/** Shape id of the empty placeholder for a new object: the selected one, else the first. */
export function fillTarget(state: SlideEditResult | null, kind: InsertKind): number | undefined {
  if (!state || state.masterView || state.pageMaster) return undefined;
  const ids = (state.placeholderShapes ?? []).filter((_, i) =>
    TAKES[kind].includes(state.placeholderKinds?.[i] ?? ''),
  );
  return ids.find((id) => state.selection.some((s) => s.id === id)) ?? ids[0];
}
