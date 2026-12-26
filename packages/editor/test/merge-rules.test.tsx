// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { EditCommand, EditResult, MergeRuleItem } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import { MergeRulesDialog } from '../src/MergeRulesDialog';

afterEach(cleanup);

it('lists the rules, removes one and goes to another', async () => {
  let rules: MergeRuleItem[] = [
    { para: 0, at: 4, nth: 0, kind: 'SKIPIF', code: 'SKIPIF «City» = "Hue"', hidden: true },
    { para: 2, at: 1, nth: 1, kind: 'MERGESEQ', code: 'MERGESEQ', hidden: false },
  ];
  const sent: EditCommand[] = [];
  const run = async (c: EditCommand) => {
    sent.push(c);
    if (c.cmd === 'mergeRemoveRule') rules = rules.filter((r) => r.para !== c.para);
    return { mergeOut: { rules } } as unknown as EditResult;
  };
  const onClose = vi.fn();
  render(
    <I18nextProvider i18n={createI18n('en-US')}>
      <MergeRulesDialog run={run} onClose={onClose} />
    </I18nextProvider>,
  );
  await waitFor(() => expect(screen.getAllByTestId('merge-rules-item')).toHaveLength(2));
  fireEvent.click(screen.getByLabelText('Remove SKIPIF «City» = "Hue"'));
  await waitFor(() => expect(screen.getAllByTestId('merge-rules-item')).toHaveLength(1));
  expect(sent[1]).toEqual({ cmd: 'mergeRemoveRule', para: 0, nth: 0 });
  fireEvent.click(screen.getByTestId('merge-rules-goto'));
  await waitFor(() => expect(onClose).toHaveBeenCalled());
  const at = { p: 2, o: 1 };
  expect(sent[2]).toEqual({ cmd: 'setSelection', selection: { anchor: at, focus: at } });
});
