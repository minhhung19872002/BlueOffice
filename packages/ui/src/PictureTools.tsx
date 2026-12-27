import { useEffect, useState, type ReactNode } from 'react';
import { Dialog } from './Dialog';
import { Popover } from './Popover';
import styles from './PictureTools.module.css';

/**
 * Picture tools shared by BlueDoc and BlueSlide (CORE-PIC-001): galleries of corrections,
 * colour and transparency with thumbnails the engine draws from the selected picture itself,
 * the crop menu (aspect ratio, shape, fill, fit, custom), the compress dialog and the
 * adjustment dialog. The presets are BlueOffice's own; every string comes from the host (i18n).
 * Values mirror `bo_model::picture::PictureFx` (1/1000 of a percent).
 */

/** Colour adjustments of a picture (same shape as the platform's `PictureFx`). */
export interface PictureFxValue {
  bright?: number;
  contrast?: number;
  sharpen?: number;
  saturation?: number | null;
  temperature?: number | null;
  grayscale?: boolean;
  bilevel?: number | null;
  duotone?: [number, number] | null;
  colorChange?: { from: number; to: number; alpha: number } | null;
  alpha?: number | null;
}

/** A gallery entry. */
export interface PicturePreset {
  id: string;
  /** Its name, where the labels have none for the id. */
  name?: string;
  /** Adjustments it sets (merged into the current ones, see `mergeFx`). */
  fx: PictureFxValue;
}

/** Settings of the compress dialog. */
export interface PictureCompressValue {
  ppi: number | null;
  dropCropped: boolean;
  jpegQuality: number | null;
  all: boolean;
}

/** Strings of the picture tools (from the host's i18n). */
export interface PictureToolsLabels {
  corrections: string;
  sharpness: string;
  brightnessContrast: string;
  color: string;
  saturation: string;
  tone: string;
  recolor: string;
  transparency: string;
  crop: string;
  cropAspect: string;
  cropShape: string;
  fill: string;
  fit: string;
  customCrop: string;
  options: string;
  loading: string;
  /** Name of a preset (`sharp.soften50`, `recolor.sepia`…). */
  preset: (id: string) => string;
  /** Name of a crop shape preset. */
  shape: (preset: string) => string;
  // Dialogs.
  ok: string;
  cancel: string;
  apply: string;
  adjustTitle: string;
  bright: string;
  contrast: string;
  sharpen: string;
  alpha: string;
  reset: string;
  cropTitle: string;
  left: string;
  top: string;
  right: string;
  bottom: string;
  compressTitle: string;
  resolution: string;
  keepResolution: string;
  ppi: (n: number) => string;
  dropCropped: string;
  jpegQuality: string;
  scopeAll: string;
  current: (info: { pixels: string; ppi: number; size: string }) => string;
  saved: (bytes: string) => string;
  nothingSaved: string;
}

const pct = (v: number) => Math.round(v * 1000);

/** Sharpen / soften gallery. */
export const SHARPNESS_PRESETS: PicturePreset[] = [-50, -25, 0, 25, 50].map((v) => ({
  id: `sharp.${v < 0 ? 'soften' : v > 0 ? 'sharpen' : 'none'}${Math.abs(v) || ''}`,
  fx: { sharpen: pct(v) },
}));

/** Brightness × contrast grid (5 × 5). */
export const LUM_PRESETS: PicturePreset[] = [-40, -20, 0, 20, 40].flatMap((c) =>
  [-40, -20, 0, 20, 40].map((b) => ({
    id: `lum.${b}.${c}`,
    fx: { bright: pct(b), contrast: pct(c) },
  })),
);

/** Saturation gallery. */
export const SATURATION_PRESETS: PicturePreset[] = [0, 33, 66, 100, 150, 200, 300].map((s) => ({
  id: `sat.${s}`,
  fx: { saturation: pct(s) },
}));

/** Colour tone gallery: the light the picture was taken in, in kelvins. */
export const TONE_PRESETS: PicturePreset[] = [4700, 5300, 5900, 6500, 7200, 8800, 11200].map(
  (k) => ({ id: `tone.${k}`, fx: { temperature: k === 6500 ? null : k } }),
);

