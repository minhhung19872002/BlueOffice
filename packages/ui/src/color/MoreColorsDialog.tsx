import { useMemo, useState, type KeyboardEvent, type PointerEvent } from 'react';
import { Dialog } from '../Dialog';
import { DialogButtons, DialogTabs, Spin, type SpinUnit } from '../DialogParts';
import styles from './color.module.css';
import {
  colorName,
  hslToRgb,
  parseHex,
  rgbToHsl,
  toHex,
  toRgb,
  type Hsl,
  type Rgb,
  type Translate,
} from './colorModel';
import { closeMoreColors, useMoreColorsRequest, type MoreColorsRequest } from './colorState';

const COUNT: SpinUnit = { suffix: '', per: 1, step: 1 };
/** Rings of the honeycomb around its white centre. */
const RINGS = 6;
const CELL = 9;

interface Cell {
  rgb: string;
  row: number;
  x: number;
  y: number;
}

/** Hexagon of colours: the hue goes round, the lightness falls from the centre to the edge. */
function honeycomb(): Cell[] {
  const cells: Cell[] = [];
  for (let r = -RINGS; r <= RINGS; r++) {
    for (let q = Math.max(-RINGS, -r - RINGS); q <= Math.min(RINGS, -r + RINGS); q++) {
      const x = q + r / 2;
      const y = (r * Math.sqrt(3)) / 2;
      const ring = Math.max(Math.abs(q), Math.abs(r), Math.abs(q + r));
      const hue = (Math.atan2(y, x) / (2 * Math.PI) + 1) % 1;
      const l = ring === 0 ? 1 : 0.96 - (ring / RINGS) * 0.7;
      cells.push({ rgb: toHex(hslToRgb([hue, ring === 0 ? 0 : 1, l])), row: r + RINGS, x, y });
    }
  }
  return cells;
}

/** Greys from white to black, in two rows under the honeycomb. */
const GRAYS = Array.from({ length: 16 }, (_, i) => {
  const v = 255 - i * 17;
  return toHex([v, v, v]);
});

const hexagon = (x: number, y: number) =>
  Array.from({ length: 6 }, (_, i) => {
    const a = (Math.PI / 3) * i + Math.PI / 6;
    return `${(x + CELL * Math.cos(a)).toFixed(2)},${(y + CELL * Math.sin(a)).toFixed(2)}`;
  }).join(' ');

/** Page Standard: a honeycomb of colours and a scale of greys. */
function StandardPage({
  t,
  value,
  onChange,
}: {
  t: Translate;
  value: string;
  onChange: (rgb: string) => void;
}) {
  const cells = useMemo<Cell[]>(() => {
    const dx = CELL * Math.sqrt(3);
    const bees = honeycomb().map((c) => ({ ...c, x: 122 + c.x * dx, y: 98 + c.y * dx }));
    const grays = GRAYS.map((rgb, i) => ({
      rgb,
      row: 2 * RINGS + 1 + Math.floor(i / 8),
      x: 122 + ((i % 8) - 3.75 + (i >= 8 ? 0.5 : 0)) * dx,
      y: 213 + Math.floor(i / 8) * CELL * 1.5,
    }));
    return [...bees, ...grays];
  }, []);
  const at = cells.findIndex((c) => c.rgb === value);
  const stop = at < 0 ? Math.floor((cells.length - GRAYS.length) / 2) : at;
  const move = (e: KeyboardEvent<SVGElement>, i: number) => {
    const from = cells[i]!;
    let to = i;
    if (e.key === 'ArrowLeft') to = i - 1;
    else if (e.key === 'ArrowRight') to = i + 1;
    else if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
      const row = from.row + (e.key === 'ArrowDown' ? 1 : -1);
      let best = Infinity;
      cells.forEach((c, k) => {
        const d = Math.abs(c.x - from.x);
        if (c.row === row && d < best) [best, to] = [d, k];
      });
    } else if (e.key !== ' ') return;
    e.preventDefault();
    const cell = cells[to];
    if (!cell) return;
    onChange(cell.rgb);
    e.currentTarget.parentElement?.querySelector<SVGElement>(`[data-cell="${to}"]`)?.focus();
  };
  return (
    <svg
      className={styles.honeycomb}
      viewBox="0 0 244 240"
      width="244"
      height="240"
      role="radiogroup"
      aria-label={t('colorPicker.colors')}
    >
      {cells.map((c, i) => (
        <polygon
          key={i}
          points={hexagon(c.x, c.y)}
          fill={`#${c.rgb}`}
          role="radio"
          tabIndex={i === stop ? 0 : -1}
          data-cell={i}
          data-color={c.rgb}
          aria-checked={i === at}
          aria-label={t('colorPicker.withCode', {
            name: colorName({ rgb: c.rgb }, t),
            code: `#${c.rgb}`,
          })}
          onClick={() => onChange(c.rgb)}
          onKeyDown={(e) => move(e, i)}
        />
      ))}
      {at >= 0 && (
        <polygon className={styles.cellMark} points={hexagon(cells[at]!.x, cells[at]!.y)} />
      )}
    </svg>
  );
}

