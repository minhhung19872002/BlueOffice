import type { PageDisplayList } from '@blueoffice/platform';

type RuleMark = NonNullable<PageDisplayList['rules']>[number];

const NS = 'http://www.w3.org/2000/svg';
const SIZE = 6;

/** Labels of the marks: rules at the same place stand side by side, in document order. */
export function placeRuleMarks(
  rules: RuleMark[],
): { x: number; y: number; w: number; r: RuleMark }[] {
  const out: { x: number; y: number; w: number; r: RuleMark }[] = [];
  for (const r of rules) {
    const w = r.kind.length * SIZE * 0.66 + 4;
    const y = r.y - 2;
    const before = out.filter((m) => Math.abs(m.y - y) < SIZE && m.x + m.w > r.x);
    const x = Math.max(r.x, ...before.map((m) => m.x + m.w + 1));
    out.push({ x, y, w, r });
  }
  return out;
}

/**
 * Marks merge rules that show nothing in the text (SKIPIF, NEXT, SET, ASK; DOC-MERGE-001): a
 * caret-high line where the rule is and its name above it. Never printed.
 */
export function drawRuleMarks(svg: SVGSVGElement, rules: RuleMark[]): void {
  for (const { x, y, w, r } of placeRuleMarks(rules)) {
    const g = document.createElementNS(NS, 'g');
    g.setAttribute('class', 'bo-merge-rule');
    g.dataset.kind = r.kind;
    const add = (tag: string, attrs: Record<string, number>) => {
      const el = document.createElementNS(NS, tag);
      for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, String(v));
      g.appendChild(el);
      return el;
    };
    add('rect', { x: r.x - 0.4, y: r.y, width: 0.8, height: r.h });
    add('rect', { x, y: y - SIZE - 1, width: w, height: SIZE + 2, rx: 1.5 });
    add('text', { x: x + 2, y: y - 0.7, 'font-size': SIZE }).textContent = r.kind;
    svg.appendChild(g);
  }
}
