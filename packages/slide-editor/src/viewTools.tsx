/**
 * View › Zoom, Grid Settings and Window: the zoom dialog of the slide, snapping to the grid and
 * its spacing, Switch Windows. The settings are kept per browser.
 */
import type { CommandRegistry, useWindowTools } from '@blueoffice/editor';
import { useTranslation } from '@blueoffice/i18n';
import { Dialog, type RibbonItem } from '@blueoffice/ui';
import { Check } from 'lucide-react';
import { useMemo, useState } from 'react';
import { snapTo } from './editing';
import { NumberField } from './format/fields';
import dialog from './officeFeel.module.css';
import type { ViewAids } from './ribbonTabs';
import styles from './viewTools.module.css';

export interface GridSettings {
  /** Moved and drawn objects land on the grid. */
  snap: boolean;
  /** Points between two lines. */
  spacing: number;
  /** Alignment with other objects while dragging. */
  smart: boolean;
}

/** 0.083 inch, what drawing has always snapped to here. */
export const GRID_DEFAULT: GridSettings = { snap: true, spacing: 6, smart: true };

const KEY = 'bo.slide.gridSettings';

function saved(): GridSettings {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? '{}') as Record<string, unknown>;
    return {
      snap: v.snap !== false,
      smart: v.smart !== false,
      spacing:
        typeof v.spacing === 'number' && v.spacing >= 1 && v.spacing <= 144
          ? v.spacing
          : GRID_DEFAULT.spacing,
    };
  } catch {
    return GRID_DEFAULT;
  }
}

export interface ViewTools {
  grid: GridSettings;
  setGrid: (g: GridSettings) => void;
  dialog: 'zoom' | 'grid' | null;
  setDialog: (d: 'zoom' | 'grid' | null) => void;
}

export function useViewTools(): ViewTools {
  const [grid, set] = useState(saved);
  const [open, setDialog] = useState<ViewTools['dialog']>(null);
  return useMemo(
    () => ({
      grid,
      setGrid: (g) => {
        set(g);
        try {
          localStorage.setItem(KEY, JSON.stringify(g));
        } catch {
          // Storage unavailable: the settings last for this session.
        }
      },
      dialog: open,
      setDialog,
    }),
    [grid, open],
  );
}

/** Register the commands of View; returns the unregister function. */
export function registerViewTools<S extends { hasDeck: boolean }>(
  reg: CommandRegistry<S>,
  tools: ViewTools,
  o: { cascade: () => void | Promise<void>; showNotes: () => void },
): () => void {
  const deck = (s: S) => s.hasDeck;
  const off = [
    reg.register({
      id: 'view.zoomDialog',
      isEnabled: deck,
      run: () => tools.setDialog('zoom'),
    }),
    reg.register({
      id: 'view.gridSettings',
      isEnabled: deck,
      run: () => tools.setDialog('grid'),
    }),
    reg.register({ id: 'window.cascade', run: () => o.cascade() }),
    reg.register({
      id: 'window.moveSplit',
      isEnabled: deck,
      // The notes splitter takes the arrow keys while it has the focus.
      run: () => {
        o.showNotes();
        requestAnimationFrame(() =>
          document.querySelector<HTMLElement>('[data-testid="notes-splitter"]')?.focus(),
        );
      },
    }),
  ];
  return () => off.forEach((f) => f());
}

/** How far a move of `box` goes so that its top left corner is on the grid. */
export function gridMove(
  box: { x: number; y: number },
  d: { dx: number; dy: number },
  step: number,
): { dx: number; dy: number } {
  const on = (from: number, by: number) =>
    by === 0 ? 0 : snapTo(from + by, step, step / 2) - from;
  return { dx: on(box.x, d.dx), dy: on(box.y, d.dy) };
}

// ---------------------------------------------------------------------------- Dialogs

