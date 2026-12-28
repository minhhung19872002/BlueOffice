import { useTranslation } from '@blueoffice/i18n';
import type { CharAdvancedPatch, DrawingInfo, EditCommand, EditResult } from '@blueoffice/platform';
import { Icon, Popover } from '@blueoffice/ui';
import { ChevronDown } from 'lucide-react';
import type { CSSProperties } from 'react';

/** Look of a tile whose letter runs from one colour to another. */
function gradient(from: string, to: string): CSSProperties {
  return {
    backgroundImage: `linear-gradient(${from}, ${to})`,
    WebkitBackgroundClip: 'text',
    color: 'transparent',
  };
}

/**
 * Insert › WordArt styles: BlueOffice's own combinations of a text colour (§17.3.2.6 color)
 * and w14 text effects (ECMA-376 extensions: textOutline, gradFill, shadow, glow,
 * reflection), with the look of their gallery tiles.
 */
export const WORD_ART_STYLES: {
  id: string;
  color: string;
  patch: CharAdvancedPatch;
  look: CSSProperties;
}[] = [
  { id: 'fillBlue', color: '2F5597', patch: {}, look: { color: '#2F5597' } },
  {
    id: 'outlineBlue',
    color: 'FFFFFF',
    patch: { textOutline: { color: '2F5597', width: 0.75 } },
    look: { color: '#fff', WebkitTextStroke: '1px #2F5597' },
  },
  {
    id: 'gradientSea',
    color: '1F6FEB',
    patch: { gradient: { from: '1F6FEB', to: '0EA5A4', angle: 90 } },
    look: { color: '#1F6FEB' },
  },
  {
    id: 'shadowGray',
    color: '404040',
    patch: { softShadow: { color: '000000', blur: 4, distance: 3, angle: 45, transparency: 60 } },
    look: { color: '#404040', textShadow: '2px 2px 3px rgba(0,0,0,.45)' },
  },
  {
    id: 'glowGold',
    color: '1F3864',
    patch: { glow: { color: 'F2B705', radius: 5, transparency: 40 } },
    look: { color: '#1F3864', textShadow: '0 0 4px #F2B705, 0 0 6px #F2B705' },
  },
  {
    id: 'reflectionTeal',
    color: '0E7C7B',
    patch: { reflection: { size: 50, transparency: 50, distance: 0 } },
    look: {
      color: '#0E7C7B',
      WebkitBoxReflect: 'below -4px linear-gradient(transparent 40%, rgba(0,0,0,.35))',
    },
  },
  {
    id: 'fillPlum',
    color: '6B3F83',
    patch: { softShadow: { color: 'B0568F', blur: 0, distance: 2, angle: 45, transparency: 40 } },
    look: { color: '#6B3F83', textShadow: '2px 2px 0 rgba(176,86,143,.6)' },
  },
  {
    id: 'outlineEmber',
    color: 'FCE9DC',
    patch: { textOutline: { color: 'B8402A', width: 1 } },
    look: { color: '#FCE9DC', WebkitTextStroke: '1px #B8402A' },
  },
  {
    id: 'gradientDawn',
    color: 'C94F3B',
    patch: { gradient: { from: 'F2A541', to: 'B5305A', angle: 90 } },
    look: gradient('#F2A541', '#B5305A'),
  },
  {
    id: 'gradientForest',
    color: '2F6B3F',
    patch: {
      gradient: { from: '8DB03F', to: '1F4A2B', angle: 90 },
      textOutline: { color: '1F4A2B', width: 0.5 },
    },
    look: gradient('#8DB03F', '#1F4A2B'),
  },
  {
    id: 'glowMint',
    color: '1E4037',
    patch: { glow: { color: '7CC6A4', radius: 6, transparency: 35 } },
    look: { color: '#1E4037', textShadow: '0 0 4px #7CC6A4, 0 0 7px #7CC6A4' },
  },
  {
    id: 'outlineInk',
    color: 'FFFFFF',
    patch: {
      textOutline: { color: '262626', width: 1 },
      softShadow: { color: '000000', blur: 0, distance: 2.5, angle: 45, transparency: 50 },
    },
    look: {
      color: '#fff',
      WebkitTextStroke: '1px #262626',
      textShadow: '2px 2px 0 rgba(0,0,0,.4)',
    },
  },
  {
    id: 'reflectionSteel',
    color: '34688A',
    patch: {
      textOutline: { color: '1B3A5C', width: 0.5 },
      reflection: { size: 40, transparency: 55, distance: 2 },
    },
    look: {
      color: '#34688A',
      WebkitTextStroke: '0.5px #1B3A5C',
      WebkitBoxReflect: 'below -3px linear-gradient(transparent 45%, rgba(0,0,0,.3))',
    },
  },
  {
    id: 'fillGold',
    color: 'C99A1E',
    patch: {
      textOutline: { color: '7A5A08', width: 0.75 },
      softShadow: { color: '7A5A08', blur: 3, distance: 2, angle: 90, transparency: 55 },
    },
    look: {
      color: '#C99A1E',
      WebkitTextStroke: '0.75px #7A5A08',
      textShadow: '0 2px 3px rgba(122,90,8,.5)',
    },
  },
  {
    id: 'gradientNight',
    color: '26437D',
    patch: {
      gradient: { from: '4C7FC4', to: '10182B', angle: 90 },
      reflection: { size: 45, transparency: 60, distance: 0 },
    },
    look: gradient('#4C7FC4', '#10182B'),
  },
];

