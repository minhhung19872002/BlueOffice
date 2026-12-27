// @vitest-environment happy-dom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { I18nextProvider, createI18n } from '@blueoffice/i18n';
import type { EditCommand, EditResult, RefTarget } from '@blueoffice/platform';
import { afterEach, expect, it, vi } from 'vitest';
import { CrossReferenceDialog } from '../src/CrossReferenceDialog';

afterEach(cleanup);

const targets: RefTarget[] = [
  { id: 'intro', label: 'intro', kind: 'bookmark' },
  { id: 'para:1', label: '1 Introduction', kind: 'heading' },
  { id: 'para:4', label: '1.1 Scope', kind: 'heading', level: 1 },
  { id: 'para:1', label: '1 Introduction', kind: 'numbered' },
  { id: 'caption:9', label: 'Map 1: Region', kind: 'caption', seq: 'Map' },
  { id: 'footnote:2', label: '1 Source', kind: 'footnote' },
];

function open() {
  const sent: EditCommand[] = [];
  const run = vi.fn(async (c: EditCommand) => {
    if (c.cmd === 'crossReferenceTargets') return { targets } as EditResult;
    sent.push(c);
    return {} as EditResult;
  });
  render(
    <I18nextProvider i18n={createI18n('en-US')}>
      <CrossReferenceDialog run={run} onClose={vi.fn()} />
    </I18nextProvider>,
  );
  return sent;
}

const pick = (id: string, value: string) =>
  fireEvent.change(screen.getByTestId(id), { target: { value } });
const options = (id: string) =>
  [...screen.getByTestId(id).querySelectorAll('option')].map((o) => o.textContent);

it('lists the targets of a type and what can be shown of them', async () => {
  const sent = open();
  await screen.findByText('1 Introduction');
  expect(options('crossref-type')).toEqual([
    'Numbered item',
    'Heading',
    'Bookmark',
    'Footnote',
    'Endnote',
    'Equation',
    'Figure',
    'Table',
    'Map',
  ]);
  pick('crossref-type', 'heading');
  expect(options('crossref-target')).toHaveLength(2);
  expect(options('crossref-part')).toEqual([
    'Heading text',
    'Page number',
    'Heading number',
    'Heading number (no context)',
    'Heading number (full context)',
    'Above/below',
  ]);
  pick('crossref-target', 'para:4');
  pick('crossref-part', 'number');
  fireEvent.click(screen.getByTestId('crossref-position'));
  fireEvent.click(screen.getByTestId('crossref-insert'));
  await screen.findByText('Close');
  expect(sent).toEqual([
    {
      cmd: 'insertCrossReference',
      target: 'para:4',
      part: 'number',
      link: true,
      position: true,
    },
  ]);
});

it('a caption is referred to by its label; text takes no above/below', async () => {
  const sent = open();
  await screen.findByText('1 Introduction');
  pick('crossref-type', 'caption:Map');
  expect(options('crossref-target')).toEqual(['Map 1: Region']);
  expect(screen.getByTestId<HTMLInputElement>('crossref-position').disabled).toBe(true);
  pick('crossref-part', 'labelNumber');
  fireEvent.click(screen.getByTestId('crossref-link'));
  fireEvent.click(screen.getByTestId('crossref-insert'));
  await screen.findByText('Close');
  expect(sent[0]).toMatchObject({ target: 'caption:9', part: 'labelNumber', link: false });
  // Nothing of the type: nothing to insert.
  pick('crossref-type', 'endnote');
  expect(screen.getByTestId<HTMLButtonElement>('crossref-insert').disabled).toBe(true);
});
