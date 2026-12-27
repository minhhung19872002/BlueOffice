/**
 * An equation over the cells typed in place (ADR-0015): the engine runs the caret commands of
 * slides on the object (`shapeMath`), this holds the caret between them and draws it over the
 * grid.
 */
import type {
  MathCaret,
  SheetHost,
  SheetMathResult,
  SlideBox,
  SlideCommand,
  SlideEditResult,
  SlideMathState,
} from '@blueoffice/platform';
import { MathEditor } from '@blueoffice/slide-editor/shapes';
import { useCallback, useEffect, useMemo, useRef, useState, type PointerEvent } from 'react';
import styles from './SheetEditor.module.css';
import type { Box } from './shapes';

interface Shown {
  sheet: number;
  index: number;
  math: SlideMathState;
  /** The object in points of the sheet. */
  frame: Frame;
}
type Frame = SheetMathResult['frame'];
/** What the engine needs to go on. */
interface Caret {
  sheet: number;
  index: number;
  caret: MathCaret | null;
  /** The last command typed: the next one is the same undo step. */
  typed: boolean;
}
type Answer = Pick<SlideEditResult, 'math' | 'structures' | 'error'>;

export interface EquationInPlace {
  /** The caret in the selected equation. */
  shown: Shown | null;
  latex: boolean;
  setLatex: (on: boolean) => void;
  /** What is typed is ordinary text. */
  inText: () => boolean;
  /** Runs a command of the caret, or `undo` / `redo`, on the selected equation. */
  run: (cmd: SlideCommand) => Promise<Answer | null>;
  /** Asks without a change. */
  query: (cmd: SlideCommand) => Promise<Answer | null>;
  /** Puts the caret into equation `index`: at a point (from the corner of its object) or at its end. */
  enter: (index: number, at?: [number, number]) => Promise<Answer | null>;
}

type Now = Pick<EquationInPlace, 'run' | 'query' | 'inText'> & {
  /** Gives the keyboard back after a button. */
  after: () => void;
};

/** What the commands and the Equation tab do with the caret of now. */
export class EquationLink implements Now {
  private now: Now | null = null;

  follow(now: Now): void {
    this.now = now;
  }

  readonly run: Now['run'] = async (cmd) => this.now?.run(cmd) ?? null;
  readonly query: Now['query'] = async (cmd) => this.now?.query(cmd) ?? null;
  readonly inText = (): boolean => !!this.now?.inText();
  readonly after = (): void => this.now?.after();
}

export function useEquationInPlace({
  host,
  sheet,
  selected,
  refresh,
  fail,
  onGone,
}: {
  host: SheetHost | null;
  sheet: number;
  /** The only selected object, when it has an equation. */
  selected: number | null;
  refresh: () => Promise<void>;
  fail: (e: unknown) => void;
  /** An empty equation was left and went. */
  onGone: () => void;
}): EquationInPlace {
  const [state, setState] = useState<Shown | null>(null);
  const [latex, setLatex] = useState(false);
  const at = useRef<Caret | null>(null);
  const text = useRef(false);
  const inText = useCallback(() => text.current, []);
  const queue = useRef<Promise<unknown>>(Promise.resolve());
  const latest = useRef({ host, sheet, selected, latex, refresh, fail, onGone });
  useEffect(() => {
    latest.current = { host, sheet, selected, latex, refresh, fail, onGone };
  });

  /** Keys come faster than answers: each command starts from the caret the one before left. */
  const queued = useCallback(<T,>(job: () => Promise<T | null>): Promise<T | null> => {
    const next = queue.current.then(job).catch((e: unknown) => {
      at.current = null;
      setState(null);
      latest.current.fail(e);
      return null;
    });
    queue.current = next;
    return next;
  }, []);

  const send = useCallback(
    async (where: { sheet: number; index: number }, cmd: SlideCommand): Promise<Answer | null> => {
      const { host: h, latex: form, refresh: again, onGone: gone } = latest.current;
      if (!h) return null;
      const own =
        at.current?.sheet === where.sheet && at.current.index === where.index ? at.current : null;
      const r = await h.exec<SheetMathResult>({
        cmd: 'shapeMath',
        ...where,
        command: cmd,
        ...(own?.caret && { caret: own.caret }),
        latex: cmd.cmd === 'mathLatex' ? cmd.on : form,
        join: !!own?.typed,
      });
      if (cmd.cmd === 'mathStructures') return { structures: r.structures ?? undefined };
      at.current = r.caret && { ...where, caret: r.caret, typed: r.typed };
      text.current = !!r.math?.text;
      setState(r.math && { ...where, math: r.math, frame: r.frame });
      if (r.changed) await again();
      if (r.gone) gone();
      return { math: r.math ?? undefined, error: r.error ?? undefined };
    },
    [],
  );

  const target = () => {
    const { sheet: s, selected: index } = latest.current;
    return index === null ? null : { sheet: s, index };
  };
  const run = useCallback(
    (cmd: SlideCommand) => {
      const where = target();
      if (!where) return Promise.resolve(null);
      return queued(async () => {
        if (cmd.cmd !== 'undo' && cmd.cmd !== 'redo') return send(where, cmd);
        const { host: h, latex: on, refresh: again } = latest.current;
        await (cmd.cmd === 'undo' ? h?.undo() : h?.redo());
        await again();
        if (at.current) at.current.typed = false;
        // The caret in what the equation is now; undone altogether, there is none.
        return send(where, { cmd: 'mathLatex', on }).catch(() => {
          at.current = null;
          setState(null);
          return null;
        });
      });
    },
    [queued, send],
  );
  const query = useCallback(
    (cmd: SlideCommand) => {
      const where = target();
      return where ? queued(() => send(where, cmd)) : Promise.resolve(null);
    },
    [queued, send],
  );
  const enter = useCallback(
    (index: number, point?: [number, number]) =>
      queued(() =>
        send(
          { sheet: latest.current.sheet, index },
          { cmd: 'mathEnter', ...(point ? { at: point } : { end: true }) },
        ),
      ),
    [queued, send],
  );

  // Another object or sheet was chosen: an equation left empty goes.
  const shown = state && state.sheet === sheet && state.index === selected ? state : null;
  const left = state !== null && shown === null;
  useEffect(() => {
    if (!left) return;
    void queued(async () => {
      const own = at.current;
      const { sheet: s, selected: i } = latest.current;
      if (!own || (own.sheet === s && own.index === i)) return null;
      return send(own, { cmd: 'mathMove', motion: 'exit' });
    });
  }, [left, queued, send]);

  return useMemo(
    () => ({ shown, latex, setLatex, inText, run, query, enter }),
    [shown, latex, inText, run, query, enter],
  );
}

