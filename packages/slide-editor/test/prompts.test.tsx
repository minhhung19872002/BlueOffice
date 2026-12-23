// @vitest-environment happy-dom
import { createI18n } from '@blueoffice/i18n';
import type { SlideEditResult } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import { PlaceholderPrompts, promptKey } from '../src/prompts';

afterEach(cleanup);

const i18n = createI18n('en-US');
const answer = (r: Partial<SlideEditResult>) => r as SlideEditResult;

it('prompts: standard, custom, none while typing or for other types', () => {
  expect(promptKey('sldNum')).toBeNull();
  const box = (cy: number) => ({ cx: 100, cy, w: 100, h: 50, rot: 0 });
  const look = {
    font: 'Carlito',
    size: 44,
    bold: false,
    italic: false,
    color: null,
    align: 'left' as const,
    anchor: 'ctr',
    bullet: false,
    insets: [7.2, 3.6, 7.2, 3.6] as [number, number, number, number],
  };
  const edit = answer({
    placeholders: [box(50), box(150), box(250), box(350)],
    placeholderKinds: ['ctrTitle', 'body', 'sldNum', 'filled'],
    placeholderPrompts: ['', 'Your topic', '', 'Hidden'],
    placeholderLooks: [look, look, look, look],
  });
  const texts = () => screen.queryAllByTestId('placeholder-prompt').map((x) => x.textContent);
  const t = (k: string) => i18n.t(k);
  const { rerender } = render(
    <svg>
      <PlaceholderPrompts t={t} edit={edit} editing={null} scale={1} />
    </svg>,
  );
  expect(texts()).toEqual(['Click to add title', 'Your topic']);
  rerender(
    <svg>
      <PlaceholderPrompts t={t} edit={edit} editing={box(50)} scale={1} />
    </svg>,
  );
  expect(texts()).toEqual(['Your topic']);
});

it('offers to insert what the placeholder holds', () => {
  const box = (cy: number) => ({ cx: 100, cy, w: 100, h: 50, rot: 0 });
  const look = {
    font: 'Carlito',
    size: 18,
    bold: false,
    italic: false,
    color: null,
    align: 'left' as const,
    anchor: 't',
    bullet: false,
    insets: [0, 0, 0, 0] as [number, number, number, number],
  };
  const edit = answer({
    placeholders: [box(50), box(150), box(250), box(350)],
    placeholderKinds: ['title', 'pic', 'obj', 'chart'],
    placeholderPrompts: ['', '', '', ''],
    placeholderLooks: [look, look, look, look],
    // Something lies over the last one.
    placeholderIds: [2, 3, 4, null],
  });
  const onInsert = vi.fn();
  render(
    <svg>
      <PlaceholderPrompts
        t={(k: string) => i18n.t(k)}
        edit={edit}
        editing={null}
        scale={1}
        onInsert={onInsert}
      />
    </svg>,
  );
  const names = screen.getAllByRole('button').map((b) => b.getAttribute('aria-label'));
  expect(names).toEqual([
    'Insert Picture',
    'Insert Picture',
    'Insert Icon',
    'Insert Smart Diagram',
    'Insert Video',
    'Insert Table',
    'Insert Chart',
  ]);
  fireEvent.click(screen.getAllByRole('button')[6]!);
  expect(onInsert).toHaveBeenCalledWith('chart', 4, expect.anything());
});
