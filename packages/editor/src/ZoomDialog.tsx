import { useTranslation } from '@blueoffice/i18n';
import {
  Dialog,
  DialogButtons,
  DialogField,
  DialogGroup,
  Icon,
  Spin,
  type SpinUnit,
} from '@blueoffice/ui';
import { useEffect, useRef, useState } from 'react';
import own from './ZoomDialog.module.css';

/** What the Zoom dialog sets: a percentage, the width of the page or its text, or whole pages. */
export type ZoomChoice =
  | { kind: 'percent'; zoom: number }
  | { kind: 'pageWidth' }
  | { kind: 'textWidth' }
  | { kind: 'pages'; across: number; down: number };

const PRESETS = [200, 100, 75] as const;
const FITS = ['pageWidth', 'textWidth', 'onePage'] as const;
const PERCENT: SpinUnit = { suffix: '%', per: 1, step: 1 };
/** Most pages of Many pages: rows and pages in one. */
const [ROWS, COLUMNS] = [2, 4];

/** Sheets to the right and down an arrow key goes. */
const STEPS: Partial<Record<string, readonly [number, number]>> = {
  ArrowRight: [1, 0],
  ArrowLeft: [-1, 0],
  ArrowDown: [0, 1],
  ArrowUp: [0, -1],
};

function focusSheet(grid: HTMLElement | null, across: number, down: number) {
  grid?.querySelector<HTMLElement>(`[data-pages="${across}x${down}"]`)?.focus();
}

/** The picture under Many pages: it drops the sheets to choose from. */
function ManyPages({
  value,
  onPick,
}: {
  value: { across: number; down: number };
  onPick: (across: number, down: number) => void;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  /** The sheets up to here are marked: the pointer or the focus is on it. */
  const [over, setOver] = useState(value);
  const root = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const grid = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return undefined;
    focusSheet(grid.current, value.across, value.down);
    const down = (e: MouseEvent) => {
      if (!root.current?.contains(e.target as Node)) setOpen(false);
    };
    // Before the dialog sees it: Esc closes the sheets alone.
    const key = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      e.stopPropagation();
      setOpen(false);
      button.current?.focus();
    };
    window.addEventListener('mousedown', down, true);
    window.addEventListener('keydown', key, true);
    return () => {
      window.removeEventListener('mousedown', down, true);
      window.removeEventListener('keydown', key, true);
    };
  }, [open, value]);
  return (
    <div className={own.many} ref={root}>
      <button
        ref={button}
        type="button"
        className={own.picture}
        aria-label={t('zoomDialog.manyPages').replace(/[&:]/g, '')}
        aria-haspopup="true"
        aria-expanded={open}
        data-testid="zoom-many"
        onClick={() => {
          setOver(value);
          setOpen(!open);
        }}
      >
        <Icon name="doc.multiplePages" size={32} />
        <svg viewBox="0 0 8 5" width="8" height="5" aria-hidden="true">
          <path d="M0 0h8L4 5z" fill="currentColor" />
        </svg>
      </button>
      {open && (
        <div
          ref={grid}
          className={own.pages}
          role="group"
          aria-label={t('zoomDialog.manyPages').replace(/[&:]/g, '')}
          onKeyDown={(e) => {
            const step = STEPS[e.key];
            if (!step) return;
            e.preventDefault();
            focusSheet(grid.current, over.across + step[0], over.down + step[1]);
          }}
        >
          {Array.from({ length: ROWS * COLUMNS }, (_, i) => {
            const [across, down] = [(i % COLUMNS) + 1, Math.floor(i / COLUMNS) + 1];
            const label = t('zoomDialog.pagesOf', { across, down });
            return (
              <button
                key={i}
                type="button"
                data-pages={`${across}x${down}`}
                data-on={(across <= over.across && down <= over.down) || undefined}
                aria-label={label}
                tabIndex={across === over.across && down === over.down ? 0 : -1}
                onFocus={() => setOver({ across, down })}
                onMouseEnter={() => setOver({ across, down })}
                onClick={() => {
                  onPick(across, down);
                  setOpen(false);
                  button.current?.focus();
                }}
              />
            );
          })}
          <span aria-hidden="true">{t('zoomDialog.pagesOf', over)}</span>
        </div>
      )}
    </div>
  );
}

/** View › Zoom (and the status bar percentage). */
export function ZoomDialog({
  zoom,
  onApply,
  onClose,
}: {
  zoom: number;
  onApply: (choice: ZoomChoice) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const now = Math.round(zoom * 100);
  const [percent, setPercent] = useState(now);
  const [choice, setChoice] = useState<string>(
    PRESETS.some((p) => p === now) ? String(now) : 'custom',
  );
  const [many, setMany] = useState({ across: 2, down: 1 });
  const apply = () => {
    onClose();
    if (choice === 'pageWidth' || choice === 'textWidth') onApply({ kind: choice });
    else if (choice === 'onePage') onApply({ kind: 'pages', across: 1, down: 1 });
    else if (choice === 'manyPages') onApply({ kind: 'pages', ...many });
    else onApply({ kind: 'percent', zoom: percent / 100 });
  };
  const radio = (id: string, label: string) => (
    <DialogField key={id} text={label} reverse>
      <input
        type="radio"
        name="zoom-choice"
        data-testid={`zoom-${id}`}
        data-autofocus={choice === id || undefined}
        checked={choice === id}
        onChange={() => {
          setChoice(id);
          if (/^\d+$/.test(id)) setPercent(Number(id));
        }}
      />
    </DialogField>
  );
  return (
    <Dialog
      open
      dense
      width={360}
      onOpenChange={(o) => !o && onClose()}
      title={t('zoomDialog.title')}
      testId="zoom-dialog"
      footer={<DialogButtons testId="zoom-ok" onOk={apply} onCancel={onClose} />}
    >
      <DialogGroup title={t('zoomDialog.zoomTo')}>
        <div className={own.columns} role="radiogroup" aria-label={t('zoomDialog.zoomTo')}>
          <div className={own.rows}>{PRESETS.map((p) => radio(String(p), `${p}%`))}</div>
          <div className={own.rows}>{FITS.map((f) => radio(f, t(`zoomDialog.${f}`)))}</div>
          <div className={own.rows}>
            {radio('manyPages', t('zoomDialog.manyPages'))}
            <ManyPages
              value={many}
              onPick={(across, down) => {
                setChoice('manyPages');
                setMany({ across, down });
              }}
            />
          </div>
        </div>
        <DialogField text={t('zoomDialog.percent')}>
          <Spin
            value={percent}
            unit={PERCENT}
            min={10}
            max={500}
            testId="zoom-percent"
            onChange={(p) => {
              setPercent(p);
              setChoice('custom');
            }}
          />
        </DialogField>
      </DialogGroup>
    </Dialog>
  );
}