/** Two-tone colours of the recolour gallery (BlueOffice's own palette): dark, light. */
export const DUOTONES: Record<string, [number, number]> = {
  sepia: [0x2b1d0e, 0xf2e3c6],
  blue: [0x1f3a5f, 0xdce8f5],
  green: [0x1e4d2b, 0xdff0e2],
  orange: [0x7a3e00, 0xfce6cc],
  red: [0x6b1a1a, 0xf7d9d9],
  purple: [0x3f2a5c, 0xe8dff5],
  teal: [0x0f4c4c, 0xd6f0ef],
};

export const RECOLOR_RESET: PictureFxValue = { grayscale: false, bilevel: null, duotone: null };

/** Recolour gallery: none, greyscale, black and white, washed out, two-tone. */
export const RECOLOR_PRESETS: PicturePreset[] = [
  { id: 'recolor.none', fx: { ...RECOLOR_RESET } },
  { id: 'recolor.grayscale', fx: { ...RECOLOR_RESET, grayscale: true } },
  { id: 'recolor.bw25', fx: { ...RECOLOR_RESET, bilevel: 25000 } },
  { id: 'recolor.bw50', fx: { ...RECOLOR_RESET, bilevel: 50000 } },
  { id: 'recolor.bw75', fx: { ...RECOLOR_RESET, bilevel: 75000 } },
  // Washed out: much brighter and flatter (BlueOffice's own values).
  { id: 'recolor.washout', fx: { ...RECOLOR_RESET, bright: 70000, contrast: -70000 } },
  ...Object.entries(DUOTONES).map(([k, d]) => ({
    id: `recolor.${k}`,
    fx: { ...RECOLOR_RESET, duotone: d },
  })),
];

/** Transparency gallery (alphaModFix). */
export const TRANSPARENCY_PRESETS: PicturePreset[] = [0, 15, 30, 50, 65, 80].map((t) => ({
  id: `alpha.${t}`,
  fx: { alpha: t === 0 ? null : pct(100 - t) },
}));

/** Aspect ratios of the crop menu. */
export const CROP_RATIOS = [
  '1:1',
  '2:3',
  '3:2',
  '3:4',
  '4:3',
  '4:5',
  '5:4',
  '9:16',
  '16:9',
  '16:10',
];

/**
 * Preset shapes of the crop menu (§20.1.9.18 ST_ShapeType names) with their drawings, 24 units
 * wide: BlueOffice's own.
 */
