/**
 * Insert ▸ Link (Ctrl+K): the hyperlink of the active cell, to a page / e-mail address or to a
 * place in the workbook (ECMA-376 Part 1, §18.3.1.47 hyperlink).
 */
import { useTranslation } from '@blueoffice/i18n';
import type { SheetCommand } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useState } from 'react';
import styles from './SheetEditor.module.css';
import { asTextInput } from './translate';

/** Result of the `hyperlink` command. */
export interface CellLink {
  target: string | null;
  location: string | null;
  display: string | null;
  tooltip: string | null;
}

/** A typed address with its scheme; `null` when it is not one a link may open. */
export function linkAddress(text: string): string | null {
  const s = text.trim();
  if (s === '' || /\s/.test(s)) return null;
  const scheme = /^([a-z][a-z0-9+.-]*):(?!\d+(\/|$))/i.exec(s)?.[1]?.toLowerCase();
  if (scheme) return ['http', 'https', 'mailto'].includes(scheme) ? s : null;
  return /^[^@/]+@[^@/]+\.[^@/]+$/.test(s) ? `mailto:${s}` : `https://${s}`;
}

/** Commands that put (or, with `link` null, remove) the link of a cell. */
export function linkCommands(
  sheet: number,
  row: number,
  col: number,
  link: { target: string | null; location: string | null; tooltip: string | null } | null,
  text: string | null,
): SheetCommand[] {
  const range = { r0: row, c0: col, r1: row, c1: col };
  if (!link)
    return [
      { cmd: 'setHyperlink', sheet, row, col },
      { cmd: 'format', sheet, range, patch: { underline: 'none', fontColor: '000000' } },
    ];
  return [
    ...(text !== null
      ? [{ cmd: 'setInputs', sheet, cells: [[row, col, asTextInput(text)]] } satisfies SheetCommand]
      : []),
    { cmd: 'setHyperlink', sheet, row, col, ...link },
    { cmd: 'format', sheet, range, patch: { underline: 'single', fontColor: '0563C1' } },
  ];
}

export function LinkDialog({
  link,
  text,
  textLocked,
  sheets,
  object = false,
  onApply,
  onRemove,
  onClose,
}: {
  link: Omit<CellLink, 'display'> | null;
  /** What the cell shows. */
  text: string;
  /** The cell holds a number or a formula: its text stays. */
  textLocked: boolean;
  /** The link of an object: it has no text to show. */
  object?: boolean;
  /** Sheet names. */
  sheets: string[];
  onApply: (
    link: { target: string | null; location: string | null; tooltip: string | null },
    text: string | null,
  ) => void;
  onRemove: () => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const place = /^(?:'((?:[^']|'')+)'|([^'!]+))!(.+)$/.exec(link?.location ?? '');
  const [inside, setInside] = useState(!!link?.location && !link.target);
  const [address, setAddress] = useState(link?.target ?? '');
  const [sheet, setSheet] = useState(
    (place?.[1]?.replace(/''/g, "'") ?? place?.[2]) || (sheets[0] ?? ''),
  );
  const [cell, setCell] = useState(place?.[3] ?? 'A1');
  const [shown, setShown] = useState(text);
  const [tip, setTip] = useState(link?.tooltip ?? '');
  const target = linkAddress(address);
  const ref = cell.trim().toUpperCase();
  const ok = inside ? /^\$?[A-Z]{1,3}\$?\d+(:\$?[A-Z]{1,3}\$?\d+)?$/.test(ref) : target !== null;
  const apply = () => {
    if (!ok) return;
    const location = `'${sheet.replace(/'/g, "''")}'!${ref}`;
    const fallback = inside ? `${sheet}!${ref}` : address.trim();
    const next = shown.trim() === '' ? fallback : shown;
    onApply(
      {
        target: inside ? null : target,
        location: inside ? location : null,
        tooltip: tip.trim() || null,
      },
      textLocked || next === text ? null : next,
    );
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('sheetLink.title')}
      width={420}
      testId="sheet-link"
      footer={
        <>
          {link && (
            <button
              type="button"
              className={styles.btn}
              data-testid="sheet-link-remove"
              onClick={onRemove}
            >
              {t('sheetLink.remove')}
            </button>
          )}
          <button type="button" className={styles.btn} onClick={onClose}>
            {t('sheetEditor.dlg.cancel')}
          </button>
          <button
            type="button"
            className={styles.btnPrimary}
            data-testid="sheet-link-ok"
            disabled={!ok}
            onClick={apply}
          >
            {t('sheetEditor.dlg.ok')}
          </button>
        </>
      }
    >
      <form
        className={styles.form}
        onSubmit={(e) => {
          e.preventDefault();
          apply();
        }}
      >
        <label>
          {t('sheetLink.kind')}
          <select
            data-testid="sheet-link-kind"
            value={inside ? 'place' : 'web'}
            onChange={(e) => setInside(e.target.value === 'place')}
          >
            <option value="web">{t('sheetLink.web')}</option>
            <option value="place">{t('sheetLink.place')}</option>
          </select>
        </label>
        {!object && (
          <label>
            {t('sheetLink.text')}
            <input
              data-testid="sheet-link-text"
              value={shown}
              disabled={textLocked}
              onChange={(e) => setShown(e.target.value)}
            />
          </label>
        )}
        {inside ? (
          <>
            <label>
              {t('sheetLink.sheet')}
              <select
                data-testid="sheet-link-sheet"
                value={sheet}
                onChange={(e) => setSheet(e.target.value)}
              >
                {sheets.map((s) => (
                  <option key={s}>{s}</option>
                ))}
              </select>
            </label>
            <label>
              {t('sheetLink.cell')}
              <input
                data-testid="sheet-link-cell"
                value={cell}
                onChange={(e) => setCell(e.target.value)}
              />
            </label>
          </>
        ) : (
          <label>
            {t('sheetLink.address')}
            <input
              data-testid="sheet-link-address"
              autoFocus
              value={address}
              onChange={(e) => setAddress(e.target.value)}
            />
          </label>
        )}
        <label>
          {t('sheetLink.tip')}
          <input
            data-testid="sheet-link-tip"
            value={tip}
            onChange={(e) => setTip(e.target.value)}
          />
        </label>
        <button type="submit" hidden />
      </form>
    </Dialog>
  );
}