const share = (v: number) => Math.min(1, Math.max(0, v));

/** Page Custom: hue and saturation in a field, lightness beside it, the numbers and the code. */
function CustomPage({
  t,
  rgb,
  hsl,
  setRgb,
  setHsl: changeHsl,
}: {
  t: Translate;
  rgb: string;
  hsl: Hsl;
  setRgb: (rgb: string) => void;
  setHsl: (hsl: Hsl) => void;
}) {
  const [model, setModel] = useState<'rgb' | 'hsl'>('rgb');
  // The code being typed.
  const [code, setCode] = useState<string | null>(null);
  // Another control changed the colour: the code shows it, not what was typed before.
  const setHsl = (next: Hsl) => {
    setCode(null);
    changeHsl(next);
  };
  const pick = (e: PointerEvent<HTMLElement>) => {
    const box = e.currentTarget.getBoundingClientRect();
    setHsl([
      share((e.clientX - box.left) / box.width),
      share(1 - (e.clientY - box.top) / box.height),
      hsl[2],
    ]);
  };
  const parts = model === 'rgb' ? toRgb(rgb) : hsl.map((v) => Math.round(v * 255));
  const setPart = (i: number, v: number) => {
    const next = parts.map((p, k) => (k === i ? v : p)) as unknown as Rgb;
    if (model === 'rgb') {
      setCode(null);
      setRgb(toHex(next));
    }
    // The parts not typed in stay exactly as they are.
    else setHsl(hsl.map((p, k) => (k === i ? v / 255 : p)) as unknown as Hsl);
  };
  const names = model === 'rgb' ? ['red', 'green', 'blue'] : ['hue', 'saturation', 'luminance'];
  const [h, s] = hsl;
  const mid = toHex(hslToRgb([h, s, 0.5]));
  return (
    <div className={styles.custom}>
      <div className={styles.fields}>
        {/* With the mouse; the boxes below do the same from the keyboard. */}
        <div
          className={styles.field}
          data-testid="more-colors-field"
          aria-hidden="true"
          onPointerDown={(e) => {
            e.currentTarget.setPointerCapture?.(e.pointerId);
            pick(e);
          }}
          onPointerMove={(e) => {
            if (e.buttons & 1) pick(e);
          }}
        >
          <span
            className={styles.cross}
            style={{ left: `${h * 100}%`, top: `${100 - s * 100}%` }}
          />
        </div>
        <span
          className={styles.lightness}
          style={{ background: `linear-gradient(to top, #000, #${mid}, #fff)` }}
        >
          <input
            type="range"
            min={0}
            max={255}
            aria-label={t('colorPicker.luminance')}
            data-testid="more-colors-lightness"
            value={Math.round(hsl[2] * 255)}
            onChange={(e) => setHsl([h, s, Number(e.target.value) / 255])}
          />
        </span>
      </div>
      <label className={styles.line}>
        <span>{t('colorPicker.model')}</span>
        <select
          data-testid="more-colors-model"
          value={model}
          onChange={(e) => setModel(e.target.value === 'hsl' ? 'hsl' : 'rgb')}
        >
          <option value="rgb">{t('colorPicker.rgb')}</option>
          <option value="hsl">{t('colorPicker.hsl')}</option>
        </select>
      </label>
      {names.map((name, i) => (
        <label key={name} className={styles.line}>
          <span>{t(`colorPicker.${name}`)}</span>
          <Spin
            value={parts[i]!}
            onChange={(v) => setPart(i, v)}
            unit={COUNT}
            max={255}
            testId={`more-colors-${name}`}
          />
        </label>
      ))}
      <label className={styles.line}>
        <span>{t('colorPicker.hex')}</span>
        <input
          type="text"
          autoComplete="off"
          spellCheck={false}
          data-testid="more-colors-hex"
          value={code ?? `#${rgb}`}
          aria-invalid={code !== null && !parseHex(code)}
          onChange={(e) => {
            setCode(e.target.value);
            const v = parseHex(e.target.value);
            if (v) setRgb(v);
          }}
          onBlur={() => setCode(null)}
        />
      </label>
    </div>
  );
}

