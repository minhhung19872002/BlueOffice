// @vitest-environment happy-dom
import type { SlideShapeInfo } from '@blueoffice/platform';
import { OBJECT_COMMANDS, type RibbonTab } from '@blueoffice/ui';
import { describe, expect, it } from 'vitest';
import { slideObjectContexts, slideObjectTabs } from '../src/objectContexts';

// CORE-UI-008: BlueSlide's Equation and Object tabs.

const shape = (kind: SlideShapeInfo['kind'], equation?: boolean) => ({ kind, equation });
const t = (k: string) => k;
const item = (id: string, label: string) => ({ id, label, onSelect: () => {} });
const ids = (tab: RibbonTab | undefined) => tab?.groups.flatMap((g) => g.items.map((i) => i.id));

describe('slideObjectContexts', () => {
  it('follows the single selected shape', () => {
    expect(slideObjectContexts(undefined)).toEqual([]);
    expect(slideObjectContexts([shape('shape')])).toEqual([]);
    expect(slideObjectContexts([shape('shape', true)])).toEqual(['equation']);
    expect(slideObjectContexts([shape('object')])).toEqual(['object']);
    // Several shapes: no object tab.
    expect(slideObjectContexts([shape('object'), shape('shape', true)])).toEqual([]);
  });
});

describe('slideObjectTabs', () => {
  it('reuses the arrange / edit and object commands', () => {
    const [eq, obj] = slideObjectTabs(t, item, ['equation', 'object']);
    expect(eq?.context).toBe('equation');
    expect(ids(eq)).toEqual([
      'arrange.front',
      'arrange.back',
      'equation.edit',
      'edit.duplicate',
      'edit.delete',
    ]);
    expect(obj?.context).toBe('object');
    for (const id of ids(obj) ?? []) expect(OBJECT_COMMANDS).toContain(id);
  });
});