function Buttons({ onOk, onClose }: { onOk: () => void; onClose: () => void }) {
  const { t } = useTranslation();
  return (
    <>
      <button
        type="button"
        className={dialog.dialogButton}
        data-testid="view-dialog-ok"
        onClick={onOk}
      >
        {t('slideFeel.ok')}
      </button>
      <button type="button" className={dialog.dialogButton} onClick={onClose}>
        {t('slideFeel.cancel')}
      </button>
    </>
  );
}

const PRESETS = [400, 200, 100, 66, 50, 33] as const;

function ZoomSlideDialog({
  zoom,
  onZoom,
  onClose,
}: {
  /** `null`: the slide fits its pane; `shown` is then what that comes to. */
  zoom: { set: number | null; shown: number };
  onZoom: (z: number | null) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const now = Math.round(zoom.shown * 100);
  const [percent, setPercent] = useState(now);
  const [fit, setFit] = useState(zoom.set === null);
  const apply = () => {
    onZoom(fit ? null : Math.min(4, Math.max(0.1, percent / 100)));
    onClose();
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('zoomDialog.title')}
      testId="slide-zoom-dialog"
      width={280}
      footer={<Buttons onOk={apply} onClose={onClose} />}
    >
      <div className={styles.columns}>
        <div role="radiogroup" aria-label={t('zoomDialog.zoomTo')} className={styles.radios}>
          <label>
            <input
              type="radio"
              name="slide-zoom"
              data-testid="slide-zoom-fit"
              checked={fit}
              onChange={() => setFit(true)}
            />
            {t('slideView.fit')}
          </label>
          {PRESETS.map((p) => (
            <label key={p}>
              <input
                type="radio"
                name="slide-zoom"
                data-testid={`slide-zoom-${p}`}
                checked={!fit && percent === p}
                onChange={() => {
                  setFit(false);
                  setPercent(p);
                }}
              />
              {`${p}%`}
            </label>
          ))}
        </div>
        <NumberField
          id="slide-zoom-percent"
          label={t('zoomDialog.percent')}
          value={percent}
          min={10}
          max={400}
          unit="%"
          onChange={(v) => {
            setFit(false);
            setPercent(Math.round(v));
          }}
        />
      </div>
    </Dialog>
  );
}

/** Lines per inch, in the terms the list shows. */
const PARTS = [24, 16, 12, 10, 8, 6, 5, 4, 3, 2, 1] as const;

