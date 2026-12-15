import { useTranslation } from '@blueoffice/i18n';
import type { BorderPen, EditCommand, EditResult } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useState } from 'react';
import styles from './Editor.module.css';

type Run = (cmd: EditCommand) => Promise<EditResult | null>;
type Setting = 'none' | 'box' | 'shadow' | 'custom';
type Edge = 'top' | 'bottom' | 'left' | 'right' | 'between';

/** §17.18.2 ST_Border styles offered by the dialog. */
const STYLES = ['single', 'double', 'dotted', 'dashed', 'thick', 'thinThickSmallGap', 'wave'];
/** Line widths in eighths of a point (§17.3.4 sz): ¼ … 6 pt. */
const WIDTHS = [2, 4, 6, 8, 12, 18, 24, 36, 48];
const EDGES: Edge[] = ['top', 'bottom', 'left', 'right', 'between'];

const cssStyle = (s: string) =>
  s === 'double' || s === 'thinThickSmallGap'
    ? 'double'
    : s === 'dotted'
      ? 'dotted'
      : s === 'dashed'
        ? 'dashed'
        : 'solid';

/**
 * Home › Paragraph › Borders › Borders and Shading: exact paragraph borders
 * (§17.3.1.24 pBdr) and fill (§17.3.1.31 shd) of the selected paragraphs.
 */
