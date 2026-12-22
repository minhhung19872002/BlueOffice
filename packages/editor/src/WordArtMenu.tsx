import { useTranslation } from '@blueoffice/i18n';
import type { CharAdvancedPatch, DrawingInfo, EditCommand, EditResult } from '@blueoffice/platform';
import { Icon, Popover } from '@blueoffice/ui';
import { ChevronDown } from 'lucide-react';
import type { CSSProperties } from 'react';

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
          style={{ display: 'grid', gridTemplateColumns: 'repeat(3, 40px)', gap: 6, padding: 6 }}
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
