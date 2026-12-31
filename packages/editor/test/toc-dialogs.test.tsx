// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { DesignState, EditCommand, EditResult, TocState } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { ReactNode } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { ThemeColorsScope, useThemeSource } from '../src/DocColorPalette';
import { ReferenceTablesDialog } from '../src/ReferenceTableDialogs';
import { levelsOf, TocGallery, UpdateTocDialog, withLevels } from '../src/TocDialogs';

afterEach(cleanup);
const i18n = createI18n('en-US');
const show = (node: ReactNode) => render(<I18nextProvider i18n={i18n}>{node}</I18nextProvider>);

const styles: TocState['styles'] = [
  { name: 'heading 1', level: 1 },
  { name: 'heading 2', level: 2 },
  { name: 'heading 3', level: 3 },
  { name: 'Appendix' },
];
const toc: TocState = {
  exists: false,
  atCaret: false,
  spec: {
    levels: 2,
    headings: true,
    styles: [{ style: 'appendix', level: 1 }],
    outline: false,
    entries: false,
    pageNumbers: true,
    rightAlign: true,
    leader: 'dot',
    links: true,
  },
  styles,
};

/** A host that answers `tocState` and notes the other commands. */
function host(state: TocState) {
  const sent: EditCommand[] = [];
  const run = vi.fn((cmd: EditCommand) => {
    if (cmd.cmd === 'tocState') return Promise.resolve({ toc: state } as EditResult);
    if (cmd.cmd === 'styleDetails') return Promise.resolve({} as EditResult);
    sent.push(cmd);
    return Promise.resolve({} as EditResult);
  });
  return { run, sent };
}

describe('levels of the styles', () => {
  it('headings 1 to n are a range, other styles a list', () => {
    const levels = levelsOf(toc.spec, styles);
    expect(levels).toEqual({ 'heading 1': '1', 'heading 2': '2', Appendix: '1' });
    expect(withLevels(toc.spec, levels, styles)).toMatchObject({
      headings: true,
      levels: 2,
      styles: [{ style: 'Appendix', level: 1 }],
    });
    // Heading 2 at another level, heading 1 left out: no range.
    expect(withLevels(toc.spec, { 'heading 2': '1' }, styles)).toMatchObject({
      headings: false,
      styles: [{ style: 'heading 2', level: 1 }],
    });
  });
});

describe('Table of Contents', () => {
  it('the pictures of the gallery use the accent colour of the document', async () => {
    const { run } = host(toc);
    const names = ['lt1', 'dk1', 'lt2', 'dk2', 'a1', 'a2', 'a3', 'a4', 'a5', 'a6'];
    const load = () =>
      Promise.resolve({
        pageColor: null,
        themeColors: names.map((n) => [n, n === 'a1' ? '800000' : '123456']),
      } as unknown as DesignState);
    const Editor = () => {
      useThemeSource(load);
      return <TocGallery run={run} close={vi.fn()} onCommand={vi.fn()} />;
    };
    show(
      <ThemeColorsScope>
        <Editor />
      </ThemeColorsScope>,
    );
    const first = () =>
      document.querySelector<HTMLElement>('[data-toc-design="accent"] [style*="color"]');
    await waitFor(() =>
      expect(first()?.style.color).toMatch(/^(#5f0000|#600000|rgb\(9[56], 0, 0\))$/i),
    );
  });

  it('the gallery inserts a design in the place of the old table', () => {
    const { run, sent } = host(toc);
    const close = vi.fn();
    const onCommand = vi.fn();
    show(<TocGallery run={run} close={close} onCommand={onCommand} />);
    fireEvent.click(document.querySelector('[data-toc-design="ruled"]')!);
    expect(close).toHaveBeenCalled();
    expect(sent[0]).toMatchObject({
      cmd: 'insertToc',
      title: 'Contents',
      control: true,
      replace: true,
      spec: { format: 'ruled', leader: 'none', levels: 3 },
    });
    fireEvent.click(document.querySelector('[data-command="references.customToc"]')!);
    expect(onCommand).toHaveBeenCalledWith('references.customToc');
  });

  it('the dialog starts from the table there is and asks before replacing it', async () => {
    const { run, sent } = host({ ...toc, exists: true });
    show(<ReferenceTablesDialog first="toc" run={run} language="en-US" onClose={vi.fn()} />);
    // The table there is shows two levels.
    await waitFor(() =>
      expect((screen.getByTestId('toc-levels') as HTMLInputElement).value).toBe('2'),
    );
    fireEvent.click(screen.getByTestId('toc-links'));
    fireEvent.click(screen.getByTestId('toc-ok'));
    fireEvent.click(await screen.findByTestId('toc-replace-yes'));
    expect(sent).toHaveLength(1);
    expect(sent[0]).toMatchObject({ cmd: 'insertToc', replace: true, spec: { links: false } });
  });

  it('Update asks for page numbers or the whole table', async () => {
    const { run, sent } = host(toc);
    show(<UpdateTocDialog run={run} onClose={vi.fn()} />);
    fireEvent.click(screen.getByTestId('toc-update-ok'));
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toEqual({ cmd: 'updateToc', pages: true });
  });
});