function GridDialog({
  tools,
  aids,
  toggle,
  onClose,
}: {
  tools: ViewTools;
  aids: ViewAids;
  toggle: (k: 'grid' | 'guides') => void;
  onClose: () => void;
}) {
  const { t, i18n } = useTranslation();
  const [g, setG] = useState(tools.grid);
  const [shown, setShown] = useState({ grid: aids.grid, guides: aids.guides });
  const n = (v: number) => v.toLocaleString(i18n.language, { maximumFractionDigits: 3 });
  const part = PARTS.find((p) => Math.abs(72 / p - g.spacing) < 0.01);
  const metric = i18n.language.startsWith('vi');
  const apply = () => {
    tools.setGrid(g);
    if (shown.grid !== aids.grid) toggle('grid');
    if (shown.guides !== aids.guides) toggle('guides');
    onClose();
  };
  const check = (id: string, label: string, on: boolean, set: (on: boolean) => void) => (
    <label className={styles.check}>
      <input
        type="checkbox"
        data-testid={id}
        checked={on}
        onChange={(e) => set(e.target.checked)}
      />
      {label}
    </label>
  );
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('slideView.gridTitle')}
      testId="grid-dialog"
      width={340}
      footer={<Buttons onOk={apply} onClose={onClose} />}
    >
      <fieldset className={styles.group}>
        <legend>{t('slideView.snapTo')}</legend>
        {check('grid-snap', t('slideView.snapGrid'), g.snap, (snap) => setG({ ...g, snap }))}
      </fieldset>
      <fieldset className={styles.group}>
        <legend>{t('slideView.grid')}</legend>
        <label className={styles.row}>
          <span>{t('slideView.spacing')}</span>
          <select
            data-testid="grid-spacing"
            value={part ?? ''}
            onChange={(e) => e.target.value && setG({ ...g, spacing: 72 / Number(e.target.value) })}
          >
            {PARTS.map((p) => (
              <option key={p} value={p}>
                {metric
                  ? t('slideView.cm', { value: n(2.54 / p) })
                  : p === 1
                    ? t('slideView.inch', { value: 1 })
                    : t('slideView.inch', { value: `1/${p}` })}
              </option>
            ))}
            <option value="">{t('slideView.custom')}</option>
          </select>
        </label>
        <NumberField
          id="grid-spacing-value"
          label={t('slideView.spacingValue')}
          value={Math.round((metric ? (g.spacing / 72) * 2.54 : g.spacing / 72) * 1000) / 1000}
          min={metric ? 0.04 : 0.014}
          max={metric ? 5.08 : 2}
          step={metric ? 0.1 : 0.05}
          unit={metric ? 'cm' : '″'}
          onChange={(v) => {
            const pt = metric ? (v / 2.54) * 72 : v * 72;
            setG({ ...g, spacing: Math.min(144, Math.max(1, pt)) });
          }}
        />
        {check('grid-show', t('slideView.showGrid'), shown.grid, (grid) =>
          setShown({ ...shown, grid }),
        )}
      </fieldset>
      <fieldset className={styles.group}>
        <legend>{t('slideView.guides')}</legend>
        {check('grid-guides', t('slideView.showGuides'), shown.guides, (guides) =>
          setShown({ ...shown, guides }),
        )}
        {check('grid-smart', t('slideView.smart'), g.smart, (smart) => setG({ ...g, smart }))}
      </fieldset>
      <button
        type="button"
        className={dialog.dialogButton}
        data-testid="grid-reset"
        onClick={() => setG(GRID_DEFAULT)}
      >
        {t('slideView.reset')}
      </button>
    </Dialog>
  );
}

export function ViewDialogs({
  tools,
  zoom,
  onZoom,
  aids,
  toggle,
}: {
  tools: ViewTools;
  zoom: { set: number | null; shown: number };
  onZoom: (z: number | null) => void;
  aids: ViewAids;
  toggle: (k: 'grid' | 'guides') => void;
}) {
  const close = () => tools.setDialog(null);
  if (tools.dialog === 'zoom')
    return <ZoomSlideDialog zoom={zoom} onZoom={onZoom} onClose={close} />;
  if (tools.dialog === 'grid')
    return <GridDialog tools={tools} aids={aids} toggle={toggle} onClose={close} />;
  return null;
}

// ---------------------------------------------------------------------------- Switch Windows

type WindowTools = ReturnType<typeof useWindowTools>;

/** The open windows of the app: this one checked, the others come to the front. */
export function windowItems(
  tools: Pick<WindowTools, 'peers' | 'switchTo'>,
  title: string,
  untitled: string,
): RibbonItem[] {
  const one = (id: string, n: number, name: string, checked: boolean, run: () => void) => ({
    id,
    label: `${n} ${name || untitled}`,
    size: 'small' as const,
    checked,
    enabled: true,
    onSelect: run,
  });
  return [
    one('window.self', 1, title, true, () => undefined),
    ...tools.peers.map((p, i) =>
      one(`window.peer.${p.id}`, i + 2, p.title, false, () => tools.switchTo(p.id)),
    ),
  ];
}

export function WindowList({
  label,
  windows,
  close,
}: {
  label: string;
  windows: RibbonItem[];
  close: () => void;
}) {
  return (
    <div className={styles.windows} role="menu" aria-label={label}>
      {windows.map((w) => (
        <button
          key={w.id}
          type="button"
          role="menuitemradio"
          aria-checked={!!w.checked}
          data-command={w.id}
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => {
            close();
            w.onSelect();
          }}
        >
          {w.checked ? (
            <Check size={14} aria-hidden="true" />
          ) : (
            <span style={{ width: 14 }} aria-hidden="true" />
          )}
          <span>{w.label}</span>
        </button>
      ))}
    </div>
  );
}