export const CROP_SHAPES = [
  { preset: 'rect', path: 'M3 5h18v14H3z' },
  {
    preset: 'roundRect',
    path: 'M7 5h10a4 4 0 0 1 4 4v6a4 4 0 0 1-4 4H7a4 4 0 0 1-4-4V9a4 4 0 0 1 4-4z',
  },
  { preset: 'snip1Rect', path: 'M3 5h13l5 5v9H3z' },
  { preset: 'snip2SameRect', path: 'M7 5h10l4 4v10H3V9z' },
  { preset: 'round2SameRect', path: 'M7 5h10a4 4 0 0 1 4 4v10H3V9a4 4 0 0 1 4-4z' },
  { preset: 'ellipse', path: 'M12 5a9 7 0 1 0 .01 0z' },
  { preset: 'triangle', path: 'M12 4l9 16H3z' },
  { preset: 'rtTriangle', path: 'M4 4v16h16z' },
  { preset: 'parallelogram', path: 'M8 6h14l-6 12H2z' },
  { preset: 'trapezoid', path: 'M7 6h10l5 12H2z' },
  { preset: 'diamond', path: 'M12 3l9 9-9 9-9-9z' },
  { preset: 'pentagon', path: 'M12.0 2.5L21.0 9.1L17.6 19.7L6.4 19.7L3.0 9.1z' },
  { preset: 'hexagon', path: 'M7 5h10l4 7-4 7H7l-4-7z' },
  {
    preset: 'heptagon',
    path: 'M12.0 2.5L19.4 6.1L21.3 14.1L16.1 20.6L7.9 20.6L2.7 14.1L4.6 6.1z',
  },
  {
    preset: 'octagon',
    path: 'M21.2 15.8L15.8 21.2L8.2 21.2L2.8 15.8L2.8 8.2L8.2 2.8L15.8 2.8L21.2 8.2z',
  },
  {
    preset: 'decagon',
    path: 'M12.0 2.5L17.6 4.3L21.0 9.1L21.0 14.9L17.6 19.7L12.0 21.5L6.4 19.7L3.0 14.9L3.0 9.1L6.4 4.3z',
  },
  { preset: 'plus', path: 'M8.5 3h7v5.5H21v7h-5.5V21h-7v-5.5H3v-7h5.5z' },
  { preset: 'donut', path: 'M12 3a9 9 0 1 0 .01 0zM12 8a4 4 0 1 1-.01 0z' },
  { preset: 'frame', path: 'M3 4h18v16H3zM6.5 7.5v9h11v-9z' },
  { preset: 'teardrop', path: 'M20 4v8a8 8 0 1 1-8-8z' },
  {
    preset: 'heart',
    path: 'M12 20C5 15 3 12 3 8.8A4.6 4.6 0 0 1 12 7a4.6 4.6 0 0 1 9 1.8C21 12 19 15 12 20z',
  },
  {
    preset: 'cloud',
    path: 'M7 18.5a4.2 4.2 0 0 1-.6-8.4 5.6 5.6 0 0 1 10.7-1.2 4.8 4.8 0 0 1 .4 9.6z',
  },
  {
    preset: 'sun',
    path: 'M12.0 2.0L13.8 5.2L17.0 3.3L16.9 7.1L20.7 7.0L18.8 10.2L22.0 12.0L18.8 13.8L20.7 17.0L16.9 16.9L17.0 20.7L13.8 18.8L12.0 22.0L10.2 18.8L7.0 20.7L7.1 16.9L3.3 17.0L5.2 13.8L2.0 12.0L5.2 10.2L3.3 7.0L7.1 7.1L7.0 3.3L10.2 5.2z',
  },
  { preset: 'rightArrow', path: 'M3 9h11V5l7 7-7 7v-4H3z' },
  { preset: 'leftArrow', path: 'M21 9H10V5l-7 7 7 7v-4h11z' },
  { preset: 'upArrow', path: 'M9 21V10H5l7-7 7 7h-4v11z' },
  { preset: 'downArrow', path: 'M9 3v11H5l7 7 7-7h-4V3z' },
  { preset: 'leftRightArrow', path: 'M2 12l6-6v3.5h8V6l6 6-6 6v-3.5H8V18z' },
  { preset: 'homePlate', path: 'M3 6h13l5 6-5 6H3z' },
  { preset: 'chevron', path: 'M3 6h12l6 6-6 6H3l6-6z' },
  {
    preset: 'star4',
    path: 'M12.0 2.0L14.5 9.5L22.0 12.0L14.5 14.5L12.0 22.0L9.5 14.5L2.0 12.0L9.5 9.5z',
  },
  {
    preset: 'star5',
    path: 'M12.0 2.8L14.4 9.6L21.5 9.7L15.8 14.0L17.9 20.9L12.0 16.8L6.1 20.9L8.2 14.0L2.5 9.7L9.6 9.6z',
  },
  {
    preset: 'star6',
    path: 'M12.0 2.0L14.9 7.0L20.7 7.0L17.8 12.0L20.7 17.0L14.9 17.0L12.0 22.0L9.1 17.0L3.3 17.0L6.2 12.0L3.3 7.0L9.1 7.0z',
  },
  {
    preset: 'star8',
    path: 'M12.0 2.0L14.5 5.9L19.1 4.9L18.1 9.5L22.0 12.0L18.1 14.5L19.1 19.1L14.5 18.1L12.0 22.0L9.5 18.1L4.9 19.1L5.9 14.5L2.0 12.0L5.9 9.5L4.9 4.9L9.5 5.9z',
  },
  { preset: 'wedgeRectCallout', path: 'M3 4h18v11H11l-5 5v-5H3z' },
  { preset: 'wedgeEllipseCallout', path: 'M9 16.2A9 6.5 0 1 0 5.5 14.4L5 20z' },
] as const;

/** Current adjustments with a preset applied on top. */
export function mergeFx(current: PictureFxValue, preset: PictureFxValue): PictureFxValue {
  return { ...current, ...preset };
}

/** Human-readable byte count. */
export function formatBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  return `${(n / 1024 / 1024).toFixed(2)} MB`;
}

/** Values that change nothing, as absent ones do. */
const NEUTRAL: Partial<Record<keyof PictureFxValue, number>> = {
  saturation: 100_000,
  temperature: 6500,
  alpha: 100_000,
};

