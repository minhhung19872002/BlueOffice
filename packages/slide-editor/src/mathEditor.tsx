/**
 * The keyboard inside an equation of a slide (CORE-MATH-010): an unseen text field takes the keys
 * and the input method, the engine keeps the equation and its caret, the overlay draws them.
 */
import type {
  MathMotion,
  SlideCommand,
  SlideEditResult,
  SlideMathState,
} from '@blueoffice/platform';
import { useLayoutEffect, useRef, type KeyboardEvent as ReactKeyboardEvent } from 'react';
import styles from './SlideEditor.module.css';

/** Runs the commands: the slide's controller or the sheet's. */
export interface MathRunner {
  run: (cmd: SlideCommand) => Promise<SlideEditResult | Pick<SlideEditResult, 'math'> | null>;
  redoOrRepeat: () => Promise<unknown>;
}

const MOTIONS: Record<string, MathMotion> = {
  ArrowLeft: 'left',
  ArrowRight: 'right',
  Home: 'home',
  End: 'end',
  Escape: 'exit',
};

/** Gives the keyboard back to the equation after a control of the ribbon. */
export function focusMath(): boolean {
  const el = document.querySelector<HTMLTextAreaElement>('[data-testid="slide-math-editor"]');
  el?.focus({ preventScroll: true });
  return !!el;
}

export function MathEditor({
  math,
  scale,
  label,
  controller,
  onLeave,
  onShortcut,
}: {
  math: SlideMathState;
  scale: number;
  label: string;
  controller: MathRunner;
  /** A key took the caret out of the equation. */
  onLeave?: (r: SlideEditResult) => void;
  onShortcut?: (e: KeyboardEvent) => boolean;
}) {
  const ref = useRef<HTMLTextAreaElement>(null);
  const composing = useRef(false);
  // Before the next key can arrive.
  useLayoutEffect(() => ref.current?.focus({ preventScroll: true }), []);

  const insert = (text: string) => {
    // One line: an equation has no paragraphs.
    const line = text.replace(/\s*[\r\n]+\s*/g, ' ');
    if (line) void controller.run({ cmd: 'mathInsert', text: line });
  };
  const flush = () => {
    const ta = ref.current;
    if (!ta || !ta.value) return;
    const typed = ta.value;
    ta.value = '';
    insert(typed);
  };
  /** Runs a command that may leave the equation. */
  const step = (cmd: SlideCommand) =>
    void controller.run(cmd).then((r) => {
      if (r && !r.math) onLeave?.(r as SlideEditResult);
    });

  const onKeyDown = (e: ReactKeyboardEvent<HTMLTextAreaElement>) => {
    e.stopPropagation();
    if (composing.current || e.nativeEvent.isComposing) return;
    const mod = e.ctrlKey || e.metaKey;
    const motion = MOTIONS[e.key];
    if (!mod && !e.altKey) {
      if (motion) {
        e.preventDefault();
        step({ cmd: 'mathMove', motion });
        return;
      }
      switch (e.key) {
        case 'Tab':
          e.preventDefault();
          step({ cmd: 'mathMove', motion: e.shiftKey ? 'prev' : 'next' });
          return;
        case 'Enter':
          e.preventDefault();
          void controller.run({ cmd: 'mathAutobuild' });
          return;
        case 'Backspace':
        case 'Delete':
          e.preventDefault();
          step({ cmd: 'mathDelete', back: e.key === 'Backspace' });
          return;
        case 'ArrowUp':
        case 'ArrowDown':
          e.preventDefault();
          return;
        default:
      }
    }
    if (mod && !e.altKey && /^[zy]$/i.test(e.key)) {
      e.preventDefault();
      if (e.key === 'y') void controller.redoOrRepeat();
      else step({ cmd: e.shiftKey || /^y$/i.test(e.key) ? 'redo' : 'undo' });
      return;
    }
    if ((mod || /^F\d+$/.test(e.key)) && onShortcut?.(e.nativeEvent)) e.preventDefault();
  };

  const z = math.zone;
  return (
    <textarea
      ref={ref}
      className={styles.textEditor}
      data-testid="slide-math-editor"
      aria-label={label}
      spellCheck={false}
      style={{
        // At the caret, where the window of an input method belongs.
        left: Math.min(math.caret[0], math.caret[2]) * scale,
        top: Math.min(math.caret[1], math.caret[3]) * scale,
        width: 40,
        height: Math.max(z.h * scale, 16),
        fontSize: Math.max(Math.abs(math.caret[3] - math.caret[1]) * scale * 0.8, 8),
      }}
      onCompositionStart={() => {
        composing.current = true;
      }}
      onCompositionEnd={() => {
        composing.current = false;
        flush();
      }}
      onInput={() => {
        if (!composing.current) flush();
      }}
      onKeyDown={onKeyDown}
    />
  );
}
