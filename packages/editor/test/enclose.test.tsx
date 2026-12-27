// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { EditCommand, EditResult } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { EncloseDialog, encloseText } from '../src/EncloseDialog';

afterEach(cleanup);

function open(enclosed: EditResult['enclosed']) {
  const sent: EditCommand[] = [];
  const run = async (c: EditCommand) => {
    if (c.cmd === 'encloseInfo') return { enclosed } as EditResult;
    sent.push(c);
    return {} as EditResult;
  };
  const onClose = vi.fn();
  render(
    <I18nextProvider i18n={createI18n('en-US')}>
      <EncloseDialog run={run} onClose={onClose} />
    </I18nextProvider>,
  );
  return { sent, onClose };
}

describe('EncloseDialog', () => {
  it('one character, or two narrow ones', () => {
    expect(encloseText(' 105')).toBe('10');
    expect(encloseText('第一')).toBe('第');
    expect(encloseText('Ấn')).toBe('Ấ');
    expect(encloseText('  ')).toBe('');
  });

  it('encloses the selected text in the chosen frame', async () => {
    const { sent, onClose } = open({ text: '10', shape: null, enlarge: false });
    fireEvent.change(await screen.findByTestId('enclose-shape'), { target: { value: 'square' } });
    fireEvent.click(screen.getByTestId('enclose-ok'));
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toEqual({ cmd: 'enclose', text: '10', shape: 'square', style: 'shrink' });
    expect(onClose).toHaveBeenCalled();
  });

  it('starts from the enclosed character at the selection and takes the frame away', async () => {
    const { sent } = open({ text: 'a', shape: 'diamond', enlarge: true });
    const style = (await screen.findByTestId('enclose-style')) as HTMLSelectElement;
    const shape = screen.getByTestId('enclose-shape') as HTMLSelectElement;
    expect([style.value, shape.value]).toEqual(['enlarge', 'diamond']);
    fireEvent.change(style, { target: { value: 'none' } });
    expect(shape.disabled).toBe(true);
    fireEvent.click(screen.getByTestId('enclose-ok'));
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toMatchObject({ cmd: 'enclose', text: 'a', style: 'none' });
  });

  it('nothing to enclose: OK is off', async () => {
    open({ text: '', shape: null, enlarge: false });
    expect(((await screen.findByTestId('enclose-ok')) as HTMLButtonElement).disabled).toBe(true);
  });
});
