/**
 * Going to cells by what is typed: the name box and Go To (F5, Ctrl+G) take a cell, whole
 * columns and rows, several ranges, cells of another sheet, names, tables and references a
 * function gives (`goTo` command).
 */
import { useTranslation } from '@blueoffice/i18n';
import type { SheetHost, SheetRange, SheetTarget } from '@blueoffice/platform';
import { Dialog, DialogButton, DialogButtons, DialogField } from '@blueoffice/ui';
import { useEffect, useState } from 'react';
import css from './functionDialogs.module.css';
import { absoluteRef } from './names';
import type { CellPos } from './grid';
import { Notice } from './messageBox';

export type NoTarget = 'known' | 'valid' | 'hidden' | 'cells';

/** The message for a text that leads nowhere; in Go To a new name is not given to the cells. */
export const noTargetKey = (why: NoTarget) => `sheetDlg.go.not.${why === 'known' ? 'valid' : why}`;

export function askTarget(
  host: SheetHost,
  sheet: number,
  at: CellPos,
  text: string,
): Promise<SheetTarget> {
  return host.exec<SheetTarget>({ cmd: 'goTo', sheet, text, row: at.row, col: at.col });
}

/** The formula of a name for these ranges of one sheet. */
export const rangesFormula = (sheetName: string, ranges: readonly SheetRange[]): string =>
  `=${ranges.map((r) => absoluteRef(sheetName, r).slice(1)).join(',')}`;

const KEEP = 4;

/** Where Go To went from, the latest first: Go To offers to go back. */
export class PlacesBefore {
  private list: string[] = [];

  /** They are shown without the sheet `here`. */
  seenFrom(here: string): readonly string[] {
    const prefix = absoluteRef(here, { r0: 0, c0: 0, r1: 0, c1: 0 }).slice(1, -4);
    return this.list.map((p) => (p.startsWith(prefix) ? p.slice(prefix.length) : p));
  }

  add(place: string): void {
    this.list = [place, ...this.list.filter((p) => p !== place)].slice(0, KEEP);
  }
}

export function GoToDialog({
  host,
  sheet,
  at,
  before,
  fail,
  onGo,
  onSpecial,
  onClose,
}: {
  host: SheetHost;
  sheet: number;
  at: CellPos;
  /** The places to go back to. */
  before: readonly string[];
  fail: (e: unknown) => void;
  onGo: (sheet: number, ranges: SheetRange[]) => void;
  onSpecial: () => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [names, setNames] = useState<string[]>([]);
  const [text, setText] = useState(before[0] ?? '');
  const [error, setError] = useState<NoTarget | null>(null);
  useEffect(() => {
    let live = true;
    host.exec<{ name: string }[]>({ cmd: 'names' }).then(
      (l) => live && setNames(l.map((n) => n.name).sort((a, b) => a.localeCompare(b))),
      (e: unknown) => live && fail(e),
    );
    return () => {
      live = false;
    };
  }, [host, fail]);
  const go = async (ref: string) => {
    try {
      const r = await askTarget(host, sheet, at, ref);
      if (r.not) {
        setError(r.not);
        return;
      }
      onClose();
      onGo(r.sheet, r.ranges);
    } catch (e) {
      fail(e);
    }
  };
  const list = [...before, ...names];
  return (
    <>
      <Dialog
        open
        dense
        width={360}
        onOpenChange={(o) => !o && onClose()}
        title={t('sheetDlg.go.title')}
        testId="goto-dialog"
        footer={
          <DialogButtons
            testId="goto-ok"
            okDisabled={!text.trim()}
            onOk={() => void go(text)}
            onCancel={onClose}
          >
            <DialogButton
              text={t('sheetDlg.go.special')}
              testId="goto-special-open"
              onClick={onSpecial}
            />
          </DialogButtons>
        }
      >
        <div className={css.insert}>
          <DialogField text={t('sheetDlg.go.list')} above>
            <select
              size={8}
              className={css.list}
              value={list.includes(text) ? text : ''}
              data-testid="goto-list"
              onChange={(e) => setText(e.currentTarget.value)}
            >
              {list.length === 0 && (
                <option value="" disabled>
                  {t('sheetEditor.noNames')}
                </option>
              )}
              {list.map((n) => (
                <option key={n} value={n} onDoubleClick={() => void go(n)}>
                  {n}
                </option>
              ))}
            </select>
          </DialogField>
          <DialogField text={t('sheetDlg.go.reference')} above>
            <input
              className={css.search}
              data-autofocus
              autoComplete="off"
              spellCheck={false}
              data-testid="goto-ref"
              value={text}
              onChange={(e) => setText(e.currentTarget.value)}
            />
          </DialogField>
        </div>
      </Dialog>
      {error && (
        <Notice
          title={t('sheetDlg.go.title')}
          text={t(noTargetKey(error))}
          testId="goto-error"
          onClose={() => setError(null)}
        />
      )}
    </>
  );
}
