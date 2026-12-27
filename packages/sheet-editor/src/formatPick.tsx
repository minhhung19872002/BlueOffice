/** The formatting a search looks for or puts in: a few properties, each one asked for or not. */
import { useTranslation } from '@blueoffice/i18n';
import type { CellAt, CellFormatState, SheetHost, StylePatch } from '@blueoffice/platform';
import {
  accelText,
  Dialog,
  DialogButton,
  DialogButtons,
  DialogCheck,
  DialogField,
  DialogGroup,
} from '@blueoffice/ui';
import { useState } from 'react';
import css from './cfDialogs.module.css';
import { hexOf, SheetColorDrop } from './themeColor';

type T = (key: string, values?: Record<string, unknown>) => string;

const FLAGS = ['bold', 'italic', 'strike', 'wrap', 'locked'] as const;
const ALIGNS = ['general', 'left', 'center', 'right', 'fill', 'justify', 'distributed'];

/** The properties of a patch in words. */
export function patchText(t: T, p: StylePatch): string {
  const parts = [
    p.numFmt,
    p.fontName,
    p.fontSize ? `${p.fontSize} pt` : null,
    ...FLAGS.filter((k) => p[k] !== undefined).map(
      (k) => `${accelText(t(`sheetDlg.pickFormat.${k}`))}${p[k] ? '' : ' ✕'}`,
    ),
    p.fontColor ? `${accelText(t('sheetDlg.cf.fontColor'))} #${hexOf(p.fontColor)}` : null,
    p.fillColor ? `${accelText(t('sheetDlg.cf.fill'))} #${hexOf(p.fillColor)}` : null,
    p.hAlign ? t(`sheetDlg.pickFormat.aligns.${p.hAlign}`) : null,
  ];
  return parts.filter(Boolean).join(', ');
}

/** `patch` without the properties that ask for nothing. */
function only(patch: StylePatch): StylePatch | null {
  const kept = Object.entries(patch).filter(([, v]) => v !== undefined && v !== '' && v !== null);
  return kept.length ? (Object.fromEntries(kept) as StylePatch) : null;
}

export function FormatPickDialog({
  host,
  at,
  value,
  onClose,
  onOk,
  fail,
}: {
  host: SheetHost;
  /** The cell "From the cell" reads. */
  at: CellAt;
  value: StylePatch | null;
  onClose: () => void;
  onOk: (p: StylePatch | null) => void;
  fail: (e: unknown) => void;
}) {
  const { t } = useTranslation();
  const [p, setP] = useState<StylePatch>(value ?? {});
  const set = (x: StylePatch) => setP((o) => ({ ...o, ...x }));
  const fromCell = async () => {
    try {
      const f = await host.exec<CellFormatState | null>({ cmd: 'formatState', ...at });
      if (!f) return;
      setP({
        numFmt: f.numFmt,
        fontName: f.fontName,
        fontSize: f.fontSize,
        bold: f.bold,
        italic: f.italic,
        fontColor: f.fontColorText || f.fontColor || undefined,
        fillColor: f.fillColorText || f.fillColor || undefined,
        hAlign: f.hAlign || 'general',
      });
    } catch (e) {
      fail(e);
    }
  };
  const title = t('sheetDlg.pickFormat.title');
  return (
    <Dialog
      open
      dense
      width={400}
      title={title}
      testId="format-pick"
      onOpenChange={(o) => !o && onClose()}
      footer={
        <DialogButtons
          testId="format-pick-ok"
          onOk={() => onOk(only(p))}
          onCancel={onClose}
          ok={t('sheetDlg.ok')}
          cancel={t('sheetDlg.cancel')}
        >
          <DialogButton
            text={t('sheetDlg.pickFormat.fromCell')}
            testId="format-pick-cell"
            onClick={() => void fromCell()}
          />
          <DialogButton
            text={t('sheetDlg.pickFormat.clear')}
            testId="format-pick-clear"
            onClick={() => setP({})}
          />
        </DialogButtons>
      }
    >
      <div className={css.form}>
        <DialogGroup title={t('sheetDlg.cf.font')}>
          <DialogField text={t('sheetDlg.pickFormat.fontName')} width={120}>
            <input
              type="text"
              data-testid="format-pick-font"
              value={p.fontName ?? ''}
              onChange={(e) => set({ fontName: e.target.value || undefined })}
            />
          </DialogField>
          <DialogField text={t('sheetDlg.pickFormat.fontSize')} width={120}>
            <input
              type="number"
              min={1}
              max={409}
              step={0.5}
              data-testid="format-pick-size"
              value={p.fontSize ?? ''}
              onChange={(e) =>
                set({ fontSize: e.target.value === '' ? undefined : e.target.valueAsNumber })
              }
            />
          </DialogField>
          <DialogField text={t('sheetDlg.cf.fontColor')} width={120}>
            <SheetColorDrop
              value={p.fontColor ?? null}
              label={accelText(t('sheetDlg.cf.fontColor'))}
              testId="format-pick-color"
              onChange={(c) => set({ fontColor: c || undefined })}
            />
          </DialogField>
        </DialogGroup>
        <DialogGroup title={t('sheetDlg.pickFormat.flags')}>
          <div className={css.pair}>
            {FLAGS.map((k) => (
              <DialogCheck
                key={k}
                text={t(`sheetDlg.pickFormat.${k}`)}
                testId={`format-pick-${k}`}
                // Three states: on, off, not asked for.
                checked={p[k] ?? null}
                onChange={() => set({ [k]: p[k] === undefined ? true : p[k] ? false : undefined })}
              />
            ))}
          </div>
        </DialogGroup>
        <DialogGroup title={t('sheetDlg.cf.cell')}>
          <DialogField text={t('sheetDlg.cf.fill')} width={120}>
            <SheetColorDrop
              value={p.fillColor ?? null}
              kind="shading"
              label={accelText(t('sheetDlg.cf.fill'))}
              testId="format-pick-fill"
              onChange={(c) => set({ fillColor: c || undefined })}
            />
          </DialogField>
          <DialogField text={t('sheetDlg.cf.numFmt')} width={120}>
            <input
              type="text"
              data-testid="format-pick-number"
              spellCheck={false}
              value={p.numFmt ?? ''}
              onChange={(e) => set({ numFmt: e.target.value || undefined })}
            />
          </DialogField>
          <DialogField text={t('sheetDlg.pickFormat.align')} width={120}>
            <select
              data-testid="format-pick-align"
              value={p.hAlign ?? ''}
              onChange={(e) => set({ hAlign: e.target.value || undefined })}
            >
              <option value="">{t('sheetDlg.pickFormat.any')}</option>
              {ALIGNS.map((a) => (
                <option key={a} value={a}>
                  {t(`sheetDlg.pickFormat.aligns.${a}`)}
                </option>
              ))}
            </select>
          </DialogField>
        </DialogGroup>
      </div>
    </Dialog>
  );
}
