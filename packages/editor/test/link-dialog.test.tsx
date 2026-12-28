// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { EditCommand, EditResult } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { hrefOf, LinkDialog, mailHref, mailParts } from '../src/LinkDialog';

afterEach(cleanup);
const i18n = createI18n('en-US');

const answers: Partial<EditResult> = {
  outline: [
    { para: 0, level: 0, text: 'Chapter one', section: 0, page: 0 },
    { para: 1, level: null, text: 'body', section: 0, page: 0 },
    { para: 2, level: 1, text: 'Part', section: 0, page: 0 },
  ],
  bookmarks: [
    { name: 'Gia', start: { p: 1, o: 0 }, end: { p: 1, o: 2 }, hidden: false },
    { name: '_Ref1', start: { p: 1, o: 0 }, end: { p: 1, o: 2 }, hidden: true },
  ],
};
const query = () => Promise.resolve(answers as EditResult);

function show(props: { current?: string; extra?: { tip?: string; frame?: string } } = {}) {
  const run = vi.fn<(cmd: EditCommand) => void>();
  render(
    <I18nextProvider i18n={i18n}>
      <LinkDialog {...props} query={query} run={run} onClose={vi.fn()} />
    </I18nextProvider>,
  );
  return run;
}
const press = (id: string) => fireEvent.click(screen.getByTestId(id));
const type = (id: string, value: string) =>
  fireEvent.change(screen.getByTestId(id), { target: { value } });

describe('link dialog', () => {
  it('addresses', () => {
    expect(hrefOf(' bluestar.vn ')).toBe('https://bluestar.vn');
    expect(hrefOf('anna@example.com')).toBe('mailto:anna@example.com');
    expect(hrefOf('ftp://x')).toBe('ftp://x');
    const mail = mailHref('anna@example.com', 'Báo giá & hẹn');
    expect(mailParts(mail)).toEqual({ to: 'anna@example.com', subject: 'Báo giá & hẹn' });
    expect(mailParts('https://example.com')).toBeNull();
  });

  it('a heading of the document, with its text when nothing is selected', async () => {
    const run = show();
    press('doc-link-to-place');
    await screen.findByRole('option', { name: /Chapter one/ });
    // Hidden bookmarks and body text are not places to choose.
    expect(screen.queryByRole('option', { name: '_Ref1' })).toBeNull();
    expect(screen.queryByRole('option', { name: 'body' })).toBeNull();
    type('doc-link-place', 'heading:2');
    press('doc-link-ok');
    expect(run).toHaveBeenCalledWith({
      cmd: 'setLinkWith',
      heading: 2,
      display: '',
      name: 'Part',
      tip: '',
      frame: '',
    });
  });

  it('shows the selected text and leaves it alone unless it is changed', async () => {
    const run = vi.fn<(cmd: EditCommand) => void>();
    const copied = (cmd: EditCommand) =>
      Promise.resolve(
        (cmd.cmd === 'copy'
          ? { clip: { text: 'our offer', html: '', internal: '' } }
          : answers) as EditResult,
      );
    render(
      <I18nextProvider i18n={i18n}>
        <LinkDialog query={copied} run={run} onClose={vi.fn()} />
      </I18nextProvider>,
    );
    await screen.findByDisplayValue('our offer');
    type('doc-link-address', 'example.com');
    press('doc-link-ok');
    expect(run).toHaveBeenLastCalledWith(expect.objectContaining({ display: '' }));
    type('doc-link-display', 'The offer');
    press('doc-link-ok');
    expect(run).toHaveBeenLastCalledWith(expect.objectContaining({ display: 'The offer' }));
  });

  it('edits the link at the caret with its screen tip', () => {
    const run = show({ current: 'https://example.com', extra: { tip: 'Old', frame: '_blank' } });
    press('doc-link-tip');
    type('doc-link-tip-text', 'New');
    press('doc-link-tip-ok');
    press('doc-link-ok');
    expect(run).toHaveBeenLastCalledWith({
      cmd: 'setLinkWith',
      target: 'https://example.com',
      display: '',
      tip: 'New',
      frame: '_blank',
    });
    press('doc-link-remove');
    expect(run).toHaveBeenLastCalledWith({ cmd: 'setLink', target: '' });
  });
});
