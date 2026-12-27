import { useTranslation } from '@blueoffice/i18n';
import type { EditCommand, EquationInfo, EquationJustify, MathState } from '@blueoffice/platform';
import { ContextMenu, type MenuLine } from '@blueoffice/ui';
import { useState, type PointerEvent as ReactPointerEvent } from 'react';
import styles from './EquationFrame.module.css';
import type { PageBox } from './Ruler';

/** Pixels between the equation and its frame (`.bo-math-zone`). */
const PAD = 2;
const JUSTIFY: EquationJustify[] = ['left', 'right', 'center', 'centerGroup'];

/** Runs `f` for the main button; the keyboard stays in the document. */
const press =
  (f: (e: ReactPointerEvent<HTMLElement>) => void) => (e: ReactPointerEvent<HTMLElement>) => {
    if (e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    f(e);
  };

/**
 * What the desktop draws around the equation being edited: a handle at its top left that selects
 * the equation and an arrow at its right with its commands (the Equation tab has them for the
 * keyboard). The frame itself is drawn with the selection.
 */
export function EquationFrame({
  box,
  math,
  equation,
  run,
  onDone,
}: {
  /** The page of the caret on screen. */
  box: PageBox;
  math: MathState;
  equation: EquationInfo | null | undefined;
  run: (c: EditCommand) => Promise<unknown>;
  /** The menu closed. */
  onDone: () => void;
}) {
  const { t } = useTranslation();
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null);
  const z = math.zone;
  const left = box.x + z.x * box.k - PAD;
  const top = box.y + z.y * box.k - PAD;
  const width = z.w * box.k + 2 * PAD;
  const height = z.h * box.k + 2 * PAD;
  const display = !!equation?.display;
  const entry = (id: string, key: string, c: EditCommand, extra = {}): MenuLine => ({
    id,
    label: t(`equation.frame.${key}`),
    onSelect: () => void run(c),
    ...extra,
  });
  const items: MenuLine[] = [
    entry(
      'equation.professional',
      'professional',
      { cmd: 'equationFormat', linear: false },
      { enabled: !!equation?.isLinear },
    ),
    entry(
      'equation.linear',
      'linear',
      { cmd: 'equationFormat', linear: true },
      { enabled: !equation?.isLinear },
    ),
    { separator: true },
    entry('equation.display', display ? 'inline' : 'display', {
      cmd: 'equationDisplay',
      display: !display,
    }),
    {
      id: 'equation.justify',
      label: t('equation.frame.justify'),
      enabled: display,
      onSelect: () => {},
      submenu: JUSTIFY.map((justify) =>
        entry(
          `equation.justify.${justify}`,
          `justification.${justify}`,
          { cmd: 'equationDisplay', display: true, justify },
          { checked: (equation?.justify ?? 'centerGroup') === justify },
        ),
      ),
    },
  ];
  return (
    <div className={styles.layer}>
      <div
        className={styles.handle}
        data-testid="equation-handle"
        title={t('equation.frame.select')}
        style={{ left: left - 12, top: top - 1 }}
        onPointerDown={press(
          () =>
            // A double click selects the equation.
            void run({
              cmd: 'click',
              page: z.page,
              x: z.x + z.w / 2,
              y: z.y + z.h / 2,
              extend: false,
              count: 2,
            }),
        )}
      >
        <svg width="4" height="14" viewBox="0 0 4 14" aria-hidden="true">
          <path d="M1 1h2v2H1zM1 6h2v2H1zM1 11h2v2H1z" fill="#555" />
        </svg>
      </div>
      <div
        className={styles.arrow}
        data-testid="equation-options"
        title={t('equation.frame.options')}
        style={{ left: left + width, top: top - 1, height: height + 2 }}
        onPointerDown={press((e) => {
          const r = e.currentTarget.getBoundingClientRect();
          setMenu({ x: r.left, y: r.bottom });
        })}
      >
        <svg width="8" height="5" viewBox="0 0 8 5" aria-hidden="true">
          <path d="M0 0h8L4 5z" fill="#555" />
        </svg>
      </div>
      {menu && (
        <ContextMenu
          x={menu.x}
          y={menu.y}
          items={items}
          label={t('equation.frame.options')}
          testId="equation-options-menu"
          onClose={() => {
            setMenu(null);
            onDone();
          }}
        />
      )}
    </div>
  );
}
