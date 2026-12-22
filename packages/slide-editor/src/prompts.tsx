import type { SlideBox, SlideEditResult } from '@blueoffice/platform';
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

const ANCHOR: Record<string, string> = { ctr: 'center', b: 'flex-end' };

/**
 * The prompts of the slide's empty placeholders, in the text style of the layout. They belong to
 * the editing layer: the show, thumbnails and exports draw the slide without them.
 */
export function PlaceholderPrompts({
  t,
  edit,
  editing,
}: {
  t: T;
  edit: SlideEditResult;
  /** Box of the text being typed: its prompt is gone. */
  editing: SlideBox | null;
}) {
  return edit.placeholders.map((b, i) => {
    const look = edit.placeholderLooks?.[i];
    const kind = edit.placeholderKinds?.[i];
    const key = promptKey(kind);
    const custom = kind === 'filled' ? '' : edit.placeholderPrompts?.[i]?.trim();
    const text = custom || (key && t(key));
    if (!text || !look) return null;
    if (editing && Math.abs(editing.cx - b.cx) < 0.5 && Math.abs(editing.cy - b.cy) < 0.5)
      return null;
    const [left, top, right, bottom] = look.insets;
    return (
      <foreignObject
        key={`prompt${i}`}
        className={styles.prompt}
        x={b.cx - b.w / 2}
        y={b.cy - b.h / 2}
        width={Math.max(b.w, 0)}
        height={Math.max(b.h, 0)}
        transform={b.rot ? `rotate(${b.rot} ${b.cx} ${b.cy})` : undefined}
      >
        <div
          data-testid="placeholder-prompt"
          style={{
            justifyContent: ANCHOR[look.anchor] ?? 'flex-start',
            padding: `${top}px ${right}px ${bottom}px ${left}px`,
            textAlign: look.align,
            fontFamily: `${look.font ? `"${look.font}", ` : ''}Carlito, sans-serif`,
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
      </foreignObject>
    );
  });
}