/** Does the picture have what the preset sets? */
export function hasPreset(current: PictureFxValue, preset: PictureFxValue): boolean {
  const plain = (fx: PictureFxValue, k: keyof PictureFxValue) => {
    const v = fx[k];
    return JSON.stringify(
      !v && k !== 'saturation' && k !== 'alpha' ? null : v === NEUTRAL[k] ? null : (v ?? null),
    );
  };
  return (Object.keys(preset) as (keyof PictureFxValue)[]).every(
    (k) => plain(current, k) === plain(preset, k),
  );
}

const pngUrl = (b64: string) => `data:image/png;base64,${b64}`;

interface GallerySection {
  title: string;
  presets: PicturePreset[];
  /** Grid columns. */
  columns?: number;
}

function Gallery({
  sections,
  current,
  load,
  onPick,
  labels,
  testId,
  close,
}: {
  sections: GallerySection[];
  current: PictureFxValue;
  load: (fx: PictureFxValue[]) => Promise<string[] | null>;
  onPick: (fx: PictureFxValue) => void;
  labels: PictureToolsLabels;
  testId: string;
  close: () => void;
}) {
  const [previews, setPreviews] = useState<string[] | null>(null);
  useEffect(() => {
    let live = true;
    const all = sections.flatMap((s) => s.presets.map((p) => mergeFx(current, p.fx)));
    load(all)
      .then((r) => {
        if (live) setPreviews(r ?? []);
      })
      .catch(() => {
        if (live) setPreviews([]);
      });
    return () => {
      live = false;
    };
    // The previews depend on the picture and its adjustments when opened.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [load]);
  let k = 0;
  return (
    <div className={styles.gallery} data-testid={testId}>
      {sections.map((s) => (
        <div key={s.title} className={styles.section}>
          <div className={styles.sectionTitle}>{s.title}</div>
          <div
            className={styles.grid}
            role="listbox"
            aria-label={s.title}
            style={{ gridTemplateColumns: `repeat(${s.columns ?? 5}, 88px)` }}
          >
            {s.presets.map((p) => {
              const src = previews?.[k++];
              const name = p.name ?? labels.preset(p.id);
              return (
                <button
                  key={p.id}
                  type="button"
                  role="option"
                  aria-selected={hasPreset(current, p.fx)}
                  className={styles.thumb}
                  title={name}
                  aria-label={name}
                  data-testid={`${testId}-${p.id}`}
                  onClick={() => {
                    close();
                    onPick(mergeFx(current, p.fx));
                  }}
                >
                  {src ? (
                    <img src={pngUrl(src)} alt="" draggable={false} />
                  ) : (
                    <span className={styles.placeholder}>{previews ? '' : '…'}</span>
                  )}
                </button>
              );
            })}
          </div>
        </div>
      ))}
    </div>
  );
}

interface GalleryButtonProps {
  current: PictureFxValue;
  load: (fx: PictureFxValue[]) => Promise<string[] | null>;
  onPick: (fx: PictureFxValue) => void;
  labels: PictureToolsLabels;
  disabled?: boolean;
  icon?: ReactNode;
  /** Opens the adjustment dialog. */
  onOptions?: () => void;
}

/** The three galleries of Adjust. */
export type PictureGalleryKind = 'corrections' | 'color' | 'transparency';

function gallerySections(
  kind: PictureGalleryKind,
  l: PictureToolsLabels,
  recolors: PicturePreset[] = RECOLOR_PRESETS,
): GallerySection[] {
  switch (kind) {
    case 'corrections':
      return [
        { title: l.sharpness, presets: SHARPNESS_PRESETS },
        { title: l.brightnessContrast, presets: LUM_PRESETS },
      ];
    case 'color':
      return [
        { title: l.saturation, presets: SATURATION_PRESETS, columns: 7 },
        { title: l.tone, presets: TONE_PRESETS, columns: 7 },
        { title: l.recolor, presets: recolors, columns: 7 },
      ];
    case 'transparency':
      return [{ title: l.transparency, presets: TRANSPARENCY_PRESETS, columns: 6 }];
  }
}

/** The content of a gallery, for a ribbon button that brings its own menu. */
export function PictureGalleryPanel({
  kind,
  close,
  onOptions,
  recolors,
  ...rest
}: Omit<GalleryButtonProps, 'disabled' | 'icon'> & {
  kind: PictureGalleryKind;
  /** The recolour rows, instead of those without a theme. */
  recolors?: PicturePreset[];
  close: () => void;
}) {
  const testId = `picture-${kind}`;
  return (
    <>
      <Gallery
        {...rest}
        sections={gallerySections(kind, rest.labels, recolors)}
        testId={`${testId}-grid`}
        close={close}
      />
      {onOptions && (
        <button
          type="button"
          className={styles.menuItem}
          data-testid={`${testId}-options`}
          onClick={() => {
            close();
            onOptions();
          }}
        >
          {rest.labels.options}
        </button>
      )}
    </>
  );
}

function GalleryButton({
  kind,
  disabled,
  icon,
  ...rest
}: GalleryButtonProps & { kind: PictureGalleryKind }) {
  const title = rest.labels[kind];
  return (
    <Popover
      trigger={icon ?? <span>{title}</span>}
      label={title}
      disabled={disabled}
      testId={`picture-${kind}`}
    >
      {(close) => <PictureGalleryPanel {...rest} kind={kind} close={close} />}
    </Popover>
  );
}

/** "Corrections": sharpen/soften and brightness/contrast. */
export function PictureCorrectionsGallery(props: GalleryButtonProps) {
  return <GalleryButton {...props} kind="corrections" />;
}

/** "Colour": saturation and recolour. */
export function PictureColorGallery(props: GalleryButtonProps) {
  return <GalleryButton {...props} kind="color" />;
}

/** "Transparency" gallery. */
export function PictureTransparencyGallery(props: GalleryButtonProps) {
  return <GalleryButton {...props} kind="transparency" />;
}

/** What the crop menu asks for. */
export type CropAction =
  | { kind: 'aspect'; ratio: string }
  | { kind: 'shape'; preset: string }
  | { kind: 'fill' }
  | { kind: 'fit' }
  | { kind: 'custom' };

/** The content of the crop menu: aspect ratios, shapes, fill, fit, custom crop. */
export function PictureCropPanel({
  labels,
  onCrop,
  close,
}: {
  labels: PictureToolsLabels;
  onCrop: (a: CropAction) => void;
  close: () => void;
}) {
  const go = (a: CropAction) => {
    close();
    onCrop(a);
  };
  return (
    <div className={styles.menu} data-testid="picture-crop-menu">
      <div className={styles.sectionTitle}>{labels.cropAspect}</div>
      <div className={styles.chips}>
        {CROP_RATIOS.map((r) => (
          <button
            key={r}
            type="button"
            className={styles.chip}
            data-testid={`picture-crop-ratio-${r.replace(':', 'x')}`}
            onClick={() => go({ kind: 'aspect', ratio: r })}
          >
            {r}
          </button>
        ))}
      </div>
      <div className={styles.sectionTitle}>{labels.cropShape}</div>
      <div className={styles.shapes}>
        {CROP_SHAPES.map(({ preset, path }) => (
          <button
            key={preset}
            type="button"
            className={styles.shape}
            title={labels.shape(preset)}
            aria-label={labels.shape(preset)}
            data-testid={`picture-crop-shape-${preset}`}
            onClick={() => go({ kind: 'shape', preset })}
          >
            <svg width="22" height="22" viewBox="0 0 24 24" aria-hidden="true">
              <path d={path} fill="none" stroke="currentColor" strokeWidth="1.5" />
            </svg>
          </button>
        ))}
      </div>
      <button type="button" className={styles.menuItem} onClick={() => go({ kind: 'fill' })}>
        {labels.fill}
      </button>
      <button type="button" className={styles.menuItem} onClick={() => go({ kind: 'fit' })}>
        {labels.fit}
      </button>
      <button
        type="button"
        className={styles.menuItem}
        data-testid="picture-crop-custom"
        onClick={() => go({ kind: 'custom' })}
      >
        {labels.customCrop}
      </button>
    </div>
  );
}

/** Crop menu in its own popover. */
export function PictureCropMenu({
  labels,
  onCrop,
  disabled,
  icon,
}: {
  labels: PictureToolsLabels;
  onCrop: (a: CropAction) => void;
  disabled?: boolean;
  icon?: ReactNode;
}) {
  return (
    <Popover
      trigger={icon ?? <span>{labels.crop}</span>}
      label={labels.crop}
      disabled={disabled}
      testId="picture-crop"
    >
      {(close) => <PictureCropPanel labels={labels} onCrop={onCrop} close={close} />}
    </Popover>
  );
}

function NumberRow({
  label,
  value,
  min,
  max,
  onChange,
  testId,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  onChange: (v: number) => void;
  testId: string;
}) {
  return (
    <label className={styles.row}>
      <span>{label}</span>
      <input
        type="range"
        min={min}
        max={max}
        value={value}
        aria-label={label}
        onChange={(e) => onChange(Number(e.target.value))}
      />
      <input
        type="number"
        min={min}
        max={max}
        value={value}
        data-testid={testId}
        className={styles.number}
        onChange={(e) => onChange(Math.max(min, Math.min(max, Number(e.target.value) || 0)))}
      />
      <span>%</span>
    </label>
  );
}

/** Adjustment dialog: brightness, contrast, sharpness, saturation, transparency (in %). */
export function PictureAdjustDialog({
  open,
  fx,
  labels,
  onApply,
  onClose,
}: {
  open: boolean;
  fx: PictureFxValue;
  labels: PictureToolsLabels;
  onApply: (fx: PictureFxValue) => void;
  onClose: () => void;
}) {
  const toPct = (v: number | null | undefined, d = 0) => Math.round((v ?? d * 1000) / 1000);
  const [v, setV] = useState({
    bright: toPct(fx.bright),
    contrast: toPct(fx.contrast),
    sharpen: toPct(fx.sharpen),
    saturation: toPct(fx.saturation, 100),
    transparency: 100 - toPct(fx.alpha, 100),
  });
  const set = (k: keyof typeof v) => (n: number) => setV((o) => ({ ...o, [k]: n }));
  const value = (): PictureFxValue => ({
    ...fx,
    bright: pct(v.bright),
    contrast: pct(v.contrast),
    sharpen: pct(v.sharpen),
    saturation: v.saturation === 100 ? null : pct(v.saturation),
    alpha: v.transparency === 0 ? null : pct(100 - v.transparency),
  });
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title={labels.adjustTitle}
      testId="picture-adjust-dialog"
      footer={
        <>
          <button
            type="button"
            onClick={() =>
              setV({ bright: 0, contrast: 0, sharpen: 0, saturation: 100, transparency: 0 })
            }
          >
            {labels.reset}
          </button>
          <button type="button" onClick={() => onApply(value())}>
            {labels.apply}
          </button>
          <button
            type="button"
            data-testid="picture-adjust-ok"
            onClick={() => {
              onApply(value());
              onClose();
            }}
          >
            {labels.ok}
          </button>
          <button type="button" onClick={onClose}>
            {labels.cancel}
          </button>
        </>
      }
    >
      <NumberRow
        label={labels.bright}
        value={v.bright}
        min={-100}
        max={100}
        onChange={set('bright')}
        testId="picture-adjust-bright"
      />
      <NumberRow
        label={labels.contrast}
        value={v.contrast}
        min={-100}
        max={100}
        onChange={set('contrast')}
        testId="picture-adjust-contrast"
      />
      <NumberRow
        label={labels.sharpen}
        value={v.sharpen}
        min={-100}
        max={100}
        onChange={set('sharpen')}
        testId="picture-adjust-sharpen"
      />
      <NumberRow
        label={labels.saturation}
        value={v.saturation}
        min={0}
        max={400}
        onChange={set('saturation')}
        testId="picture-adjust-saturation"
      />
      <NumberRow
        label={labels.alpha}
        value={v.transparency}
        min={0}
        max={100}
        onChange={set('transparency')}
        testId="picture-adjust-alpha"
      />
    </Dialog>
  );
}

/** Custom crop dialog: percentages cut from each edge. */
export function PictureCropDialog({
  open,
  crop,
  labels,
  onApply,
  onClose,
}: {
  open: boolean;
  crop?: [number, number, number, number];
  labels: PictureToolsLabels;
  onApply: (crop: [number, number, number, number]) => void;
  onClose: () => void;
}) {
  const [c, setC] = useState<number[]>((crop ?? [0, 0, 0, 0]).map((x) => x / 1000));
  const edge = (i: number, label: string) => (
    <label className={styles.row} key={i}>
      <span>{label}</span>
      <input
        type="number"
        min={0}
        max={99}
        step={0.5}
        value={c[i]}
        className={styles.number}
        data-testid={`picture-crop-${i}`}
        onChange={(e) => {
          const n = Math.max(0, Math.min(99, Number(e.target.value) || 0));
          setC((o) => o.map((x, j) => (j === i ? n : x)));
        }}
      />
      <span>%</span>
    </label>
  );
  const ok = c[0]! + c[2]! < 100 && c[1]! + c[3]! < 100;
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title={labels.cropTitle}
      testId="picture-crop-dialog"
      footer={
        <>
          <button
            type="button"
            disabled={!ok}
            data-testid="picture-crop-ok"
            onClick={() => {
              onApply(c.map((x) => Math.round(x * 1000)) as [number, number, number, number]);
              onClose();
            }}
          >
            {labels.ok}
          </button>
          <button type="button" onClick={onClose}>
            {labels.cancel}
          </button>
        </>
      }
    >
      {edge(0, labels.left)}
      {edge(1, labels.top)}
      {edge(2, labels.right)}
      {edge(3, labels.bottom)}
    </Dialog>
  );
}

