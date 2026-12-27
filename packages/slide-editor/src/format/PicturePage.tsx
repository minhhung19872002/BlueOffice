/** Format Picture › Picture: corrections, colour, transparency and crop of the selected picture. */
import { useTranslation } from '@blueoffice/i18n';
import type {
  PictureFx,
  PictureInfo,
  SlideCommand,
  SlideEditResult,
  SlideShapeBox,
} from '@blueoffice/platform';
import { presetName } from '@blueoffice/editor';
import {
  LUM_PRESETS,
  RECOLOR_PRESETS,
  SATURATION_PRESETS,
  TONE_PRESETS,
  SHARPNESS_PRESETS,
  mergeFx,
  type PicturePreset,
} from '@blueoffice/ui';
import { useEffect, useState } from 'react';
import { Gallery, NumberField, Section, Tiles, roundTo, type lengthUnit } from './fields';
import styles from './format.module.css';

type Query = (cmd: SlideCommand) => Promise<SlideEditResult | null>;
type Crop = [number, number, number, number];

/** Width and height of the whole picture and how far its middle is from the frame's. */
export interface PicturePlace {
  w: number;
  h: number;
  x: number;
  y: number;
}

/** Where a picture cropped by `c` (left, top, right, bottom as fractions) is behind `box`. */
export function placeOf(box: SlideShapeBox, [l, t, r, b]: Crop): PicturePlace {
  const w = box.w / Math.max(0.001, 1 - l - r);
  const h = box.h / Math.max(0.001, 1 - t - b);
  return { w, h, x: (w * (r - l)) / 2, y: (h * (b - t)) / 2 };
}

/** The crop that shows a picture at `p` in `box`. */
export function cropOf(box: SlideShapeBox, p: PicturePlace): Crop {
  const side = (size: number, whole: number, shift: number) =>
    0.5 + shift / whole - size / (2 * whole);
  return [
    side(box.w, p.w, -p.x),
    side(box.h, p.h, -p.y),
    side(box.w, p.w, p.x),
    side(box.h, p.h, p.y),
  ];
}

/** Presets drawn with the picture itself. */
function Previews({
  name,
  presets,
  columns,
  current,
  query,
  onPick,
}: {
  name: (id: string) => string;
  presets: readonly PicturePreset[];
  columns: number;
  current: PictureFx;
  query: Query;
  onPick: (fx: PictureFx) => void;
}) {
  const [drawn, setDrawn] = useState<string[]>([]);
  useEffect(() => {
    let live = true;
    void query({
      cmd: 'picturePreviews',
      presets: presets.map((p) => mergeFx(current, p.fx)),
      size: 96,
    }).then((r) => live && setDrawn(r?.picture?.previews ?? []));
    return () => {
      live = false;
    };
  }, [query, presets, current]);
  return (
    <Tiles
      columns={columns}
      onPick={(fx: PictureFx) => onPick(mergeFx(current, fx))}
      items={presets.map((p, i) => ({
        id: p.id,
        label: name(p.id),
        value: p.fx,
        face: drawn[i] ? (
          <img className={styles.preview} src={`data:image/png;base64,${drawn[i]}`} alt="" />
        ) : (
          <span className={styles.preview} />
        ),
      }))}
    />
  );
}

