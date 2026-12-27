/**
 * Typing into the selected shape. A text box lies over the shape and has the keyboard while the
 * shape is selected, unseen until something is typed, so an input method composes the first
 * letter in place; keys that do not write go to the grid. The text is set as one undo step when
 * the box is left; until then the engine draws the shape without its text.
 */
import type { SheetHost, SheetShapeText } from '@blueoffice/platform';
import {
  useCallback,
  useEffect,
  useImperativeHandle,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
  type Ref,
} from 'react';
import type { Box } from './shapes';
import styles from './SheetEditor.module.css';

export interface ShapeTextHandle {
  /** Takes the keyboard; `false` when the object takes no text. */
  focus: () => boolean;
  /** The box, once the text of the shape was read. */
  box: () => HTMLTextAreaElement | null;
}

export interface ShapeTextProps {
  host: SheetHost;
  sheet: number;
  index: number;
  /** Changes with the workbook. */
  revision: number;
  /** The shape in CSS px over the grid. */
  box: Box;
  scale: number;
  label: string;
  /** A key while nothing is typed. */
  onKey: (e: ReactKeyboardEvent<HTMLTextAreaElement>) => void;
  /** Runs a shortcut of the window (Ctrl+S) after the text was set. */
  onShortcut: (e: ReactKeyboardEvent<HTMLTextAreaElement>) => (() => void) | null;
  /** The engine's drawing changed. */
  onChanged: () => Promise<void>;
  fail: (e: unknown) => void;
  handle: Ref<ShapeTextHandle>;
  /** Show the caret behind the text (a double click on the shape). */
  open: boolean;
  onOpened: () => void;
  /** The box takes keys now, or never will: those pressed since the click can follow. */
  onReady: () => void;
}

const JUSTIFY = { top: 'flex-start', middle: 'center', bottom: 'flex-end' } as const;

export function ShapeTextEditor(p: ShapeTextProps) {
  const { host, sheet, index, revision, scale, open, onOpened } = p;
  const [look, setLook] = useState<SheetShapeText | null>(null);
  const [active, setActive] = useState(false);
  const ref = useRef<HTMLTextAreaElement>(null);
  const typing = useRef(false);
  /** The text when typing began. */
  const was = useRef('');
  /** Counts the texts set: an answer read before the last one is out of date. */
  const texts = useRef(0);
  const latest = useRef(p);
  useEffect(() => {
    latest.current = p;
  });

  useEffect(() => {
    let cancelled = false;
    const asked = texts.current;
    void host
      .exec<SheetShapeText | null>({ cmd: 'shapeText', sheet, index })
      .then((r) => {
        if (!cancelled && !typing.current && asked === texts.current) setLook(r);
      })
      .catch(() => !cancelled && latest.current.onReady());
    return () => {
      cancelled = true;
    };
  }, [host, sheet, index, revision]);

  /** As high as its text, so the text stands where the shape has it. */
  const fit = () => {
    const el = ref.current;
    if (!el) return;
    el.style.height = '0';
    el.style.height = `${el.scrollHeight}px`;
  };

  const begin = useCallback(() => {
    if (typing.current) return;
    typing.current = true;
    was.current = look?.text ?? '';
    setActive(true);
    void host
      .exec({ cmd: 'typeInShape', sheet, index })
      .then(() => latest.current.onChanged())
      .catch(latest.current.fail);
  }, [host, sheet, index, look]);

  // The present text, with the caret behind it: typing adds to it.
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el || !look || typing.current) return;
    el.value = look.text;
    el.setSelectionRange(el.value.length, el.value.length);
    const has = document.activeElement;
    // The grid had the keyboard while the text was read.
    if (has === document.body || has?.matches('[data-grid-input]'))
      el.focus({ preventScroll: true });
  }, [look]);
  useEffect(() => {
    if (look) latest.current.onReady();
  }, [look]);
  useEffect(() => {
    if (!open || !look) return;
    onOpened();
    ref.current?.focus({ preventScroll: true });
    begin();
  }, [open, look, onOpened, begin]);
  useLayoutEffect(fit);

  const commit = useCallback(async () => {
    if (!typing.current) return;
    typing.current = false;
    setActive(false);
    const text = ref.current?.value ?? was.current;
    // What is typed before the engine has answered is added to this text.
    texts.current += 1;
    setLook((l) => l && { ...l, text });
    try {
      await host.exec(
        text === was.current
          ? { cmd: 'typeInShape', sheet }
          : { cmd: 'setShapeText', sheet, index, text },
      );
    } catch (e) {
      await host.exec({ cmd: 'typeInShape', sheet }).catch(() => {});
      latest.current.fail(e);
    }
    await latest.current.onChanged();
  }, [host, sheet, index]);

  // Another object, a cell or another sheet was chosen.
  const leave = useRef(commit);
  useLayoutEffect(() => {
    leave.current = commit;
  }, [commit]);
  useLayoutEffect(() => {
    const el = ref;
    return () => {
      // The box is still there when the effects are taken down.
      if (el.current) void leave.current();
    };
  }, []);

  useImperativeHandle(p.handle, () => ({
    focus: () => {
      ref.current?.focus({ preventScroll: true });
      return !!ref.current;
    },
    box: () => ref.current,
  }));

  if (!look) return null;
  const [l, t, r, b] = look.insets.map((v) => v * scale) as [number, number, number, number];
  const family = `"${look.font}", Calibri, Carlito, sans-serif`;
  return (
    <div
      className={styles.shapeText}
      data-active={active || undefined}
      style={{
        left: p.box.x,
        top: p.box.y,
        width: p.box.w,
        height: p.box.h,
        padding: `${t}px ${r}px ${b}px ${l}px`,
        justifyContent: JUSTIFY[look.anchor],
        transform: look.rotation ? `rotate(${look.rotation}deg)` : undefined,
      }}
    >
      <textarea
        ref={ref}
        data-testid="shape-text"
        aria-label={p.label}
        spellCheck={false}
        autoComplete="off"
        wrap={look.wrap ? 'soft' : 'off'}
        style={{
          fontFamily: family,
          fontSize: look.size * scale,
          fontWeight: look.bold ? 700 : 400,
          fontStyle: look.italic ? 'italic' : undefined,
          color: look.color,
          textAlign: look.align,
        }}
        onCompositionStart={begin}
        onInput={() => {
          begin();
          fit();
        }}
        onBlur={() => void commit()}
        onKeyDown={(e) => {
          if (e.nativeEvent.isComposing) return;
          if (!typing.current) {
            if ((e.key === 'F2' || e.key === 'Enter') && !e.ctrlKey && !e.altKey) {
              e.preventDefault();
              begin();
            } else p.onKey(e);
            return;
          }
          // The keys of the text stay in it.
          e.stopPropagation();
          if (e.key === 'Escape') {
            e.preventDefault();
            void commit();
            return;
          }
          const run = p.onShortcut(e);
          if (!run) return;
          e.preventDefault();
          void commit().then(run);
        }}
      />
    </div>
  );
}