/** Resolutions offered by the compress dialog (pixels per inch). */
export const COMPRESS_PPI = [330, 220, 150, 96];

/** "Compress pictures" dialog; shows the result of the last run. */
export function PictureCompressDialog({
  open,
  labels,
  info,
  report,
  onApply,
  onClose,
}: {
  open: boolean;
  labels: PictureToolsLabels;
  info?: { pixelWidth: number; pixelHeight: number; ppi: number; bytes: number } | null;
  report?: { pictures: number; before: number; after: number } | null;
  onApply: (v: PictureCompressValue) => void;
  onClose: () => void;
}) {
  const [v, setV] = useState<PictureCompressValue>({
    ppi: 150,
    dropCropped: true,
    jpegQuality: 85,
    all: false,
  });
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title={labels.compressTitle}
      testId="picture-compress-dialog"
      footer={
        <>
          <button type="button" data-testid="picture-compress-ok" onClick={() => onApply(v)}>
            {labels.apply}
          </button>
          <button type="button" onClick={onClose}>
            {labels.cancel}
          </button>
        </>
      }
    >
      {info && (
        <p className={styles.note} data-testid="picture-compress-current">
          {labels.current({
            pixels: `${info.pixelWidth} × ${info.pixelHeight}`,
            ppi: Math.round(info.ppi),
            size: formatBytes(info.bytes),
          })}
        </p>
      )}
      <fieldset className={styles.fieldset}>
        <legend>{labels.resolution}</legend>
        {[...COMPRESS_PPI, null].map((p) => (
          <label key={p ?? 'keep'} className={styles.radio}>
            <input
              type="radio"
              name="picture-ppi"
              checked={v.ppi === p}
              data-testid={`picture-compress-ppi-${p ?? 'keep'}`}
              onChange={() => setV({ ...v, ppi: p })}
            />
            {p ? labels.ppi(p) : labels.keepResolution}
          </label>
        ))}
      </fieldset>
      <label className={styles.radio}>
        <input
          type="checkbox"
          checked={v.dropCropped}
          onChange={(e) => setV({ ...v, dropCropped: e.target.checked })}
        />
        {labels.dropCropped}
      </label>
      <label className={styles.row}>
        <span>{labels.jpegQuality}</span>
        <input
          type="number"
          min={10}
          max={100}
          value={v.jpegQuality ?? 85}
          className={styles.number}
          onChange={(e) =>
            setV({ ...v, jpegQuality: Math.max(10, Math.min(100, Number(e.target.value) || 85)) })
          }
        />
      </label>
      <label className={styles.radio}>
        <input
          type="checkbox"
          checked={v.all}
          data-testid="picture-compress-all"
          onChange={(e) => setV({ ...v, all: e.target.checked })}
        />
        {labels.scopeAll}
      </label>
      {report && (
        <p className={styles.note} data-testid="picture-compress-result" role="status">
          {report.after < report.before
            ? labels.saved(formatBytes(report.before - report.after))
            : labels.nothingSaved}
        </p>
      )}
    </Dialog>
  );
}
