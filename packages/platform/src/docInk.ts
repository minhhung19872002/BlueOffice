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

/** Where a drawing object stands in the text. */
export type DocInkAt = [para: number, at: number];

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
  | { cmd: 'moveInk'; objects: DocInkAt[]; dx: number; dy: number }
  /** No objects: all ink of the document. */
  | { cmd: 'deleteInk'; objects?: DocInkAt[] }
  /** Recognised strokes become shapes; no objects: all ink of the document. */
  | { cmd: 'inkToShapes'; objects?: DocInkAt[] }
  /** Review › Hide Ink: a view setting, not saved; hidden ink is not printed either. */
  | { cmd: 'hideInk'; hidden: boolean };

export interface DocInkObject extends SlideInkObject {
  at: DocInkAt;
  /** From 0. */
  page: number;
}

export interface DocInkInfo {
  /** Absent after `addInk`. */
  objects?: DocInkObject[];
  hidden: boolean;
  backdrop?: PageDisplayList;
  converted?: {
    shapes: { at?: DocInkAt; kind: SlideInkShapeKind }[];
    /** Strokes that stayed ink. */
    kept: number;
  };
}
