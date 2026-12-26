/**
 * Lists of a document over the JSON command bridge (DOC-LIST-001, DOC-STYLE-001): the
 * definition of the list at the caret or of a list style, changing it, and list styles
 * (mirrors `bo_engine::doc_lists`; ECMA-376 Part 1, §17.9).
 */
import type { ListLevelSpec } from './types';

/** `listDef` of an edit result; `levels` is empty when the caret is in no list. */
export interface ListDef {
  /** Level of the caret's paragraph, 0-based. */
  level: number;
  levels: ListLevelSpec[];
  /** The list style asked for or made. */
  style?: string;
  /** The document's list styles. */
  styles: { id: string; name: string }[];
}

export type DocListCommand =
  /** The list at the caret, or the levels of list style `style` (→ `listDef`). */
  | { cmd: 'listDefinition'; style?: string }
  /** Change the list at the caret for all its paragraphs, or list style `style`. */
  | { cmd: 'changeList'; levels: ListLevelSpec[]; style?: string }
  | { cmd: 'defineListStyle'; name: string; levels: ListLevelSpec[]; apply?: boolean }
  | { cmd: 'applyListStyle'; id: string };
