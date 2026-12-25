import type { SlideBox, SlideCover, SlideEditResult } from '@blueoffice/platform';
import { Icon } from '@blueoffice/ui';
import { coverMask } from './covers';
import { promptFamily } from './promptFonts';
import styles from './SlideEditor.module.css';

type T = (key: string) => string;

/** Key of the standard prompt of a placeholder type (§19.7.10 ST_PlaceholderType). */
export function promptKey(kind: string | undefined): string | null {
  switch (kind) {
    case 'title':
    case 'ctrTitle':
      return 'slideEditor.promptTitle';
    case 'subTitle':
      return 'slideEditor.promptSubtitle';
    case 'body':
    case 'obj':
      return 'slideEditor.promptText';
    default:
      return null;
  }
}

/** What can be put into an empty placeholder with a click. */
export type PromptInsert = 'picture' | 'chart' | 'table' | 'diagram' | 'icon' | 'video';

/** The buttons of a placeholder type: its one object, or any of them in a content placeholder. */
export function promptInserts(kind: string | undefined): readonly PromptInsert[] {
  switch (kind) {
    case 'pic':
      return ['picture'];
    case 'chart':
      return ['chart'];
    case 'tbl':
      return ['table'];
    case 'dgm':
      return ['diagram'];
    case 'media':
      return ['video'];
    case 'clipArt':
      return ['icon', 'picture'];
    case 'obj':
      return ['picture', 'icon', 'diagram', 'video', 'table', 'chart'];
    default:
      return [];
  }
}

const INSERT_ICON: Record<PromptInsert, string> = {
  picture: 'insert.image',
  chart: 'insert.chart',
  table: 'insert.table',
  diagram: 'insert.smartart',
  icon: 'insert.icon',
  video: 'insert.media',
};

const ANCHOR: Record<string, string> = { ctr: 'center', b: 'flex-end' };

/**
 * The prompts of the slide's empty placeholders, in the text style of the layout. They belong to
 * the editing layer: the show, thumbnails and exports draw the slide without them.
 */
export function PlaceholderPrompts({
  t,
  edit,
  editing,
  scale,
  covers,
  onInsert,
}: {
  t: T;
  edit: SlideEditResult;
  /** Box of the text being typed: its prompt is gone. */
  editing: SlideBox | null;
  /** Pixels per point: the buttons keep their size at every zoom. */
  scale: number;
  /** What lies over the placeholders. */
  covers?: readonly SlideCover[];
  /** Left out: nothing can be inserted (a view for reading). */
  onInsert?: (what: PromptInsert, placeholder: number, button: DOMRect) => void;
}) {
  return edit.placeholders.map((b, i) => {
    const look = edit.placeholderLooks?.[i];
    const kind = edit.placeholderKinds?.[i];
    const key = promptKey(kind);
    const custom = kind === 'filled' ? '' : edit.placeholderPrompts?.[i]?.trim();
    const text = custom || (key && t(key));
    const id = edit.placeholderIds?.[i];
    const inserts = onInsert && id != null ? promptInserts(kind) : [];
    if ((!text && !inserts.length) || !look) return null;
    if (editing && Math.abs(editing.cx - b.cx) < 0.5 && Math.abs(editing.cy - b.cy) < 0.5)
      return null;
    const [left, top, right, bottom] = look.insets;
    return (
      // The mask is on a group: that of a turned object would turn with it.
      <g key={`prompt${i}`} mask={coverMask(covers, 'ph', edit.placeholderShapes?.[i])}>
        <foreignObject
          className={styles.prompt}
          x={b.cx - b.w / 2}
          y={b.cy - b.h / 2}
          width={Math.max(b.w, 0)}
          height={Math.max(b.h, 0)}
          transform={b.rot ? `rotate(${b.rot} ${b.cx} ${b.cy})` : undefined}
        >
          {inserts.length > 0 && (
            <div
              className={styles.promptInserts}
              data-testid="placeholder-inserts"
              data-grid={inserts.length > 3 || undefined}
              style={{ fontSize: 12 / scale }}
            >
              {inserts.map((what) => {
                const label = t(`slideEditor.promptInsert.${what}`);
                return (
                  <button
                    key={what}
                    type="button"
                    data-insert={what}
                    aria-label={label}
                    title={label}
                    // The slide below must not take the press as a click on the placeholder.
                    onPointerDown={(e) => e.stopPropagation()}
                    onDoubleClick={(e) => e.stopPropagation()}
                    onClick={(e) => {
                      e.stopPropagation();
                      onInsert?.(what, id!, e.currentTarget.getBoundingClientRect());
                    }}
                  >
                    <Icon name={INSERT_ICON[what]} size={20} />
                    {inserts.length === 1 && label}
                  </button>
                );
              })}
            </div>
          )}
          {text && (
            <div
              data-testid="placeholder-prompt"
              style={{
                justifyContent: ANCHOR[look.anchor] ?? 'flex-start',
                padding: `${top}px ${right}px ${bottom}px ${left}px`,
                textAlign: look.align === 'distribute' ? 'justify' : look.align,
                fontFamily: promptFamily(look.font),
                // Slides have no ligatures.
                fontVariantLigatures: 'none',
                fontSize: look.size,
                fontWeight: look.bold ? 700 : 400,
                fontStyle: look.italic ? 'italic' : undefined,
                color: look.color ? `#${look.color}` : undefined,
              }}
            >
              <span>
                {look.bullet && '• '}
                {text}
              </span>
            </div>
          )}
        </foreignObject>
      </g>
    );
  });
}