export function ParagraphBordersDialog({ run, onClose }: { run: Run; onClose: () => void }) {
  const { t } = useTranslation();
  const [tab, setTab] = useState<'borders' | 'shading'>('borders');
  const [setting, setSetting] = useState<Setting>('box');
  const [style, setStyle] = useState('single');
  const [width, setWidth] = useState(4);
  const [color, setColor] = useState('000000');
  const [auto, setAuto] = useState(true);
  const [edges, setEdges] = useState<Record<Edge, boolean>>({
    top: true,
    bottom: true,
    left: true,
    right: true,
    between: false,
  });
  const [fill, setFill] = useState('FFFF00');
  const [fillOn, setFillOn] = useState(false);
  const [fillTouched, setFillTouched] = useState(false);

  const pick = (s: Setting) => {
    setSetting(s);
    if (s === 'box' || s === 'shadow') {
      setEdges({ top: true, bottom: true, left: true, right: true, between: false });
    }
  };
  const pen = (): BorderPen => ({
    style: style === 'thick' ? 'thick' : style,
    size: width,
    color: auto ? null : color,
    shadow: setting === 'shadow' || undefined,
  });
  const shown = (e: Edge) => setting !== 'none' && edges[e];

  const apply = async () => {
    const p = pen();
    const at = (e: Edge) => (shown(e) ? p : null);
    await run({
      cmd: 'formatParagraph',
      format: {
        kind: 'setBorders',
        top: at('top'),
        bottom: at('bottom'),
        left: at('left'),
        right: at('right'),
        between: at('between'),
      },
    });
    if (fillTouched) {
      await run({ cmd: 'formatParagraph', format: { kind: 'shading', hex: fillOn ? fill : null } });
    }
    onClose();
  };

  const line = (e: Edge) =>
    shown(e)
      ? `${Math.max(1, Math.round(width / 4))}px ${cssStyle(style)} #${auto ? '000000' : color}`
      : '1px dashed transparent';

  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('paragraphBordersDialog.title')}
      testId="paragraph-borders-dialog"
      width={520}
      footer={
        <>
          <button type="button" className={styles.dialogButton} onClick={onClose}>
            {t('security.cancel')}
          </button>
          <button
            type="button"
            className={styles.dialogPrimary}
            data-testid="paragraph-borders-ok"
            onClick={() => void apply()}
          >
            {t('listDialog.ok')}
          </button>
        </>
      }
    >
      <div role="tablist" className={styles.fieldset}>
        {(['borders', 'shading'] as const).map((k) => (
          <button
            key={k}
            type="button"
            role="tab"
            aria-selected={tab === k}
            data-testid={`pb-tab-${k}`}
            className={styles.dialogButton}
            onClick={() => setTab(k)}
          >
            {t(`paragraphBordersDialog.${k}`)}
          </button>
        ))}
      </div>
      {tab === 'borders' ? (
        <div role="tabpanel" className={styles.bordersDialog}>
          <div role="radiogroup" aria-label={t('paragraphBordersDialog.setting')}>
            {(['none', 'box', 'shadow', 'custom'] as const).map((s) => (
              <label key={s} className={styles.field}>
                <input
                  type="radio"
                  name="pb-setting"
                  data-testid={`pb-setting-${s}`}
                  checked={setting === s}
                  onChange={() => pick(s)}
                />
                {t(`paragraphBordersDialog.settings.${s}`)}
              </label>
            ))}
          </div>
          <div className={styles.formGrid}>
            <label className={styles.field}>
              <span>{t('paragraphBordersDialog.style')}</span>
              <select
                data-testid="pb-style"
                value={style}
                onChange={(e) => {
                  setStyle(e.target.value);
                  if (setting === 'none') pick('box');
                }}
              >
                {STYLES.map((s) => (
                  <option key={s} value={s}>
                    {t(`paragraphBordersDialog.styles.${s}`)}
                  </option>
                ))}
              </select>
            </label>
            <label className={styles.field}>
              <span>{t('paragraphBordersDialog.width')}</span>
              <select
                data-testid="pb-width"
                value={String(width)}
                onChange={(e) => setWidth(Number(e.target.value))}
              >
                {WIDTHS.map((w) => (
                  <option key={w} value={String(w)}>
                    {`${w / 8} pt`}
                  </option>
                ))}
              </select>
            </label>
            <label className={styles.field}>
              <span>{t('paragraphBordersDialog.color')}</span>
              <input
                type="color"
                data-testid="pb-color"
                value={`#${color}`}
                onChange={(e) => {
                  setColor(e.target.value.slice(1).toUpperCase());
                  setAuto(false);
                }}
              />
            </label>
            <label className={styles.field}>
              <input
                type="checkbox"
                data-testid="pb-auto"
                checked={auto}
                onChange={(e) => setAuto(e.target.checked)}
              />
              {t('paragraphBordersDialog.automatic')}
            </label>
          </div>
          <div className={styles.bordersPreview}>
            <div
              className={styles.bordersSample}
              data-testid="pb-preview"
              style={{
                borderTop: line('top'),
                borderBottom: line('bottom'),
                borderLeft: line('left'),
                borderRight: line('right'),
                boxShadow: setting === 'shadow' ? '3px 3px 0 #888' : 'none',
                background: fillOn ? `#${fill}` : 'transparent',
              }}
            >
              <span />
              <span style={{ borderTop: line('between') }} />
            </div>
            <div className={styles.bordersEdges}>
              {EDGES.map((e) => (
                <label key={e} className={styles.field}>
                  <input
                    type="checkbox"
                    data-testid={`pb-edge-${e}`}
                    checked={edges[e]}
                    disabled={setting === 'none'}
                    onChange={(ev) => {
                      setEdges((s) => ({ ...s, [e]: ev.target.checked }));
                      setSetting('custom');
                    }}
                  />
                  {t(`paragraphBordersDialog.edges.${e}`)}
                </label>
              ))}
            </div>
          </div>
        </div>
      ) : (
        <div role="tabpanel" className={styles.formGrid}>
          <label className={styles.field}>
            <input
              type="checkbox"
              data-testid="pb-fill-on"
              checked={fillOn}
              onChange={(e) => {
                setFillOn(e.target.checked);
                setFillTouched(true);
              }}
            />
            {t('paragraphBordersDialog.fill')}
          </label>
          <label className={styles.field}>
            <span>{t('paragraphBordersDialog.color')}</span>
            <input
              type="color"
              data-testid="pb-fill"
              value={`#${fill}`}
              onChange={(e) => {
                setFill(e.target.value.slice(1).toUpperCase());
                setFillOn(true);
                setFillTouched(true);
              }}
            />
          </label>
        </div>
      )}
    </Dialog>
  );
}
