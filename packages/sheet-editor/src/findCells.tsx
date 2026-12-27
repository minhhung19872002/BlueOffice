/**
 * Find and Replace: text with wildcards and formatting, in formulas, values, notes or comments,
 * on the sheet or in the workbook, along the rows or down the columns; Find All lists the cells.
 */
import { useTranslation } from '@blueoffice/i18n';
import type {
  CellAt,
  FindSpec,
  FoundCell,
  FoundCells,
  SheetHost,
  SheetRange,
  StylePatch,
} from '@blueoffice/platform';
import { Dialog, DialogButton, DialogCheck, DialogField, DialogTabs } from '@blueoffice/ui';
import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent } from 'react';
import css from './findCells.module.css';
import { FormatPickDialog, patchText } from './formatPick';
import { colName } from './grid';
import { Notice } from './messageBox';

const LOOK_IN = ['formulas', 'values', 'notes', 'comments'] as const;

const same = (a: CellAt, b: CellAt) => a.sheet === b.sheet && a.row === b.row && a.col === b.col;

/** Place of the match after `at` in the order of the search, round to the first. */
export function nextMatch(
  matches: readonly CellAt[],
  at: CellAt,
  byColumns: boolean,
  back: boolean,
): number {
  if (!matches.length) return -1;
  const order = (c: CellAt) => (byColumns ? [c.sheet, c.col, c.row] : [c.sheet, c.row, c.col]);
  const compare = (a: CellAt, b: CellAt) => {
    const [x, y] = [order(a), order(b)];
    const i = x.findIndex((v, k) => v !== y[k]);
    return i < 0 ? 0 : x[i]! - y[i]!;
  };
  if (back) {
    for (let i = matches.length - 1; i >= 0; i -= 1) if (compare(matches[i]!, at) < 0) return i;
    return matches.length - 1;
  }
  const i = matches.findIndex((m) => compare(m, at) > 0);
  return i < 0 ? 0 : i;
}

/** What was looked for last; it stays when the dialog is closed. */
export interface FindSettings {
  query: string;
  repl: string;
  /** The options are shown. */
  more: boolean;
  matchCase: boolean;
  wholeCell: boolean;
  lookIn: NonNullable<FindSpec['lookIn']>;
  byColumns: boolean;
  workbook: boolean;
  format: StylePatch | null;
  newFormat: StylePatch | null;
}

/** Where a search starts and what it is limited to. */
export interface FindPlace {
  sheet: number;
  active: { row: number; col: number };
  /** The selected cells when they are several: only these are searched. */
  ranges: SheetRange[];
}

/** What the dialog and Find Next / Previous without it have in common. */
export class FindMemory {
  settings: FindSettings = {
    query: '',
    repl: '',
    more: false,
    matchCase: false,
    wholeCell: false,
    lookIn: 'formulas',
    byColumns: false,
    workbook: false,
    format: null,
    newFormat: null,
  };
  private step: ((back: boolean) => Promise<void>) | null = null;

  keep(settings: FindSettings): void {
    this.settings = settings;
  }

  /** The search of now (it changes with the selection), for the command registry. */
  attach(step: (back: boolean) => Promise<void>): void {
    this.step = step;
  }

  get usable(): boolean {
    return this.settings.query !== '' || this.settings.format !== null;
  }

  readonly next = async (): Promise<void> => this.step?.(false);
  readonly previous = async (): Promise<void> => this.step?.(true);
}

export function findSpec(s: FindSettings, place: FindPlace, replacing: boolean): FindSpec {
  return {
    query: s.query,
    matchCase: s.matchCase,
    wholeCell: s.wholeCell,
    // Replace changes what was typed.
    lookIn: replacing ? 'formulas' : s.lookIn,
    byColumns: s.byColumns,
    sheet: s.workbook ? null : place.sheet,
    ...(s.workbook ? {} : { ranges: place.ranges }),
    format: s.format,
  };
}

/** The next match after the active cell (`null`: nothing found). */
export async function findStep(
  host: SheetHost,
  settings: FindSettings,
  place: FindPlace,
  back: boolean,
): Promise<CellAt | null> {
  const r = await host.exec<FoundCells | null>({
    cmd: 'findCells',
    spec: findSpec(settings, place, false),
  });
  const list = r?.matches ?? [];
  const at = { sheet: place.sheet, ...place.active };
  const m = list[nextMatch(list, at, settings.byColumns, back)];
  return m ? { sheet: m.sheet, row: m.row, col: m.col } : null;
}

