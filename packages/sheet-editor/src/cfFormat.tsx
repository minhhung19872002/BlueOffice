/** The format of a highlight rule: a preview, and the dialog that sets it (§18.8.14 `dxf`). */
import { useTranslation } from '@blueoffice/i18n';
import type { CfStyle } from '@blueoffice/platform';
import {
  accelText,
  Dialog,
  DialogButton,
  DialogButtons,
  DialogCheck,
  DialogField,
  DialogGroup,
} from '@blueoffice/ui';
import { useState, type CSSProperties } from 'react';
import css from './cfDialogs.module.css';
import { hexOf, SheetColorDrop } from './themeColor';

export function styleOf(s: CfStyle): CSSProperties {
  const lines = [s.underline && 'underline', s.strike && 'line-through'].filter(Boolean).join(' ');
  return {
    background: s.fill ? `#${hexOf(s.fill)}` : '#fff',
    color: s.fontColor ? `#${hexOf(s.fontColor)}` : '#1b1b1b',
    fontWeight: s.bold ? 700 : 400,
    fontStyle: s.italic ? 'italic' : 'normal',
    textDecoration: lines || 'none',
    outline: s.border ? `1px solid #${hexOf(s.border)}` : undefined,
    outlineOffset: -5,
  };
}

export function hasFormat(s: CfStyle): boolean {
  return Object.values(s).some((v) => v !== undefined && v !== null && v !== false && v !== '');
}

export function FormatPreview({ style }: { style: CfStyle }) {
  const { t } = useTranslation();
  return (
    <span className={css.preview} style={styleOf(style)} data-testid="cf-preview">
      {hasFormat(style) ? t('sheetDlg.cf.sample') : t('sheetDlg.cf.noFormat')}
    </span>
  );
}

const NUMBER_CODES = [
  'General',
  '0',
  '0.00',
  '#,##0',
  '#,##0.00',
  '0%',
  '0.00%',
  'dd/mm/yyyy',
  'h:mm',
  '@',
];

export function CfFormatDialog({
  value,
  onClose,
  onOk,
}: {
  value: CfStyle;
  onClose: () => void;
  onOk: (s: CfStyle) => void;
}) {
  const { t } = useTranslation();
  const [s, setS] = useState(value);
  const set = (p: Partial<CfStyle>) => setS((x) => ({ ...x, ...p }));
  const check = (key: 'bold' | 'italic' | 'underline' | 'strike') => (
    <DialogCheck
      text={t(`sheetDlg.cf.${key}`)}
      testId={`cf-format-${key}`}
      checked={s[key] ?? false}
      onChange={(on) => set({ [key]: on })}
    />
  );
  const title = t('sheetDlg.cf.formatTitle');
  const code = s.numFmt ?? '';
  return (
    <Dialog
      open
      dense
      width={400}
      title={title}
      testId="cf-format"
      onOpenChange={(o) => !o && onClose()}
      footer={
        <DialogButtons
          testId="cf-format-ok"
          onOk={() => onOk(s)}
          onCancel={onClose}
          ok={t('sheetDlg.ok')}
          cancel={t('sheetDlg.cancel')}
        >
          <DialogButton
            text={t('sheetDlg.cf.clearFormat')}
            testId="cf-format-clear"
            onClick={() => setS({})}
          />
        </DialogButtons>
      }
    >
      <div className={css.form}>
        <DialogGroup title={t('sheetDlg.cf.font')}>
          <div className={css.pair}>
            {check('bold')}
            {check('italic')}
            {check('underline')}
            {check('strike')}
          </div>
          <DialogField text={t('sheetDlg.cf.fontColor')} width={110}>
            <SheetColorDrop
              value={s.fontColor ?? null}
              label={accelText(t('sheetDlg.cf.fontColor'))}
              testId="cf-format-color"
              onChange={(fontColor) => set({ fontColor: fontColor ?? undefined })}
            />
          </DialogField>
        </DialogGroup>
        <DialogGroup title={t('sheetDlg.cf.cell')}>
          <DialogField text={t('sheetDlg.cf.fill')} width={110}>
            <SheetColorDrop
              value={s.fill ?? null}
              kind="shading"
              label={accelText(t('sheetDlg.cf.fill'))}
              testId="cf-format-fill"
              onChange={(fill) => set({ fill: fill ?? undefined })}
            />
          </DialogField>
          <DialogCheck
            text={t('sheetDlg.cf.outline')}
            testId="cf-format-border"
            checked={!!s.border}
            onChange={(on) => set({ border: on ? '000000' : null })}
          />
          {s.border && (
            <DialogField text={t('sheetDlg.cf.lineColor')} width={110}>
              <SheetColorDrop
                value={s.border}
                label={accelText(t('sheetDlg.cf.lineColor'))}
                testId="cf-format-line"
                onChange={(c) => set({ border: c ?? '000000' })}
              />
            </DialogField>
          )}
          <DialogField text={t('sheetDlg.cf.numFmt')} width={110}>
            <input
              data-testid="cf-format-number"
              list="cf-format-codes"
              placeholder={t('sheetDlg.cf.numFmtKeep')}
              spellCheck={false}
              value={code}
              onChange={(e) => set({ numFmt: e.target.value || null })}
            />
            <datalist id="cf-format-codes">
              {NUMBER_CODES.map((c) => (
                <option key={c} value={c} />
              ))}
            </datalist>
          </DialogField>
        </DialogGroup>
        <DialogGroup title={t('sheetDlg.cf.preview')}>
          <FormatPreview style={s} />
        </DialogGroup>
      </div>
    </Dialog>
  );
}