/** The frame, empty slots, selection and caret of the equation, with the keyboard in it. */
export function EquationOverlay({
  equation,
  shown,
  box,
  scale,
  label,
  onLeave,
  onShortcut,
}: {
  equation: EquationInPlace;
  shown: Shown;
  /** The object in CSS px over the grid. */
  box: Box;
  scale: number;
  label: string;
  onLeave: () => void;
  onShortcut: (e: KeyboardEvent) => boolean;
}) {
  const { math, frame, index } = shown;
  const [ox, oy] = [box.left - frame[0] * scale, box.top - frame[1] * scale];
  const rect = (b: SlideBox, name: string | undefined, key: string) => (
    <rect
      key={key}
      className={name}
      x={(b.cx - b.w / 2) * scale}
      y={(b.cy - b.h / 2) * scale}
      width={b.w * scale}
      height={b.h * scale}
      transform={b.rot ? `rotate(${b.rot} ${b.cx * scale} ${b.cy * scale})` : undefined}
    />
  );
  const [x1, y1, x2, y2] = math.caret.map((v) => v * scale) as [number, number, number, number];
  const place = (e: PointerEvent<SVGRectElement>) => {
    if (e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    const svg = e.currentTarget.ownerSVGElement?.getBoundingClientRect();
    if (svg) {
      void equation.enter(index, [
        (e.clientX - svg.left) / scale - frame[0],
        (e.clientY - svg.top) / scale - frame[1],
      ]);
    }
  };
  const z = math.zone;
  return (
    <div className={styles.mathLayer} style={{ left: ox, top: oy }}>
      <svg className={styles.mathDrawing} data-testid="sheet-math">
        {rect(z, styles.mathZone, 'zone')}
        {math.placeholders.map((b, i) => rect(b, styles.mathSlot, `p${i}`))}
        {math.rects.map((b, i) => rect(b, styles.mathSelected, `s${i}`))}
        <line
          className={styles.mathCaret}
          data-testid="sheet-math-caret"
          x1={x1}
          y1={y1}
          x2={x2}
          y2={y2}
        />
        <rect
          className={styles.mathHit}
          data-testid="sheet-math-zone"
          x={(z.cx - z.w / 2) * scale}
          y={(z.cy - z.h / 2) * scale}
          width={z.w * scale}
          height={z.h * scale}
          transform={z.rot ? `rotate(${z.rot} ${z.cx * scale} ${z.cy * scale})` : undefined}
          onPointerDown={place}
          // The object below is not taken by the mouse.
          onMouseDown={(e) => {
            e.preventDefault();
            e.stopPropagation();
          }}
        />
      </svg>
      <MathEditor
        key={index}
        math={math}
        scale={scale}
        label={label}
        controller={{ run: equation.run, redoOrRepeat: () => equation.run({ cmd: 'redo' }) }}
        onLeave={onLeave}
        onShortcut={onShortcut}
      />
    </div>
  );
}
