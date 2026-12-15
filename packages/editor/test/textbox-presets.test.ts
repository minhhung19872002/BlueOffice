import { describe, expect, it } from 'vitest';
import type { EditCommand, EditResult } from '@blueoffice/platform';
import { insertDocTextBox, TEXT_BOX_PRESETS } from '../src/TextBoxMenu';

const drawing = {
  para: 0,
  at: 0,
  page: 0,
  x: 85,
  y: 56,
  w: 432,
  h: 48,
  textBox: true,
  anchored: true,
};

function fakeTarget() {
  const sent: EditCommand[] = [];
  return {
    sent,
    run(cmd: EditCommand): Promise<EditResult | null> {
      sent.push(cmd);
      const r = cmd.cmd === 'insertShape' ? { drawing } : { count: 3 };
      return Promise.resolve(r as unknown as EditResult);
    },
  };
}

const preset = (id: string) => TEXT_BOX_PRESETS.find((p) => p.id === id)!;

describe('insertDocTextBox', () => {
  it('banner: size, colour, centred, fill and no outline, one undo step', async () => {
    const target = fakeTarget();
    await insertDocTextBox(target, preset('banner'), 'Type here');
    expect(target.sent).toContainEqual({
      cmd: 'insertShape',
      textBox: true,
      width: 432,
      height: 48,
    });
    expect(target.sent).toContainEqual({
      cmd: 'formatParagraph',
      format: { kind: 'align', align: 'Center' },
    });
    expect(target.sent).toContainEqual({ cmd: 'pictureShapeFill', color: '2F5597' });
    expect(target.sent).toContainEqual({ cmd: 'pictureShapeOutline', color: 'none' });
    const cmds = target.sent.map((c) => c.cmd);
    expect(cmds.indexOf('mergeHistory')).toBeLessThan(cmds.indexOf('click'));
    expect(target.sent).toContainEqual({ cmd: 'mergeHistory', since: 3 });
    expect(cmds.at(-1)).toBe('selectAll');
  });

  it('simple: keeps the default fill and outline, stays in the box', async () => {
    const target = fakeTarget();
    await insertDocTextBox(target, preset('simple'), 'x');
    const cmds = target.sent.map((c) => c.cmd);
    expect(cmds).not.toContain('closeHeaderFooter');
    expect(cmds).not.toContain('pictureShapeFill');
    expect(cmds).not.toContain('formatParagraph');
  });
});