/** The More Colors dialog: a colour from the honeycomb or from its numbers. */
export function MoreColorsDialog({
  t,
  current,
  onPick,
  onClose,
}: {
  t: Translate;
  /** The colour in use, `RRGGBB`; null = automatic, none or mixed. */
  current: string | null;
  onPick: (rgb: string) => void;
  onClose: () => void;
}) {
  const first = current ?? '000000';
  const [page, setPage] = useState<'standard' | 'custom'>('standard');
  // The hue and the saturation of a grey are kept while the lightness moves.
  const [color, setColor] = useState(() => ({ rgb: first, hsl: rgbToHsl(toRgb(first)) }));
  const setRgb = (rgb: string) => setColor({ rgb, hsl: rgbToHsl(toRgb(rgb)) });
  const setHsl = (hsl: Hsl) => setColor({ rgb: toHex(hslToRgb(hsl)), hsl });
  const sample = (kind: 'new' | 'current', rgb: string | null) => (
    <span
      className={styles.sample}
      data-testid={`more-colors-${kind}`}
      role="img"
      aria-label={
        rgb
          ? t('colorPicker.sample', {
              what: t(`colorPicker.${kind}`),
              name: colorName({ rgb }, t),
              code: `#${rgb}`,
            })
          : t(`colorPicker.${kind}`)
      }
      style={rgb ? { background: `#${rgb}` } : undefined}
    />
  );
  return (
    <Dialog
      open
      dense
      width={380}
      title={t('colorPicker.dialogTitle')}
      testId="more-colors"
      onOpenChange={(o) => {
        if (!o) onClose();
      }}
      footer={
        <DialogButtons
          testId="more-colors-ok"
          onCancel={onClose}
          onOk={() => {
            onClose();
            onPick(color.rgb);
          }}
        />
      }
    >
      <DialogTabs
        label={t('colorPicker.dialogTitle')}
        testId="more-colors-tab"
        value={page}
        onChange={setPage}
        tabs={[
          { id: 'standard', label: t('colorPicker.standard') },
          { id: 'custom', label: t('colorPicker.custom') },
        ]}
      />
      <div className={styles.pages}>
        <div role="tabpanel" className={styles.page}>
          {page === 'standard' ? (
            <StandardPage t={t} value={color.rgb} onChange={setRgb} />
          ) : (
            <CustomPage t={t} rgb={color.rgb} hsl={color.hsl} setRgb={setRgb} setHsl={setHsl} />
          )}
        </div>
        <div className={styles.samples}>
          <span aria-hidden="true">{t('colorPicker.new')}</span>
          {sample('new', color.rgb)}
          {sample('current', current)}
          <span aria-hidden="true">{t('colorPicker.current')}</span>
        </div>
      </div>
    </Dialog>
  );
}

/** Draws the More Colors dialog when a palette of the window asks for it. Once per editor. */
export function MoreColorsHost({ t }: { t: Translate }) {
  const asked: MoreColorsRequest | null = useMoreColorsRequest();
  if (!asked) return null;
  return (
    <MoreColorsDialog
      t={t}
      current={asked.current}
      onPick={asked.onPick}
      onClose={closeMoreColors}
    />
  );
}