/** The dialog stays open beside the sheet, which goes on working. */
export function FindReplaceDialog({
  host,
  place,
  memory,
  request,
  settle,
  onClose,
  onDone,
  fail,
  onSelect,
}: {
  host: SheetHost;
  place: FindPlace;
  memory: FindMemory;
  /** The page to show; a new object brings an open dialog to the front. */
  request: { replace: boolean };
  /** Enters what is being typed in a cell first; `false`: it was refused. */
  settle: () => Promise<boolean>;
  onClose: () => void;
  onDone: () => void | Promise<void>;
  fail: (e: unknown) => void;
  /** Shows a cell; a selection of several cells stays. */
  onSelect: (at: CellAt) => void;
}) {
  const { t } = useTranslation();
  const [tab, setTab] = useState<'find' | 'replace'>(request.replace ? 'replace' : 'find');
  const [settings, setSettings] = useState(memory.settings);
  const { query, repl, more, matchCase, wholeCell, lookIn, byColumns, workbook } = settings;
  const { format, newFormat } = settings;
  const set = (patch: Partial<FindSettings>) => setSettings((s) => ({ ...s, ...patch }));
  useLayoutEffect(() => {
    memory.keep(settings);
  }, [memory, settings]);
  const queryRef = useRef<HTMLInputElement>(null);
  const [shown, setShown] = useState(request);
  if (shown !== request) {
    setShown(request);
    setTab(request.replace ? 'replace' : 'find');
  }
  useEffect(() => {
    queryRef.current?.focus();
    queryRef.current?.select();
  }, [request]);
  const [picking, setPicking] = useState<'find' | 'replace' | null>(null);
  const [list, setList] = useState<FoundCells | null>(null);
  const [message, setMessage] = useState('');
  const [notice, setNotice] = useState('');
  /** The search goes on from the active cell. */
  const at: CellAt = { sheet: place.sheet, ...place.active };

  const replacing = tab === 'replace';
  const spec = findSpec(settings, place, replacing);
  const search = async (): Promise<FoundCell[]> => {
    const r = await host.exec<FoundCells | null>({ cmd: 'findCells', spec });
    if (!r?.matches.length) {
      setList(null);
      setMessage(t('sheetEditor.find.none'));
      setNotice(t('sheetDlg.find.none'));
      return [];
    }
    setMessage(t('sheetEditor.find.count', { count: r.matches.length }));
    return r.matches;
  };
  const show = (m: CellAt) => {
    onSelect({ sheet: m.sheet, row: m.row, col: m.col });
  };
  const guard = (work: () => Promise<void>) => () =>
    void settle()
      .then((ok) => (ok ? work() : undefined))
      .catch(fail);
  const next = (back: boolean) =>
    guard(async () => {
      const m = await search();
      const found = m[nextMatch(m, at, byColumns, back)];
      if (found) show(found);
    });
  const findAll = guard(async () => {
    const r = await host.exec<FoundCells | null>({ cmd: 'findCells', spec });
    if (!r?.matches.length) {
      await search();
      return;
    }
    setList(r);
    setMessage(t('sheetEditor.find.count', { count: r.matches.length }));
    show(r.matches[0]!);
  });
  const replaceOne = guard(async () => {
    const m = await search();
    if (!m.length) return;
    // The cell shown is changed when it is a match; otherwise the next match is shown.
    if (m.some((x) => same(x, at))) {
      await host.exec({
        cmd: 'replaceCells',
        spec,
        with: repl,
        format: newFormat,
        at,
      });
      await onDone();
      const left = await host.exec<FoundCells | null>({ cmd: 'findCells', spec });
      const rest = left?.matches ?? [];
      const found = rest[nextMatch(rest, at, byColumns, false)];
      if (found) show(found);
      setMessage(
        rest.length
          ? t('sheetEditor.find.count', { count: rest.length })
          : t('sheetEditor.find.none'),
      );
      return;
    }
    show(m[nextMatch(m, at, byColumns, false)]!);
  });
  const replaceAll = guard(async () => {
    const r = await host.exec<{ count: number } | null>({
      cmd: 'replaceCells',
      spec,
      with: repl,
      format: newFormat,
    });
    await onDone();
    setList(null);
    const text = r?.count
      ? t('sheetEditor.find.replaced', { count: r.count })
      : t('sheetDlg.find.none');
    setMessage(text);
    setNotice(text);
  });

  const usable = query !== '' || format !== null;
  const title = t('sheetDlg.find.title');
  const formatRow = (which: 'find' | 'replace', value: StylePatch | null) => (
    <span className={css.format}>
      <span className={css.formatText} data-testid={`${which}-format`}>
        {value ? patchText(t, value) : t('sheetDlg.find.noFormat')}
      </span>
      <DialogButton
        text={t(which === 'find' ? 'sheetDlg.find.format' : 'sheetDlg.find.newFormat')}
        testId={`${which}-format-pick`}
        onClick={() => setPicking(which)}
      />
    </span>
  );
  // The keys of the sheet that belong to the search work in here too.
  const onKeyDown = (e: KeyboardEvent) => {
    const ctrl = e.ctrlKey || e.metaKey;
    const key = e.key.toLowerCase();
    if (e.shiftKey && !e.altKey && e.key === 'F4' && usable) next(ctrl)();
    else if (ctrl && !e.shiftKey && !e.altKey && (key === 'f' || key === 'h'))
      setTab(key === 'h' ? 'replace' : 'find');
    else return;
    e.preventDefault();
    e.stopPropagation();
  };
  return (
    <div role="presentation" className={css.keys} onKeyDown={onKeyDown}>
      <Dialog
        open
        modeless
        dense
        width={540}
        title={title}
        testId="find-dialog"
        onOpenChange={(o) => !o && onClose()}
        footer={
          <div className={css.buttons}>
            {replacing && (
              <>
                <DialogButton
                  text={t('sheetDlg.find.replaceAll')}
                  testId="replace-all"
                  disabled={!usable}
                  onClick={replaceAll}
                />
                <DialogButton
                  text={t('sheetDlg.find.replace')}
                  testId="replace-one"
                  disabled={!usable}
                  onClick={replaceOne}
                />
              </>
            )}
            <DialogButton
              text={t('sheetDlg.find.all')}
              testId="find-all"
              disabled={!usable}
              onClick={findAll}
            />
            <DialogButton
              text={t('sheetDlg.find.previous')}
              testId="find-previous"
              disabled={!usable}
              onClick={next(true)}
            />
            <DialogButton
              text={t('sheetDlg.find.next')}
              testId="find-next"
              disabled={!usable}
              onClick={next(false)}
            />
            <DialogButton text={t('sheetDlg.find.close')} testId="find-close" onClick={onClose} />
          </div>
        }
      >
        <DialogTabs
          label={title}
          testId="find-tab"
          value={tab}
          onChange={setTab}
          tabs={(['find', 'replace'] as const).map((id) => ({
            id,
            label: t(`sheetDlg.find.tab.${id}`),
          }))}
        />
        <div className={css.page} role="tabpanel" aria-label={t(`sheetDlg.find.tab.${tab}`)}>
          <div className={css.line}>
            <DialogField text={t('sheetDlg.find.what')} width={92}>
              <input
                type="text"
                ref={queryRef}
                data-autofocus
                data-testid="find-query"
                spellCheck={false}
                autoComplete="off"
                value={query}
                onChange={(e) => set({ query: e.target.value })}
                onKeyDown={(e) => {
                  if (e.key !== 'Enter' || !usable) return;
                  e.preventDefault();
                  next(e.shiftKey)();
                }}
              />
            </DialogField>
            {more && formatRow('find', format)}
          </div>
          {replacing && (
            <div className={css.line}>
              <DialogField text={t('sheetDlg.find.with')} width={92}>
                <input
                  type="text"
                  data-testid="find-replacement"
                  spellCheck={false}
                  autoComplete="off"
                  value={repl}
                  onChange={(e) => set({ repl: e.target.value })}
                />
              </DialogField>
              {more && formatRow('replace', newFormat)}
            </div>
          )}
          {more && (
            <div className={css.options}>
              <div className={css.column}>
                <DialogField text={t('sheetDlg.find.within')} width={92}>
                  <select
                    data-testid="find-within"
                    value={workbook ? 'workbook' : 'sheet'}
                    onChange={(e) => set({ workbook: e.target.value === 'workbook' })}
                  >
                    {(['sheet', 'workbook'] as const).map((w) => (
                      <option key={w} value={w}>
                        {t(`sheetDlg.find.${w}`)}
                      </option>
                    ))}
                  </select>
                </DialogField>
                <DialogField text={t('sheetDlg.find.search')} width={92}>
                  <select
                    data-testid="find-order"
                    value={byColumns ? 'columns' : 'rows'}
                    onChange={(e) => set({ byColumns: e.target.value === 'columns' })}
                  >
                    {(['rows', 'columns'] as const).map((w) => (
                      <option key={w} value={w}>
                        {t(`sheetDlg.find.${w}`)}
                      </option>
                    ))}
                  </select>
                </DialogField>
                <DialogField text={t('sheetDlg.find.lookIn')} width={92}>
                  <select
                    data-testid="find-look-in"
                    value={replacing ? 'formulas' : lookIn}
                    onChange={(e) =>
                      set({ lookIn: LOOK_IN.find((x) => x === e.target.value) ?? 'formulas' })
                    }
                  >
                    {(replacing ? LOOK_IN.slice(0, 1) : LOOK_IN).map((k) => (
                      <option key={k} value={k}>
                        {t(`sheetDlg.find.look.${k}`)}
                      </option>
                    ))}
                  </select>
                </DialogField>
              </div>
              <div className={css.column}>
                <DialogCheck
                  text={t('sheetDlg.find.matchCase')}
                  testId="find-case"
                  checked={matchCase}
                  onChange={(v) => set({ matchCase: v })}
                />
                <DialogCheck
                  text={t('sheetDlg.find.wholeCell')}
                  testId="find-whole"
                  checked={wholeCell}
                  onChange={(v) => set({ wholeCell: v })}
                />
              </div>
            </div>
          )}
          <div className={css.moreRow}>
            <span role="status" data-testid="find-message">
              {message}
            </span>
            <DialogButton
              text={t(more ? 'sheetDlg.find.less' : 'sheetDlg.find.more')}
              testId="find-options"
              onClick={() => set({ more: !more })}
            />
          </div>
        </div>
        {list && (
          <div className={css.list}>
            <table data-testid="find-list" aria-label={t('sheetDlg.find.listName')}>
              <thead>
                <tr>
                  {(['sheet', 'name', 'cell', 'value', 'formula'] as const).map((c) => (
                    <th key={c}>{t(`sheetDlg.find.heads.${c}`)}</th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {list.matches.map((m, i) => (
                  <tr key={`${m.sheet}:${m.row}:${m.col}`} onClick={() => show(m)}>
                    <td>{m.sheetName}</td>
                    <td>{m.name}</td>
                    <td>
                      <button
                        type="button"
                        data-testid={`find-list-${i}`}
                        onKeyDown={(e) => {
                          const step = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
                          if (!step) return;
                          e.preventDefault();
                          const all = e.currentTarget
                            .closest('tbody')
                            ?.querySelectorAll<HTMLElement>('button');
                          all?.[i + step]?.focus();
                        }}
                        onFocus={() => show(m)}
                      >
                        {`$${colName(m.col)}$${m.row + 1}`}
                      </button>
                    </td>
                    <td>{m.value}</td>
                    <td>{m.formula}</td>
                  </tr>
                ))}
              </tbody>
            </table>
            {list.more && <p>{t('sheetDlg.find.cut')}</p>}
          </div>
        )}
      </Dialog>
      {picking && (
        <FormatPickDialog
          host={host}
          at={at}
          value={picking === 'find' ? format : newFormat}
          fail={fail}
          onClose={() => setPicking(null)}
          onOk={(p) => {
            set(picking === 'find' ? { format: p } : { newFormat: p });
            setPicking(null);
          }}
        />
      )}
      {notice && (
        <Notice title={title} text={notice} testId="find-notice" onClose={() => setNotice('')} />
      )}
    </div>
  );
}