export function PicturePage({
  edit,
  box,
  query,
  run,
  unit,
}: {
  /** Asked again whenever the engine answers an edit. */
  edit: object | null;
  box: SlideShapeBox;
  query: Query;
  run: (cmd: SlideCommand) => void;
  unit: ReturnType<typeof lengthUnit>;
}) {
  const { t } = useTranslation();
  const [info, setInfo] = useState<PictureInfo | null>(null);
  useEffect(() => {
    let live = true;
    void query({ cmd: 'pictureInfo' }).then((r) => live && setInfo(r?.picture ?? null));
    return () => {
      live = false;
    };
  }, [query, edit]);
  if (!info) return null;
  const fx = info.fx;
  const set = (patch: PictureFx) => run({ cmd: 'pictureFx', fx: { ...fx, ...patch } });
  const name = (id: string) => presetName((k, o) => t(k, o), id);
  /** One adjustment in percent. */
  const percent = (
    key: 'bright' | 'contrast' | 'sharpen' | 'saturation',
    label: string,
    [min, max]: readonly [number, number],
    base = 0,
  ) => (
    <NumberField
      id={`format-picture-${key}`}
      label={label}
      value={roundTo((fx[key] ?? base * 1000) / 1000, 0)}
      unit="%"
      min={min}
      max={max}
      slider={max}
      onChange={(v) => set({ [key]: Math.round(v * 1000) })}
    />
  );
  const gallery = (id: string, groups: { label: string; list: PicturePreset[]; n: number }[]) => (
    <Gallery
      id={`format-picture-${id}`}
      label={t('slideFormat.presets')}
      face={<span className={styles.chip} />}
    >
      {(close) => (
        <div className={styles.scroll}>
          {groups.map((g) => (
            <div key={g.label}>
              <div className={styles.heading}>{g.label}</div>
              <Previews
                name={name}
                presets={g.list}
                columns={g.n}
                current={fx}
                query={query}
                onPick={(next) => {
                  close();
                  run({ cmd: 'pictureFx', fx: next });
                }}
              />
            </div>
          ))}
        </div>
      )}
    </Gallery>
  );
  const reset = (id: string, patch: PictureFx) => (
    <div className={styles.sources}>
      <button type="button" data-testid={`format-picture-reset-${id}`} onClick={() => set(patch)}>
        {t('slideFormat.reset')}
      </button>
    </div>
  );
  const crop = (info.crop ?? [0, 0, 0, 0]).map((v) => v / 100_000) as Crop;
  const place = placeOf(box, crop);
  const send = (c: Crop, keepFrame: boolean) =>
    run({
      cmd: 'pictureCrop',
      crop: c.map((v) => Math.round(v * 100_000)) as Crop,
      ...(keepFrame ? { keepFrame } : {}),
    });
  const length = (id: string, label: string, v: number, min: number, to: (pt: number) => void) => (
    <NumberField
      id={`format-crop-${id}`}
      label={label}
      value={roundTo(v / unit.per)}
      unit={unit.label}
      min={min}
      max={300}
      step={unit.step}
      onChange={(x) => to(x * unit.per)}
    />
  );
  const [l, top, r, b] = crop;
  const move = (patch: Partial<PicturePlace>) => send(cropOf(box, { ...place, ...patch }), true);
  return (
    <>
      <Section id="corrections" title={t('slideFormat.corrections')} open>
        {gallery('corrections', [
          { label: t('slideFormat.sharpness'), list: SHARPNESS_PRESETS, n: 5 },
          { label: t('slideFormat.brightnessContrast'), list: LUM_PRESETS, n: 5 },
        ])}
        {percent('sharpen', t('slideFormat.sharpness'), [-100, 100])}
        {percent('bright', t('slideFormat.brightness'), [-100, 100])}
        {percent('contrast', t('slideFormat.contrast'), [-100, 100])}
        {reset('corrections', { sharpen: 0, bright: 0, contrast: 0 })}
      </Section>
      <Section id="pictureColor" title={t('slideFormat.pictureColor')}>
        {gallery('color', [
          { label: t('slideFormat.saturation'), list: SATURATION_PRESETS, n: 4 },
          { label: t('pictureTools.tone'), list: TONE_PRESETS, n: 4 },
          { label: t('slideFormat.recolor'), list: RECOLOR_PRESETS, n: 4 },
        ])}
        {percent('saturation', t('slideFormat.saturation'), [0, 400], 100)}
        {reset('color', {
          saturation: null,
          temperature: null,
          grayscale: false,
          bilevel: null,
          duotone: null,
        })}
      </Section>
      <Section id="pictureTransparency" title={t('slideFormat.pictureTransparency')}>
        <NumberField
          id="format-picture-alpha"
          label={t('slideFormat.transparency')}
          value={roundTo(100 - (fx.alpha ?? 100_000) / 1000, 0)}
          unit="%"
          min={0}
          max={100}
          slider={100}
          onChange={(v) => set({ alpha: v === 0 ? null : Math.round((100 - v) * 1000) })}
        />
      </Section>
      <Section id="crop" title={t('slideFormat.crop')}>
        <div className={styles.stopsHead}>{t('slideFormat.picturePosition')}</div>
        {length('picture-w', t('slideFormat.w'), place.w, 0.01, (w) => move({ w }))}
        {length('picture-h', t('slideFormat.h'), place.h, 0.01, (h) => move({ h }))}
        {length('picture-x', t('slideFormat.offsetX'), place.x, -300, (x) => move({ x }))}
        {length('picture-y', t('slideFormat.offsetY'), place.y, -300, (y) => move({ y }))}
        <div className={styles.stopsHead}>{t('slideFormat.cropPosition')}</div>
        {length('w', t('slideFormat.w'), box.w, 0.01, (w) =>
          send([l, top, 1 - l - w / place.w, b], false),
        )}
        {length('h', t('slideFormat.h'), box.h, 0.01, (h) =>
          send([l, top, r, 1 - top - h / place.h], false),
        )}
        {length('x', t('slideFormat.left'), box.x, -300, (x) => {
          const by = (x - box.x) / place.w;
          send([l + by, top, r - by, b], false);
        })}
        {length('y', t('slideFormat.top'), box.y, -300, (y) => {
          const by = (y - box.y) / place.h;
          send([l, top + by, r, b - by], false);
        })}
      </Section>
    </>
  );
}
