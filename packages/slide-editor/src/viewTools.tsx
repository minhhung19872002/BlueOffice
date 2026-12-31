/**
 * View › Zoom, Grid Settings and Window: the zoom dialog of the slide, snapping to the grid and
 * its spacing, Switch Windows. Grid and guides are kept in the file (§19.2.2 View Properties),
 * aligning with other objects per browser.
 */
import type { CommandRegistry, useWindowTools } from '@blueoffice/editor';
import type { SetSlideViewProps, SlideCommand, SlideEditResult } from '@blueoffice/platform';
import { useTranslation } from '@blueoffice/i18n';
import { Dialog, type RibbonItem } from '@blueoffice/ui';
import { Check } from 'lucide-react';
import { useCallback, useMemo, useState } from 'react';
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

/** 0.083 inch, the grid of a file that does not say. */
export const GRID_DEFAULT: GridSettings = { snap: true, spacing: 6, smart: true };

const KEY = 'bo.slide.gridSettings';

function savedSmart(): boolean {
  try {
    return (JSON.parse(localStorage.getItem(KEY) ?? '{}') as { smart?: unknown }).smart !== false;
  } catch {
    return true;
  }
}

/** Drawing guides, points: vertical lines at `x`, horizontal ones at `y`. */
export interface GuideLines {
  x: number[];
  y: number[];
}

export interface ViewTools {
  grid: GridSettings;
  /** `showGuides` with it is one step to undo. */
  setGrid: (g: GridSettings, showGuides?: boolean) => void;
  showGuides: boolean;
  setShowGuides: (on: boolean) => void;
  /** `null`: the file has none, they are in the middle of the slide. */
  guides: GuideLines | null;
  setGuides: (g: GuideLines) => void;
  dialog: 'zoom' | 'grid' | null;
  setDialog: (d: 'zoom' | 'grid' | null) => void;
}

export function useViewTools(
  file: SlideEditResult['viewProps'],
  run: (cmd: SlideCommand) => Promise<SlideEditResult | null>,
): ViewTools {
  const [smart, setSmart] = useState(savedSmart);
  const [open, setDialog] = useState<ViewTools['dialog']>(null);
  // A deck that cannot be changed: the settings last while it is open.
  const [own, setOwn] = useState<SetSlideViewProps>({});
  const change = useCallback(
    (set: SetSlideViewProps) => {
      void run({ cmd: 'setViewProps', ...set }).then((r) =>
        setOwn((o) => (r && !r.error ? {} : { ...o, ...set })),
      );
    },
    [run],
  );
  const now = { ...file, ...own };
  const spacing = now.spacing ?? GRID_DEFAULT.spacing;
  const snap = now.snap ?? GRID_DEFAULT.snap;
  const showGuides = now.showGuides ?? false;
  // Every answer of the engine has its own copy: the same guides stay the same object.
  const guideKey = JSON.stringify(now.guides ?? null);
  return useMemo(
    () => ({
      grid: { spacing, snap, smart },
      setGrid: (g, show) => {
        setSmart(g.smart);
        try {
          localStorage.setItem(KEY, JSON.stringify({ smart: g.smart }));
        } catch {
          // Storage unavailable: the setting lasts for this session.
        }
        const set: SetSlideViewProps = {
          ...(Math.abs(g.spacing - spacing) > 0.001 && { spacing: g.spacing }),
          ...(g.snap !== snap && { snap: g.snap }),
          ...(show !== undefined && show !== showGuides && { showGuides: show }),
        };
        if (Object.keys(set).length > 0) change(set);
      },
      showGuides,
      setShowGuides: (on) => change({ showGuides: on }),
      guides: JSON.parse(guideKey) as GuideLines | null,
      setGuides: (guides) => change({ guides }),
      dialog: open,
      setDialog,
    }),
    [spacing, snap, smart, showGuides, guideKey, open, change],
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
  /** `null`: the slide fits its pane; `shown` is then what that comes to. A `range` is that of a
   *  view of several slides, where nothing is fitted. */
  zoom: { set: number | null; shown: number; range?: { min: number; max: number } };
  onZoom: (z: number | null) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const { min, max } = zoom.range ?? { min: 0.1, max: 4 };
  const now = Math.round(zoom.shown * 100);
  const [percent, setPercent] = useState(now);
  const [fit, setFit] = useState(zoom.set === null);
  const apply = () => {
    onZoom(fit ? null : Math.min(max, Math.max(min, percent / 100)));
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
          {!zoom.range && (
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
          )}
          {PRESETS.filter((p) => p <= max * 100).map((p) => (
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
          min={min * 100}
          max={max * 100}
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
  toggle: (k: 'grid') => void;
  onClose: () => void;
}) {
  const { t, i18n } = useTranslation();
  const [g, setG] = useState(tools.grid);
  const [shown, setShown] = useState({ grid: aids.grid, guides: aids.guides });
  const n = (v: number) => v.toLocaleString(i18n.language, { maximumFractionDigits: 3 });
  const part = PARTS.find((p) => Math.abs(72 / p - g.spacing) < 0.01);
  const metric = i18n.language.startsWith('vi');
  const apply = () => {
    tools.setGrid(g, shown.guides);
    if (shown.grid !== aids.grid) toggle('grid');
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
          min={metric ? 0.1 : 0.04}
          max={metric ? 5.08 : 2}
          step={metric ? 0.1 : 0.05}
          unit={metric ? 'cm' : '″'}
          onChange={(v) => {
            const pt = metric ? (v / 2.54) * 72 : v * 72;
            setG({ ...g, spacing: Math.min(144, Math.max(72 / 25.4, pt)) });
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
  zoom: { set: number | null; shown: number; range?: { min: number; max: number } };
  onZoom: (z: number | null) => void;
  aids: ViewAids;
  toggle: (k: 'grid') => void;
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
