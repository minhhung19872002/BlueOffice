/**
 * Enclose Characters: one character (or two narrow ones, "10") in a ring, square, triangle or
 * diamond (an EQ field, ECMA-376 Part 1, §17.16.5.17). Opened on an enclosed character it changes
 * its frame or takes it away.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { EditCommand, EditResult, EncloseShape } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useEffect, useState } from 'react';
import styles from './Editor.module.css';

type Run = (cmd: EditCommand) => Promise<EditResult | null>;
type Style = 'none' | 'shrink' | 'enlarge';

const STYLES: readonly Style[] = ['none', 'shrink', 'enlarge'];
const SHAPES: readonly EncloseShape[] = ['circle', 'square', 'triangle', 'diamond'];

/** Outlines in a 24 × 24 box and the middle of the text in them. */
const OUTLINES: Record<EncloseShape, { d: string; y: number }> = {
  circle: { d: 'M23 12a11 11 0 1 1-22 0a11 11 0 1 1 22 0Z', y: 12 },
  square: { d: 'M1 1H23V23H1Z', y: 12 },
  triangle: { d: 'M12 1L23 23H1Z', y: 16 },
  diamond: { d: 'M12 1L23 12L12 23L1 12Z', y: 12 },
};

/** `value` cut to what fits in one frame: one character, or two narrow ones. */
export function encloseText(value: string): string {
  const [a = '', b = ''] = [...value.trim()];
  const narrow = (c: string) => /^[!-~]$/.test(c);
  return narrow(a) && narrow(b) ? a + b : a;
}

function Picture({ text, shape, style }: { text: string; shape: EncloseShape; style: Style }) {
  const o = OUTLINES[shape];
  return (
    <svg
      viewBox="0 0 24 24"
      width={style === 'enlarge' ? 64 : 44}
      aria-hidden
      data-testid="enclose-preview"
    >
      {style !== 'none' && <path d={o.d} fill="none" stroke="currentColor" />}
      <text
        x={12}
        y={style === 'none' ? 12 : o.y}
        fontSize={style === 'none' ? 20 : shape === 'circle' || shape === 'square' ? 13 : 9}
        fill="currentColor"
        textAnchor="middle"
        dominantBaseline="central"
      >
        {text}
      </text>
    </svg>
  );
}

export function EncloseDialog({ run, onClose }: { run: Run; onClose: () => void }) {
  const { t } = useTranslation();
  const [text, setText] = useState<string | null>(null);
  const [shape, setShape] = useState<EncloseShape>('circle');
  const [style, setStyle] = useState<Style>('shrink');
  useEffect(() => {
    let live = true;
    void run({ cmd: 'encloseInfo' }).then((r) => {
      if (!live) return;
      setText(r?.enclosed?.text ?? '');
      if (r?.enclosed?.shape) {
        setShape(r.enclosed.shape);
        setStyle(r.enclosed.enlarge ? 'enlarge' : 'shrink');
      }
    });
    return () => {
      live = false;
    };
  }, [run]);
  if (text === null) return null;
  const chosen = encloseText(text);
  const apply = () => {
    onClose();
    if (chosen) void run({ cmd: 'enclose', text: chosen, shape, style });
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('charFx.enclose.title')}
      width={380}
      testId="enclose-dialog"
      footer={
        <>
          <button type="button" className={styles.dialogButton} onClick={onClose}>
            {t('charFx.cancel')}
          </button>
          <button
            type="button"
            data-default
            className={styles.dialogPrimary}
            data-testid="enclose-ok"
            disabled={!chosen}
            onClick={apply}
          >
            {t('charFx.ok')}
          </button>
        </>
      }
    >
      <div className={styles.formGrid} style={{ gridTemplateColumns: 'minmax(0, 1fr)' }}>
        <label className={styles.field}>
          <span>{t('charFx.enclose.text')}</span>
          <input
            data-testid="enclose-text"
            value={text}
            onChange={(e) => setText(e.target.value)}
            onBlur={() => setText(chosen)}
          />
        </label>
        <label className={styles.field}>
          <span>{t('charFx.enclose.style')}</span>
          <select
            data-testid="enclose-style"
            value={style}
            onChange={(e) => setStyle(e.target.value as Style)}
          >
            {STYLES.map((s) => (
              <option key={s} value={s}>
                {t(`charFx.enclose.styles.${s}`)}
              </option>
            ))}
          </select>
        </label>
        <label className={styles.field}>
          <span>{t('charFx.enclose.shape')}</span>
          <select
            data-testid="enclose-shape"
            disabled={style === 'none'}
            value={shape}
            onChange={(e) => setShape(e.target.value as EncloseShape)}
          >
            {SHAPES.map((s) => (
              <option key={s} value={s}>
                {t(`charFx.enclose.shapes.${s}`)}
              </option>
            ))}
          </select>
        </label>
        <div className={styles.field} style={{ justifyContent: 'center', minHeight: 68 }}>
          <Picture text={chosen} shape={shape} style={style} />
        </div>
      </div>
    </Dialog>
  );
}
