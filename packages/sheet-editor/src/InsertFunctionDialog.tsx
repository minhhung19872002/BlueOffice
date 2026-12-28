/**
 * Insert Function (fx, Shift+F3): every worksheet function by name, category or what it does.
 * The chosen one goes on to Function Arguments.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { SheetCommand } from '@blueoffice/platform';
import { Dialog, DialogButtons, DialogField } from '@blueoffice/ui';
import { useEffect, useMemo, useState } from 'react';
import { filterFunctions } from './autoSum';
import { FunctionHelp } from './FunctionHelp';
import { functionChoice, recentFunctions } from './functionCategories';
import css from './functionDialogs.module.css';
import {
  argumentWord,
  describe,
  functionInfo,
  userFunctions,
  type FunctionGroup,
} from './functionInfo';

export type FunctionCategoryId = 'recent' | 'all' | FunctionGroup;

const CATEGORIES: readonly FunctionCategoryId[] = [
  'recent',
  'all',
  'fin',
  'date',
  'math',
  'stat',
  'lookup',
  'db',
  'text',
  'logic',
  'info',
  'eng',
  'compat',
  'web',
  'user',
];

/** Letters without case and marks, so that `trung binh` finds `Trung bình`. */
export const folded = (text: string): string =>
  text
    .normalize('NFD')
    .replace(/\p{M}/gu, '')
    .replace(/[\u0111\u0110]/g, 'd')
    .toLowerCase();

/** Functions whose name matches, then those whose description has every word typed. */
export function searchFunctions(
  names: readonly string[],
  typed: string,
  describe: (name: string) => string,
): string[] {
  const byName = filterFunctions(names, typed);
  const words = folded(typed)
    .split(/\s+/)
    .filter((w) => w !== '');
  // One or two letters are the start of a name.
  if (!words.length || typed.trim().length < 3) return byName;
  const seen = new Set(byName);
  return [
    ...byName,
    ...names.filter((n) => {
      if (seen.has(n)) return false;
      const text = folded(describe(n));
      return words.every((w) => text.includes(w));
    }),
  ];
}

export function InsertFunctionDialog({
  query,
  onInsert,
  onClose,
}: {
  /** Runs a read-only command. */
  query: <T>(cmd: SheetCommand) => Promise<T | null>;
  onInsert: (name: string) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [names, setNames] = useState<string[] | null>(null);
  const [typed, setTyped] = useState('');
  const [category, setCategory] = useState<FunctionCategoryId>(functionChoice.category);
  const [picked, setPicked] = useState<string | null>(null);

  useEffect(() => {
    let live = true;
    void query<{ names: string[] }>({ cmd: 'functionList' }).then((r) => {
      if (live) setNames([...(r?.names ?? []), ...userFunctions()]);
    });
    return () => {
      live = false;
    };
  }, [query]);

  const shown = useMemo(() => {
    const all = names ?? [];
    // A search looks through every function.
    if (typed.trim())
      return searchFunctions(all, typed, (n) => (functionInfo(n) ? describe(t, n) : ''));
    if (category === 'recent') return recentFunctions().filter((n) => all.includes(n));
    if (category === 'all') return all;
    return all.filter((n) => functionInfo(n)?.group === category);
  }, [names, typed, category, t]);
  const current = picked && shown.includes(picked) ? picked : (shown[0] ?? null);
  const info = current ? functionInfo(current) : undefined;

  const [help, setHelp] = useState<string | null>(null);
  const insert = (name: string | null) => {
    if (!name) return;
    onClose();
    onInsert(name);
  };
  const move = (by: number) => {
    const at = current ? shown.indexOf(current) : -1;
    const next = shown[Math.max(0, Math.min(shown.length - 1, at + by))];
    if (next) setPicked(next);
  };
  const steps: Record<string, number> = {
    ArrowDown: 1,
    ArrowUp: -1,
    PageDown: 8,
    PageUp: -8,
  };

  return (
    <Dialog
      open
      dense
      width={480}
      onOpenChange={(o) => !o && onClose()}
      title={t('sheetDlg.fn.insertTitle')}
      testId="insert-function-dialog"
      footer={
        <DialogButtons
          testId="insert-function-ok"
          okDisabled={!current}
          onOk={() => insert(current)}
          onCancel={onClose}
        />
      }
    >
      <div className={css.insert}>
        <DialogField text={t('sheetDlg.fn.search')} above>
          <input
            className={css.search}
            data-autofocus
            autoComplete="off"
            spellCheck={false}
            value={typed}
            placeholder={t('sheetDlg.fn.searchHint')}
            data-testid="insert-function-search"
            onChange={(e) => {
              setTyped(e.currentTarget.value);
              setPicked(null);
            }}
            onKeyDown={(e) => {
              const by = steps[e.key];
              if (!by) return;
              e.preventDefault();
              move(by);
            }}
          />
        </DialogField>
        <DialogField text={t('sheetDlg.fn.category')}>
          <select
            value={typed.trim() ? 'all' : category}
            data-testid="insert-function-category"
            onChange={(e) => {
              setTyped('');
              setPicked(null);
              const next = e.currentTarget.value as FunctionCategoryId;
              functionChoice.keep(next);
              setCategory(next);
            }}
          >
            {CATEGORIES.filter((c) => c !== 'user' || userFunctions().length > 0).map((c) => (
              <option key={c} value={c}>
                {t(`sheetDlg.fn.cat.${c}`)}
              </option>
            ))}
          </select>
        </DialogField>
        <DialogField text={t('sheetDlg.fn.list')} above>
          <select
            size={8}
            className={css.list}
            value={current ?? ''}
            data-testid="insert-function-list"
            onChange={(e) => setPicked(e.currentTarget.value)}
          >
            {names === null || shown.length === 0 ? (
              <option value="" disabled>
                {t(names === null ? 'sheetDlg.fn.loading' : 'sheetDlg.fn.none')}
              </option>
            ) : (
              shown.map((n) => (
                <option key={n} value={n} data-function={n} onDoubleClick={() => insert(n)}>
                  {n}
                </option>
              ))
            )}
          </select>
        </DialogField>
        <div className={css.about} aria-live="polite" data-testid="insert-function-about">
          {current && (
            <>
              <strong>{`${current}(${(info?.words ?? ['…']).map((w) => argumentWord(t, w)).join(', ')})`}</strong>
              <p>{describe(t, current)}</p>
              <button
                type="button"
                className={css.link}
                data-testid="insert-function-help"
                onClick={() => setHelp(current)}
              >
                {t('sheetDlg.fn.help')}
              </button>
            </>
          )}
        </div>
      </div>
      {help && <FunctionHelp name={help} onClose={() => setHelp(null)} />}
    </Dialog>
  );
}
