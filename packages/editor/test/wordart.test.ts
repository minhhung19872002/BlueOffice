import { describe, expect, it } from 'vitest';
import type { EditCommand, EditResult } from '@blueoffice/platform';
import { insertDocWordArt, WORD_ART_STYLES } from '../src/WordArtMenu';

const drawing = {
  para: 0,
  at: 4,
  page: 0,
  x: 85,
  y: 56,
  w: 324,
  h: 64,
  textBox: true,
  anchored: true,
};

function fakeTarget(fail?: string) {
  const sent: EditCommand[] = [];
  return {
    sent,
    run(cmd: EditCommand): Promise<EditResult | null> {
      sent.push(cmd);
      const r = { count: 7 } as unknown as EditResult;
      if (cmd.cmd === 'insertShape') {
        return Promise.resolve((fail ? { error: fail } : { drawing }) as unknown as EditResult);
      }
      return Promise.resolve(r);
    },
  };
}

describe('WORD_ART_STYLES', () => {
  it('are fifteen different looks', () => {
    expect(new Set(WORD_ART_STYLES.map((s) => s.id)).size).toBe(15);
    expect(new Set(WORD_ART_STYLES.map((s) => s.color + JSON.stringify(s.patch))).size).toBe(15);
  });
});

describe('insertDocWordArt', () => {
  it('styles the text, clears fill and outline, merges history, selects the text', async () => {
    const target = fakeTarget();
    const glow = WORD_ART_STYLES.find((s) => s.id === 'glowGold')!;
    await insertDocWordArt(target, glow, 'Your text here');
    const cmds = target.sent.map((c) => c.cmd);
    expect(cmds).toEqual([
      'historyLen',
      'insertShape',
      'insertText',
      'selectAll',
      'formatText',
      'formatText',
      'formatText',
      'closeHeaderFooter',
      'pictureShapeFill',
      'pictureShapeOutline',
      'mergeHistory',
      'click',
      'selectAll',
    ]);
    expect(target.sent).toContainEqual({ cmd: 'pictureShapeFill', color: 'none' });
    expect(target.sent).toContainEqual({ cmd: 'mergeHistory', since: 7 });
    expect(target.sent).toContainEqual({
      cmd: 'formatText',
      format: { kind: 'advanced', patch: glow.patch },
    });
    // The click lands inside the box.
    const click = target.sent.find((c) => c.cmd === 'click') as { x: number; y: number };
    expect(click.x).toBeGreaterThan(drawing.x);
    expect(click.y).toBeLessThan(drawing.y + drawing.h);
  });

  it('a plain style sends no effect patch; a failed insert stops early', async () => {
    const plain = WORD_ART_STYLES.find((s) => s.id === 'fillBlue')!;
    const ok = fakeTarget();
    await insertDocWordArt(ok, plain, 'x');
    expect(ok.sent.filter((c) => c.cmd === 'formatText')).toHaveLength(2);
    const bad = fakeTarget('noDoc');
    await insertDocWordArt(bad, plain, 'x');
    expect(bad.sent.map((c) => c.cmd)).toEqual(['historyLen', 'insertShape', 'mergeHistory']);
  });
});
