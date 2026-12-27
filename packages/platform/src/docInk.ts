/**
 * Ink of BlueDoc (Draw tab, CORE-INK-001): the commands of `bo_engine::doc_ink` and their
 * answer. A stroke is a drawing object of its own in the text; coordinates are points of its
 * page, places in the text `[paragraph, offset]`.
 */
import type {
  SlideEraseMode,
  SlideInkObject,
  SlideInkShapeKind,
  SlideInkStrokeIn,
} from './slideInk';
import type { PageDisplayList } from './types';

/** Where a drawing object stands in the text; for ink on a canvas also its number there. */
export type DocInkAt = [para: number, at: number, onCanvas?: number];

export type DocInkCommand =
  /** The ink of the document → `ink`; `backdrop`: also this page drawn without it. */
  | { cmd: 'inkInfo'; backdrop?: number }
  /** `autoShape`: a recognised stroke becomes a shape; `attachTo`: the line it may be a head of. */
  | {
      cmd: 'addInk';
      page: number;
      stroke: SlideInkStrokeIn;
      autoShape?: boolean;
      attachTo?: DocInkAt;
    }
  | {
      cmd: 'eraseInk';
      page: number;
      points: [number, number][];
      radius: number;
      mode?: SlideEraseMode;
    }
  /** `parts`: the `part` of each object; when one is not there any more, nothing is done. */
  | { cmd: 'moveInk'; objects: DocInkAt[]; parts?: string[]; dx: number; dy: number }
  /** No objects: all ink of the document. */
  | { cmd: 'deleteInk'; objects?: DocInkAt[]; parts?: string[] }
  /** Recognised strokes become shapes; no objects: all ink of the document. */
  | { cmd: 'inkToShapes'; objects?: DocInkAt[]; parts?: string[] }
  /** A drawing canvas at the caret: what is drawn on it stays with it. */
  | { cmd: 'insertCanvas' }
  /** Review › Hide Ink: a view setting, not saved; hidden ink is not printed either. */
  | { cmd: 'hideInk'; hidden: boolean };

export interface DocInkObject extends SlideInkObject {
  at: DocInkAt;
  /** The part of its strokes: tells it from another one standing at `at` later. */
  part: string;
  /** From 0. */
  page: number;
}

/** A drawing canvas. */
export interface DocCanvas {
  at: DocInkAt;
  /** From 0. */
  page: number;
  /** Frame `[x, y, w, h]` (page points). */
  rect: [number, number, number, number];
}

export interface DocInkInfo {
  /** Absent after `addInk`. */
  objects?: DocInkObject[];
  /** With `objects`. */
  canvases?: DocCanvas[];
  hidden: boolean;
  backdrop?: PageDisplayList;
  converted?: {
    shapes: { at?: DocInkAt; kind: SlideInkShapeKind }[];
    /** Strokes that stayed ink. */
    kept: number;
  };
}