/** The part of `DocController` WordArt insertion needs. */
export interface WordArtTarget {
  run(cmd: EditCommand): Promise<EditResult | null>;
}

/** WordArt text size, half-points (36 pt). */
const WORD_ART_SIZE = 72;

/**
 * Inserts WordArt at the caret: a text box without fill or outline holding `text` in the
 * style, in one undo step; the text stays selected inside the box so typing replaces it.
 */
export async function insertDocWordArt(
  target: WordArtTarget,
  style: (typeof WORD_ART_STYLES)[number],
  text: string,
): Promise<void> {
  const depth = (await target.run({ cmd: 'historyLen' }))?.count ?? null;
  let drawing: DrawingInfo | undefined;
  try {
    const r = await target.run({ cmd: 'insertShape', textBox: true, width: 324, height: 64 });
    if (!r || r.error) return;
    drawing = r.drawing;
    await target.run({ cmd: 'insertText', text });
    await target.run({ cmd: 'selectAll' });
    await target.run({ cmd: 'formatText', format: { kind: 'size', halfPoints: WORD_ART_SIZE } });
    await target.run({ cmd: 'formatText', format: { kind: 'color', hex: style.color } });
    if (Object.keys(style.patch).length > 0) {
      await target.run({ cmd: 'formatText', format: { kind: 'advanced', patch: style.patch } });
    }
    // Back in the body, right after the box: the shape commands act on it there.
    await target.run({ cmd: 'closeHeaderFooter' });
    await target.run({ cmd: 'pictureShapeFill', color: 'none' });
    await target.run({ cmd: 'pictureShapeOutline', color: 'none' });
  } finally {
    if (depth !== null) await target.run({ cmd: 'mergeHistory', since: depth });
  }
  // Into the box again with its text selected (selection only, no undo step).
  if (drawing) {
    await target.run({
      cmd: 'click',
      page: drawing.page,
      x: drawing.x + drawing.w / 2,
      y: drawing.y + drawing.h / 2,
      extend: false,
      count: 1,
    });
    await target.run({ cmd: 'selectAll' });
  }
}

/** The WordArt dropdown of Insert › Text. */
export function WordArtMenu({
  disabled,
  onPick,
}: {
  disabled: boolean;
  onPick: (style: (typeof WORD_ART_STYLES)[number]) => void;
}) {
  const { t } = useTranslation();
  const label = t('commands.insert.wordArt');
  return (
    <Popover
      label={label}
      disabled={disabled}
      testId="wordart-menu"
      trigger={
        // Icon only: a small item in the Text group's columns, named by its label.
        <>
          <Icon name="doc.wordArt" size={20} />
          <ChevronDown size={12} />
        </>
      }
    >
      {(close) => (
        <div
          role="menu"
          aria-label={label}
          style={{ display: 'grid', gridTemplateColumns: 'repeat(5, 40px)', gap: 6, padding: 6 }}
        >
          {WORD_ART_STYLES.map((s) => (
            <button
              key={s.id}
              type="button"
              role="menuitem"
              data-wordart={s.id}
              title={t(`wordArt.${s.id}`)}
              aria-label={t(`wordArt.${s.id}`)}
              style={{
                width: 40,
                height: 40,
                display: 'grid',
                placeItems: 'center',
                fontSize: 26,
                fontWeight: 700,
                lineHeight: 1,
                ...s.look,
              }}
              onClick={() => {
                close();
                onPick(s);
              }}
            >
              <span aria-hidden="true">A</span>
            </button>
          ))}
        </div>
      )}
    </Popover>
  );
}
