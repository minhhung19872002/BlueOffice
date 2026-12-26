import type { SelRect } from '@blueoffice/platform';
import type { DocController } from './controller';

/** What Ctrl+F9 left to do: nothing, type the code in place, or ask for it in the dialog. */
export type FieldBraces = { kind: 'done' } | { kind: 'type'; rect: SelRect } | { kind: 'dialog' };

/**
 * Ctrl+F9: the selected text becomes a field code, else empty braces at the caret. The engine
 * decides: keys pressed just before may not have reached the UI's copy of the selection yet.
 */
export function insertFieldBraces(c: DocController): Promise<FieldBraces> {
  return c.atomic(async (steps) => {
    const res = await steps.run({ cmd: 'insertFieldFromSelection' });
    if (!res || res.error || res.count !== 0) return { kind: 'done' };
    const { anchor, focus } = res.selection;
    // Only blanks are selected: no code in them.
    if (anchor.p !== focus.p || anchor.o !== focus.o) return { kind: 'dialog' };
    const empty = await steps.run({ cmd: 'insertEmptyField' });
    const rect = empty?.rects[0];
    return empty && !empty.error && rect ? { kind: 'type', rect } : { kind: 'dialog' };
  });
}
