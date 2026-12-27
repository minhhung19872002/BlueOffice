import { useTranslation } from '@blueoffice/i18n';
import { DialogCheck, DialogField, DialogGroup } from '@blueoffice/ui';
import { useContext, useState } from 'react';
import { SheetFontsContext, useThemeFontNames } from '../fontBoxes';
import { SHEET_FONT_SIZES } from '../homeFormat';
import type { PageProps } from './FormatCellsDialog';
import styles from './formatCells.module.css';
import { ComboList, Sample } from './parts';
import { hexOf, SheetColorDrop } from '../themeColor';

const STYLES = ['regular', 'italic', 'bold', 'boldItalic'] as const;
const UNDERLINES: readonly [string, string][] = [
  ['none', 'ulNone'],
  ['single', 'ulSingle'],
  ['double', 'ulDouble'],
  ['singleAccounting', 'ulSingleAcc'],
  ['doubleAccounting', 'ulDoubleAcc'],
];

export function FontPage({ get, set, state }: PageProps) {
  const { t } = useTranslation();
  const name = get('fontName');
  const size = get('fontSize');
  const [bold, italic] = [get('bold'), get('italic')];
  const style =
    bold === null || italic === null ? null : STYLES[(bold ? 2 : 0) + (italic ? 1 : 0)]!;
  const underline = get('underline');
  const strike = get('strike');
  const vert = get('vertAlign');
  const color = get('fontColor');
  const fonts = useContext(SheetFontsContext);
  const theme = useThemeFontNames();
  const [sizeText, setSizeText] = useState<string | null>(null);
  const [normalName, normalSize, normalColor] = state.normalFont;
  const normal =
    name === normalName &&
    size === normalSize &&
    style === 'regular' &&
    underline === 'none' &&
    strike === false &&
    vert === 'baseline' &&
    (color === '' || color === normalColor);
  const line = [
    underline && underline !== 'none' ? 'underline' : '',
    strike ? 'line-through' : '',
  ].join(' ');
  return (
    <>
      <div className={styles.columns}>
        <DialogGroup title={t('sheetFc.font')} className={styles.stack}>
          <ComboList
            label={t('sheetFc.font')}
            testId="format-cells-font"
            width={210}
            text={name ?? ''}
            value={name}
            options={[...theme.names, ...fonts].map((f) => ({ value: f, label: f }))}
            onText={(v) => set({ fontScheme: undefined, ...theme.patch(v) })}
            onPick={(v) => set({ fontScheme: undefined, ...theme.patch(v) })}
          />
        </DialogGroup>
        <DialogGroup title={t('sheetFc.fontStyle')} className={styles.stack}>
          <ComboList
            label={t('sheetFc.fontStyle')}
            testId="format-cells-style"
            width={120}
            readOnly
            text={style ? t(`sheetFc.${style}`) : ''}
            value={style}
            options={STYLES.map((s) => ({ value: s, label: t(`sheetFc.${s}`) }))}
            onPick={(s) => set({ bold: s.startsWith('bold'), italic: /italic/i.test(s) })}
          />
        </DialogGroup>
        <DialogGroup title={t('sheetFc.size')} className={styles.stack}>
          <ComboList
            label={t('sheetFc.size')}
            testId="format-cells-size"
            width={70}
            text={sizeText ?? (size === null ? '' : String(size))}
            value={size === null ? null : String(size)}
            options={SHEET_FONT_SIZES.map((s) => ({ value: String(s), label: String(s) }))}
            onText={(s) => {
              setSizeText(s);
              const n = Number(s.replace(',', '.'));
              if (n >= 1 && n <= 409) set({ fontSize: n });
            }}
            onPick={(s) => {
              setSizeText(null);
              set({ fontSize: Number(s) });
            }}
          />
        </DialogGroup>
      </div>
      <div className={styles.columns}>
        <DialogField text={t('sheetDlg.fc.underline')} above>
          <select
            data-testid="format-cells-underline"
            value={underline ?? 'mixed'}
            onChange={(e) => set({ underline: e.target.value })}
          >
            {underline === null && <option value="mixed" />}
            {UNDERLINES.map(([id, key]) => (
              <option key={id} value={id}>
                {t(`sheetFc.${key}`)}
              </option>
            ))}
          </select>
        </DialogField>
        <DialogField text={t('sheetDlg.fc.color')} above>
          <SheetColorDrop
            value={color || null}
            mixed={color === null}
            onChange={(c) => set({ fontColor: c ?? '' })}
            testId="format-cells-color"
            label={t('sheetFc.color')}
          />
        </DialogField>
        <div className={styles.last}>
          <DialogCheck
            text={t('sheetDlg.fc.normalFont')}
            testId="format-cells-normal"
            checked={normal}
            onChange={(on) => {
              if (!on) return;
              setSizeText(null);
              set({
                fontName: normalName,
                fontScheme: undefined,
                fontSize: normalSize,
                bold: false,
                italic: false,
                underline: 'none',
                strike: false,
                vertAlign: 'baseline',
                fontColor: '',
              });
            }}
          />
        </div>
      </div>
      <div className={styles.columns}>
        <DialogGroup title={t('sheetFc.effects')}>
          <DialogCheck
            text={t('sheetDlg.fc.strike')}
            testId="format-cells-strike"
            checked={strike}
            onChange={(on) => set({ strike: on })}
          />
          <DialogCheck
            text={t('sheetDlg.fc.superscript')}
            testId="format-cells-superscript"
            checked={vert === null ? null : vert === 'superscript'}
            onChange={(on) => set({ vertAlign: on ? 'superscript' : 'baseline' })}
          />
          <DialogCheck
            text={t('sheetDlg.fc.subscript')}
            testId="format-cells-subscript"
            checked={vert === null ? null : vert === 'subscript'}
            onChange={(on) => set({ vertAlign: on ? 'subscript' : 'baseline' })}
          />
        </DialogGroup>
        <div className={styles.grow}>
          <DialogGroup title={t('sheetFc.preview')}>
            <Sample testId="format-cells-preview">
              <span
                style={{
                  fontFamily: name ?? undefined,
                  fontSize: `${Math.min(36, size ?? normalSize)}pt`,
                  fontWeight: bold ? 700 : 400,
                  fontStyle: italic ? 'italic' : 'normal',
                  color: color ? `#${hexOf(color)}` : '#000',
                  textDecorationLine: line.trim() || 'none',
                  textDecorationStyle: underline?.startsWith('double') ? 'double' : 'solid',
                }}
              >
                {vert === 'superscript' ? (
                  <sup>AaBbCcYyZz</sup>
                ) : vert === 'subscript' ? (
                  <sub>AaBbCcYyZz</sub>
                ) : (
                  'AaBbCcYyZz'
                )}
              </span>
            </Sample>
          </DialogGroup>
        </div>
      </div>
    </>
  );
}
