/**
 * Hand drawing over the cells (CORE-INK-001): the commands of `sheet/ink_cmd.rs`. Every stroke is
 * an object of its own, with its place in the list of `drawings`; points are those of `view`.
 */
import type { SheetView } from './sheet';
import type {
  SlideEraseMode,
  SlideInkObject,
  SlideInkShapeKind,
  SlideInkStrokeIn,
} from './slideInk';

export type SheetInkView = Pick<SheetView, 'scrollX' | 'scrollY' | 'width' | 'height'>;

export type SheetInkCommand =
  /** Answer: `SheetInkInfo`. */
  | { cmd: 'ink'; sheet: number; view?: SheetInkView }
  /** Answer: `SheetInkAdded`; with `autoShape` (a name) a stroke like a shape becomes one. */
  | {
      cmd: 'addInk';
      sheet: number;
      view?: SheetInkView;
      stroke: SlideInkStrokeIn;
      /** Name without its number. */
      name: string;
      autoShape?: string;
    }
  /** Answer: `{ changed }`. */
  | {
      cmd: 'eraseInk';
      sheet: number;
      view?: SheetInkView;
      points: [number, number][];
      radius: number;
      mode?: SlideEraseMode;
    }
  /** All ink of the sheet; answer: `{ count }`. */
  | { cmd: 'deleteInk'; sheet: number }
  /** Without `indexes` all ink of the sheet; answer: `SheetInkConverted`. */
  | { cmd: 'inkToShapes'; sheet: number; indexes?: number[]; name: string }
  /** Ink is drawn or not; not saved. */
  | { cmd: 'hideInk'; hidden: boolean };

export interface SheetInkInfo {
  /** `id`: the place in the list of shapes. */
  objects: SlideInkObject[];
  hidden: boolean;
}

export interface SheetInkAdded {
  index: number;
  shape?: SlideInkShapeKind;
}

export interface SheetInkConverted {
  shapes: SlideInkShapeKind[];
  /** Strokes that stayed ink. */
  kept: number;
}
