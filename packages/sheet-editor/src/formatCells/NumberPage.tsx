import { useTranslation } from '@blueoffice/i18n';
import type { NumberSample, SheetHost } from '@blueoffice/platform';
import { DialogButton, DialogCheck, DialogField, DialogGroup, Spin } from '@blueoffice/ui';
import { useEffect, useMemo, useState } from 'react';
import styles from './formatCells.module.css';
import {
  BUILT_IN_CODES,
  CATEGORIES,
  FRACTION_TYPES,
  SPECIAL_TYPES,
  SYMBOLS,
  codeOf,
  negativeCodes,
  settingsOf,
  startSettings,
  typesOf,
  type Category,
  type FormatLanguage,
  type NumberSettings,
} from './numberFormats';

const COUNT = { suffix: '', per: 1, step: 1 };
/** What the lists show: a negative number, and an afternoon in March. */
const NEGATIVE = -1234.1;
const MOMENT = 40982.5625;

export interface SampleSource {
  host: SheetHost;
  sheet: number;
  row: number;
  col: number;
}

/** Shows values in number formats, asked from the engine. */
function useSamples(source: SampleSource, codes: readonly string[], value?: number) {
  const [out, setOut] = useState<{ key: string; list: NumberSample[] }>({ key: '', list: [] });
  const { host, sheet, row, col } = source;
  const key = codes.join('\n');
  useEffect(() => {
    if (!key) return;
    let live = true;
    host
      .exec<NumberSample[]>({
        cmd: 'numberSamples',
        sheet,
        row,
        col,
        items: key.split('\n').map((code) => (value === undefined ? { code } : { code, value })),
      })
      .then((list) => {
        if (live && list) setOut({ key, list });
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [host, sheet, row, col, key, value]);
  return out.key === key ? out.list : [];
}

/** `code` = `null`: the cells have different formats. */
export function NumberPage({
  source,
  code,
  customFormats,
  onChange,
  onDelete,
}: {
  source: SampleSource;
  code: string | null;
  customFormats: readonly string[];
  onChange: (code: string) => void;
  /** Takes an own format out of the workbook. */
  onDelete: (code: string) => void;
}) {
  const { t, i18n } = useTranslation();
  const own: FormatLanguage = i18n.language === 'vi-VN' ? 'vi-VN' : 'en-US';
  const [settings, setSettings] = useState<NumberSettings | null>(() =>
    code === null ? null : settingsOf(code, own),
  );
  const [language, setLanguage] = useState<FormatLanguage>(() =>
    settings &&
    (settings.category === 'date' || settings.category === 'time') &&
    !typesOf(settings.category, own).includes(settings.type)
      ? own === 'vi-VN'
        ? 'en-US'
        : 'vi-VN'
      : own,
  );
  /** The format of the cells when the page opened. */
  const [first] = useState(code);
  const category = settings?.category ?? null;
  const put = (next: NumberSettings) => {
    setSettings(next);
    onChange(codeOf(next));
  };
  const change = (p: Partial<NumberSettings>) => settings && put({ ...settings, ...p });
  const pickCategory = (c: Category) => {
    const next = startSettings(c);
    if (c === 'currency' || c === 'accounting') next.symbol = own === 'vi-VN' ? '₫' : '$';
    if (next.symbol === '₫') next.decimals = 0;
    if (c === 'custom') next.type = settings ? codeOf(settings) : 'General';
    else next.type = typesOf(c, language)[0] ?? '';
    put(next);
  };

  const [sample] = useSamples(source, settings ? [codeOf(settings)] : []);
  const withNegative = category === 'number' || category === 'currency';
  const negatives = settings && withNegative ? negativeCodes(settings) : [];
  const negativeSamples = useSamples(source, negatives, NEGATIVE);
  const listed = category === 'date' || category === 'time' ? typesOf(category, language) : [];
  const moments = useSamples(source, listed, MOMENT);
  const customCodes = useMemo(
    () => [...new Set([...BUILT_IN_CODES, ...customFormats])],
    [customFormats],
  );
  const named = category === 'fraction' ? FRACTION_TYPES : SPECIAL_TYPES;

  const decimals = settings && (
    <DialogField text={t('sheetDlg.fc.decimals')} width={110}>
      <Spin
        value={settings.decimals}
        onChange={(d) => change({ decimals: d })}
        unit={COUNT}
        max={30}
        testId="format-cells-decimals"
        label={t('sheetFc.decimals')}
      />
    </DialogField>
  );
  const symbol = settings && (
    <DialogField text={t('sheetDlg.fc.symbol')} width={110}>
      <select
        data-testid="format-cells-symbol"
        value={settings.symbol}
        onChange={(e) => change({ symbol: e.target.value })}
      >
        {SYMBOLS.map((s) => (
          <option key={s} value={s}>
            {s || t('sheetFc.none')}
          </option>
        ))}
      </select>
    </DialogField>
  );

  // A category without settings says what it does right under the sample.
  const beside = category === null || category === 'general' || category === 'text';
  const about = (
    <p className={beside ? `${styles.note} ${styles.beside}` : `${styles.note} ${styles.last}`}>
      {t(`sheetDlg.fc.about.${category ?? 'mixed'}`)}
    </p>
  );
  return (
    <>
      <div className={styles.columns}>
        <DialogField text={t('sheetDlg.fc.category')} above>
          <select
            size={12}
            className={`${styles.list} ${styles.categories}`}
            data-testid="format-cells-category"
            data-autofocus
            value={category ?? ''}
            onChange={(e) => pickCategory(e.target.value as Category)}
          >
            {CATEGORIES.map((c) => (
              <option key={c} value={c}>
                {t(`sheetFc.cat${c[0]!.toUpperCase()}${c.slice(1)}`)}
              </option>
            ))}
          </select>
        </DialogField>
        <div className={`${styles.stack} ${styles.grow}`}>
          <DialogGroup title={t('sheetFc.sample')}>
            <div
              className={styles.numberSample}
              data-testid="format-cells-sample"
              style={sample?.color ? { color: `#${sample.color}` } : undefined}
            >
              {sample?.text}
            </div>
          </DialogGroup>
          {beside && about}
          {(withNegative || category === 'accounting' || category === 'percentage') && decimals}
          {category === 'scientific' && decimals}
          {category === 'number' && settings && (
            <DialogCheck
              text={t('sheetDlg.fc.separator')}
              testId="format-cells-separator"
              checked={settings.separator}
              onChange={(separator) => change({ separator })}
            />
          )}
          {(category === 'currency' || category === 'accounting') && symbol}
          {withNegative && settings && (
            <DialogField text={t('sheetDlg.fc.negative')} above>
              <select
                size={4}
                className={styles.list}
                data-testid="format-cells-negative"
                value={settings.negative}
                onChange={(e) => change({ negative: Number(e.target.value) })}
              >
                {negatives.map((c, i) => (
                  <option key={c} value={i} className={i % 2 ? styles.red : undefined}>
                    {negativeSamples[i]?.text ?? c}
                  </option>
                ))}
              </select>
            </DialogField>
          )}
          {(category === 'date' || category === 'time') && settings && (
            <>
              <DialogField text={t('sheetDlg.fc.type')} above>
                <select
                  size={8}
                  className={styles.list}
                  data-testid="format-cells-type"
                  value={settings.type}
                  onChange={(e) => change({ type: e.target.value })}
                >
                  {listed.map((c, i) => (
                    <option key={c} value={c}>
                      {(i === 0 || c.startsWith('[$-F') ? '*' : '') + (moments[i]?.text ?? c)}
                    </option>
                  ))}
                </select>
              </DialogField>
              <DialogField text={t('sheetDlg.fc.locale')} above>
                <select
                  data-testid="format-cells-locale"
                  value={language}
                  onChange={(e) => {
                    const l = e.target.value as FormatLanguage;
                    setLanguage(l);
                    change({ type: typesOf(settings.category, l)[0] ?? '' });
                  }}
                >
                  <option value="vi-VN">{t('sheetDlg.fc.vietnamese')}</option>
                  <option value="en-US">{t('sheetDlg.fc.english')}</option>
                </select>
              </DialogField>
            </>
          )}
          {(category === 'fraction' || category === 'special') && settings && (
            <DialogField text={t('sheetDlg.fc.type')} above>
              <select
                size={9}
                className={styles.list}
                data-testid="format-cells-type"
                value={settings.type}
                onChange={(e) => change({ type: e.target.value })}
              >
                {named.map((x) => (
                  <option key={x.id} value={x.code}>
                    {t(`sheetDlg.fc.types.${x.id}`)}
                  </option>
                ))}
              </select>
            </DialogField>
          )}
          {category === 'custom' && settings && (
            <>
              <DialogField text={t('sheetDlg.fc.type')} above>
                <input
                  type="text"
                  data-testid="numfmt-code"
                  autoComplete="off"
                  spellCheck={false}
                  value={settings.type}
                  onChange={(e) => change({ type: e.target.value })}
                />
              </DialogField>
              <select
                size={9}
                className={styles.list}
                aria-label={t('sheetDlg.fc.codes')}
                data-testid="format-cells-codes"
                value={settings.type}
                onChange={(e) => change({ type: e.target.value })}
              >
                {customCodes.map((c) => (
                  <option key={c} value={c}>
                    {c}
                  </option>
                ))}
              </select>
              <div className={styles.under}>
                <DialogButton
                  text={t('sheetDlg.fc.delete')}
                  testId="format-cells-delete"
                  disabled={
                    !customFormats.includes(settings.type) || BUILT_IN_CODES.includes(settings.type)
                  }
                  onClick={() => {
                    // The cell keeps its format unless it is the one that goes.
                    const next = code !== null && first !== settings.type ? first : 'General';
                    change({ type: next ?? 'General' });
                    onDelete(settings.type);
                  }}
                />
              </div>
              {sample && !sample.valid && (
                <p className={styles.warn} role="alert">
                  {t('sheetDlg.fc.badCode')}
                </p>
              )}
            </>
          )}
        </div>
      </div>
      {!beside && about}
    </>
  );
}
