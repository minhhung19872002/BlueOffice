import { useTranslation } from '@blueoffice/i18n';
import type { Alignment, DrawingInfo, EditCommand, EditResult } from '@blueoffice/platform';
import { Popover } from '@blueoffice/ui';
import { ChevronDown, PenLine, TextCursorInput } from 'lucide-react';
import styles from './Editor.module.css';

/**
 * Insert › Text Box built-in boxes: BlueOffice's own layouts of a text box
 * (ECMA-376 Part 1, §20.4.2.3 anchor + wps:txbx) with placeholder text, sizes in points.
 */
export const TEXT_BOX_PRESETS: {
  id: string;
  width: number;
  height: number;
  /** Text size, half-points. */
  size: number;
  italic: boolean;
  align: Alignment;
  color: string | null;
  /** Shape fill (§20.1.8.54 solidFill), `none`, or null for the default. */
  fill: string | null;
  /** Shape outline colour, `none`, or null for the default. */
  outline: string | null;
}[] = [
  {
    id: 'simple',
    width: 216,
    height: 72,
    size: 22,
    italic: false,
    align: 'Left',
    color: null,
    fill: null,
    outline: null,
  },
  {
    id: 'quote',
    width: 360,
    height: 64,
    size: 28,
    italic: true,
    align: 'Center',
    color: '1F4E79',
    fill: 'none',
    outline: 'none',
  },
  {
    id: 'sidebar',
    width: 160,
    height: 300,
    size: 20,
    italic: false,
    align: 'Left',
    color: '1F3864',
    fill: 'DEEAF6',
    outline: 'none',
  },
  {
    id: 'banner',
    width: 432,
    height: 48,
    size: 32,
    italic: false,
    align: 'Center',
    color: 'FFFFFF',
    fill: '2F5597',
    outline: 'none',
  },
];

/** The part of `DocController` the insertion needs. */
export interface TextBoxTarget {
  run(cmd: EditCommand): Promise<EditResult | null>;
}

/**
 * Inserts a built-in text box at the caret holding `text`, one undo step; the text stays
 * selected inside the box so typing replaces it.
 */
export async function insertDocTextBox(
  target: TextBoxTarget,
  preset: (typeof TEXT_BOX_PRESETS)[number],
  text: string,
): Promise<void> {
  const depth = (await target.run({ cmd: 'historyLen' }))?.count ?? null;
  let drawing: DrawingInfo | undefined;
  try {
    const r = await target.run({
      cmd: 'insertShape',
      textBox: true,
      width: preset.width,
      height: preset.height,
    });
    if (!r || r.error) return;
    drawing = r.drawing;
    await target.run({ cmd: 'insertText', text });
    await target.run({ cmd: 'selectAll' });
    await target.run({ cmd: 'formatText', format: { kind: 'size', halfPoints: preset.size } });
    if (preset.italic) await target.run({ cmd: 'formatText', format: { kind: 'italic' } });
    if (preset.color) {
      await target.run({ cmd: 'formatText', format: { kind: 'color', hex: preset.color } });
    }
    if (preset.align !== 'Left') {
      await target.run({ cmd: 'formatParagraph', format: { kind: 'align', align: preset.align } });
    }
    if (preset.fill || preset.outline) {
      // Back in the body, right after the box: the shape commands act on it there.
      await target.run({ cmd: 'closeHeaderFooter' });
      if (preset.fill) await target.run({ cmd: 'pictureShapeFill', color: preset.fill });
      if (preset.outline) await target.run({ cmd: 'pictureShapeOutline', color: preset.outline });
    }
  } finally {
    if (depth !== null) await target.run({ cmd: 'mergeHistory', since: depth });
  }
  if (drawing) {
    await target.run({
      cmd: 'click',
      page: drawing.page,
      x: drawing.x + drawing.w / 2,
      y: drawing.y + Math.min(drawing.h / 2, 12),
      extend: false,
      count: 1,
    });
    await target.run({ cmd: 'selectAll' });
  }
}

/** Insert › Text › Text Box dropdown: built-in boxes and Draw Text Box. */
export function TextBoxMenu({
  disabled,
  onPick,
  onDraw,
}: {
  disabled: boolean;
  onPick: (preset: (typeof TEXT_BOX_PRESETS)[number]) => void;
  onDraw: () => void;
}) {
  const { t } = useTranslation();
  const label = t('commands.insert.textBox');
  return (
    <Popover
      label={label}
      disabled={disabled}
      testId="textbox-menu"
      trigger={
        // A large ribbon button: icon over the label and the arrow.
        <span style={{ display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 2 }}>
          <TextCursorInput size={24} aria-hidden="true" />
          <span>
            {label} <ChevronDown size={10} aria-hidden="true" />
          </span>
        </span>
      }
    >
      {(close) => (
        <div role="menu" aria-label={label} style={{ display: 'grid', gap: 2, padding: 4 }}>
          {TEXT_BOX_PRESETS.map((p) => (
            <button
              key={p.id}
              type="button"
              role="menuitem"
              data-textbox={p.id}
              className={styles.dropItem}
              onClick={() => {
                close();
                onPick(p);
              }}
            >
              {t(`textBoxes.${p.id}`)}
            </button>
          ))}
          <button
            type="button"
            role="menuitem"
            data-textbox="draw"
            className={styles.dropItem}
            onClick={() => {
              close();
              onDraw();
            }}
          >
            <PenLine size={16} aria-hidden="true" />
            {t('textBoxes.draw')}
          </button>
        </div>
      )}
    </Popover>
  );
}
