import { describe, expect, it } from 'vitest';
import { placeRuleMarks } from '../src/ruleMarks';

describe('marks of merge rules', () => {
  it('stand side by side at the same place', () => {
    const r = (kind: string, x: number, y = 100) => ({ x, y, h: 12, p: 0, o: 0, kind, code: kind });
    const [a, b, c] = placeRuleMarks([r('SKIPIF', 72), r('SET', 72), r('NEXT', 72, 140)]);
    expect(a?.x).toBe(72);
    expect(b?.x).toBeGreaterThanOrEqual((a?.x ?? 0) + (a?.w ?? 0));
    expect(c?.x).toBe(72);
  });
});
