import { useTranslation } from '@blueoffice/i18n';
import type { PictureCommand } from '@blueoffice/platform';
import { useEffect, useState, type CSSProperties } from 'react';
import { Field, lengthUnit } from './LayoutParagraph';
import editorStyles from './Editor.module.css';
import styles from './PictureStyles.module.css';

/**
 * Menus and boxes of BlueDoc's Picture Format tab that the shared picture tools do not have:
 * Artistic Effects, the Position gallery, height and width.
 */

type Send = (cmd: PictureCommand) => void;

/** Artistic effects in the order of the engine's previews (`bo_model::picture_style::ARTISTIC`, without the `artistic` prefix). */
export const ARTISTIC_EFFECTS = [
  'none',
  'Marker',
  'PencilGrayscale',
  'PencilSketch',
  'LineDrawing',
  'ChalkSketch',
  'PaintBrush',
  'GlowDiffused',
  'Blur',
  'LightScreen',
  'WatercolorSponge',
  'FilmGrain',
  'MosaicBubbles',
  'Glass',
  'Cement',
  'Texturizer',
  'CrisscrossEtching',
  'PastelsSmooth',
  'PlasticWrap',
  'Cutout',
  'Photocopy',
  'GlowEdges',
  'PaintStrokes',
] as const;

/** Content of Artistic Effects ▾: the selected picture with each effect. */
export function ArtisticPanel({
  load,
  send,
  close,
}: {
  /** PNG previews (base64) in the order of {@link ARTISTIC_EFFECTS}; names are shown without. */
  load?: () => Promise<string[] | null>;
  send: Send;
  close: () => void;
}) {
  const { t } = useTranslation();
  const [previews, setPreviews] = useState<string[]>([]);
  useEffect(() => {
    let live = true;
    void load?.().then((r) => {
      if (live) setPreviews(r ?? []);
    });
    return () => {
      live = false;
    };
    // Drawn once, when the menu opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  return (
    <div
      className={styles.artistic}
      data-names={!load || undefined}
      role="menu"
      aria-label={t('docRibbon.artistic')}
    >
      {ARTISTIC_EFFECTS.map((e, i) => (
        <button
          key={e}
          type="button"
          role="menuitem"
          data-artistic={e}
          title={t(`pictureStyles.artistic.${e}`)}
          aria-label={t(`pictureStyles.artistic.${e}`)}
          onMouseDown={(ev) => ev.preventDefault()}
          onClick={() => {
            close();
            send({ cmd: 'pictureArtistic', name: e === 'none' ? 'none' : `artistic${e}` });
          }}
        >
          {!load && t(`pictureStyles.artistic.${e}`)}
          {previews[i] && (
            <img src={`data:image/png;base64,${previews[i]}`} alt="" draggable={false} />
          )}
        </button>
      ))}
    </div>
  );
}

type Place = Extract<PictureCommand, { cmd: 'picturePosition' }>['position'];
const PLACES: Exclude<Place, 'inline'>[] = ['tl', 'tc', 'tr', 'ml', 'mc', 'mr', 'bl', 'bc', 'br'];

/** A page with lines of text and the picture at `place`. */
function PlaceSketch({ place }: { place: Place }) {
  const at: CSSProperties =
    place === 'inline'
      ? { left: 6, top: 6 }
      : {
          left: { l: 5, c: 13, r: 21 }[place.charAt(1)],
          top: { t: 5, m: 17, b: 29 }[place.charAt(0)],
        };
  return (
    <span className={styles.page} aria-hidden="true">
      <span className={styles.placed} style={at} />
    </span>
  );
}

/**
 * Content of Position ▾: in line with the text, or one of nine places of the page with the text
 * around (an inline picture becomes a floating one, §20.4.2.3 anchor).
 */
export function PositionPanel({
  send,
  close,
  onMore,
}: {
  send: Send;
  close: () => void;
  /** Opens the dialog with exact positions; a floating picture only. */
  onMore?: () => void;
}) {
  const { t } = useTranslation();
  const tile = (place: Place) => (
    <button
      key={place}
      type="button"
      role="menuitem"
      className={styles.place}
      title={t(`docRibbon.place.${place}`)}
      aria-label={t(`docRibbon.place.${place}`)}
      data-place={place}
      onMouseDown={(e) => e.preventDefault()}
      onClick={() => {
        close();
        send({ cmd: 'picturePosition', position: place });
      }}
    >
      <PlaceSketch place={place} />
    </button>
  );
  return (
    <div role="menu" aria-label={t('docRibbon.position')}>
      <div className={styles.heading}>{t('docRibbon.place.headingInline')}</div>
      <div className={styles.places}>{tile('inline')}</div>
      <div className={styles.heading}>{t('docRibbon.place.headingWrap')}</div>
      <div className={styles.places}>{PLACES.map(tile)}</div>
      <div className={styles.rows}>
        <button
          type="button"
          role="menuitem"
          data-testid="position-more"
          disabled={!onMore}
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => {
            close();
            onMore?.();
          }}
        >
          {t('docRibbon.morePositions')}
        </button>
      </div>
    </div>
  );
}

/** Size › Height and Width of the picture or shape; the other side follows. */
export function PictureSize({
  size,
  language,
  free = false,
  onResize,
}: {
  /** Points. */
  size: { width: number; height: number } | null;
  language: string;
  /** Each side on its own: a shape that does not keep its proportions. */
  free?: boolean;
  onResize: (width: number, height: number) => void;
}) {
  const { t } = useTranslation();
  const u = lengthUnit(language);
  const box = (id: 'pictureHeight' | 'pictureWidth', key: 'height' | 'width') => (
    <Field
      id={id}
      label={t(`docRibbon.${key}`)}
      twips={(size?.[key] ?? 0) * 20}
      per={u.per}
      suffix={u.label}
      step={u.step}
      min={0.05}
      disabled={!size}
      iconOnly
      onCommit={(twips) => {
        if (!size || !size[key]) return;
        if (free) {
          const v = twips / 20;
          onResize(key === 'width' ? v : size.width, key === 'height' ? v : size.height);
          return;
        }
        const k = twips / 20 / size[key];
        onResize(size.width * k, size.height * k);
      }}
    />
  );
  return (
    <div className={editorStyles.layoutColumn}>
      {box('pictureHeight', 'height')}
      {box('pictureWidth', 'width')}
    </div>
  );
}

/** Size of several objects: a side they do not share is empty, a typed one is for all of them. */
export function ObjectsSize({
  sizes,
  language,
  onSide,
}: {
  /** Points. */
  sizes: readonly { w: number; h: number }[];
  language: string;
  onSide: (side: 'w' | 'h', points: number) => void;
}) {
  const { t } = useTranslation();
  const u = lengthUnit(language);
  const box = (id: 'pictureHeight' | 'pictureWidth', key: 'height' | 'width', side: 'w' | 'h') => {
    const [first, ...rest] = sizes.map((s) => s[side]);
    const same = first !== undefined && rest.every((v) => Math.abs(v - first) < 0.05);
    return (
      <Field
        id={id}
        label={t(`docRibbon.${key}`)}
        twips={same ? first * 20 : null}
        per={u.per}
        suffix={u.label}
        step={u.step}
        min={0.05}
        disabled={false}
        iconOnly
        onCommit={(twips) => onSide(side, twips / 20)}
      />
    );
  };
  return (
    <div className={editorStyles.layoutColumn}>
      {box('pictureHeight', 'height', 'h')}
      {box('pictureWidth', 'width', 'w')}
    </div>
  );
}
