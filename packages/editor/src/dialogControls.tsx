/** Controls shared by the desktop-style dialogs of BlueDoc: colour box, drawn line list. */
import { useTranslation } from '@blueoffice/i18n';
import type { EditCommand, EditResult } from '@blueoffice/platform';
import { MenuCloseContext, type Translate } from '@blueoffice/ui';
import { useEffect, useRef, useState } from 'react';
import own from './dialogControls.module.css';
import { ColorPalette, colorTextName, cssColor } from './DocColorPalette';

export type Run = (cmd: EditCommand) => Promise<EditResult | null>;
/** Commands sent together: one undo step. */
export type RunSteps = (cmds: EditCommand[]) => Promise<unknown>;

/** `steps` when the editor gives it, else the commands one after the other. */
export async function sendSteps(
  run: Run,
  steps: RunSteps | undefined,
  cmds: EditCommand[],
): Promise<void> {
  if (cmds.length === 0) return;
  if (steps && cmds.length > 1) await steps(cmds);
  else for (const c of cmds) await run(c);
}

/** A colour box: the colour chosen and, below it, the palette. `null` = automatic / no colour. */
export function ColorDrop({
  value,
  onChange,
  kind = 'color',
  testId,
  label,
  disabled,
}: {
  value: string | null;
  onChange: (hex: string | null) => void;
  kind?: 'color' | 'shading';
  testId: string;
  label: string;
  disabled?: boolean;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    if (!open) return;
    box.current?.querySelector<HTMLElement>('[data-color][tabindex="0"]')?.focus();
    const away = (e: PointerEvent) => {
      if (!box.current?.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener('pointerdown', away, true);
    return () => document.removeEventListener('pointerdown', away, true);
  }, [open]);
  const name = value
    ? colorTextName(value, t as Translate)
    : t(kind === 'color' ? 'font.automatic' : 'font.noFill');
  const close = () => {
    setOpen(false);
    box.current?.querySelector('button')?.focus();
  };
  return (
    <span
      ref={box}
      className={own.colorDrop}
      // A press on the palette is not a press on the label around the box.
      onClick={(e) => {
        if (open) e.preventDefault();
      }}
      // Escape closes the palette, not the dialog.
      onKeyDownCapture={(e) => {
        if (!open || e.key !== 'Escape') return;
        e.preventDefault();
        e.stopPropagation();
        e.nativeEvent.stopImmediatePropagation();
        close();
      }}
    >
      <button
        type="button"
        className={own.colorButton}
        data-testid={testId}
        data-value={value ?? ''}
        aria-label={`${label} ${name}`}
        aria-expanded={open}
        disabled={disabled}
        onClick={(e) => {
          e.preventDefault();
          setOpen((o) => !o);
        }}
      >
        <span
          className={own.colorSample}
          style={{ background: cssColor(value, kind === 'color' ? '#000' : 'transparent') }}
        />
        <span className={own.colorName}>{name}</span>
        <Arrow />
      </button>
      {open && (
        <span className={own.colorPanel}>
          <MenuCloseContext.Provider value={close}>
            <ColorPalette
              kind={kind}
              value={value}
              testId={testId}
              onPick={(hex) => {
                onChange(hex);
                close();
              }}
            />
          </MenuCloseContext.Provider>
        </span>
      )}
    </span>
  );
}

const Arrow = () => (
  <svg viewBox="0 0 8 5" width="8" height="5" aria-hidden="true">
    <path d="M1 1l3 3 3-3z" fill="currentColor" />
  </svg>
);

/** Border line styles (§17.18.2 ST_Border), in the order of the list. */
export const BORDER_LINES = [
  'single',
  'dotted',
  'dashSmallGap',
  'dashed',
  'dotDash',
  'dotDotDash',
  'double',
  'triple',
  'thinThickSmallGap',
  'thickThinSmallGap',
  'wave',
  'thick',
] as const;

const DASHES: Record<string, string> = {
  dotted: '2 3',
  dashSmallGap: '6 2',
  dashed: '7 5',
  dotDash: '8 4 2 4',
  dotDotDash: '8 3 2 3 2 3',
};
/** Lines of a compound style: distance from the middle and thickness. */
const COMPOUND: Record<string, [number, number][]> = {
  double: [
    [-2, 1],
    [2, 1],
  ],
  triple: [
    [-3, 1],
    [0, 1],
    [3, 1],
  ],
  thinThickSmallGap: [
    [-2.5, 1],
    [1, 3],
  ],
  thickThinSmallGap: [
    [-1, 3],
    [2.5, 1],
  ],
  thick: [[0, 3]],
};

/** A line of a border style, drawn across `width`. */
export function LineSample({
  style,
  color = 'currentColor',
  width = 100,
}: {
  style: string;
  color?: string;
  width?: number;
}) {
  return (
    <svg width={width} height="12" viewBox={`0 0 ${width} 12`} aria-hidden="true">
      {style === 'wave' ? (
        <path
          d={`M0 6${Array.from({ length: Math.ceil(width / 8) }, () => 'q2 -4 4 0t4 0').join('')}`}
          fill="none"
          stroke={color}
        />
      ) : (
        (COMPOUND[style] ?? [[0, 1]]).map(([dy, w]) => (
          <line
            key={dy}
            x1="0"
            x2={width}
            y1={6 + dy}
            y2={6 + dy}
            stroke={color}
            strokeWidth={w}
            strokeDasharray={DASHES[style]}
          />
        ))
      )}
    </svg>
  );
}

/** The list of drawn lines of Borders and Shading. */
export function LineList({
  value,
  onChange,
  label,
  color,
  testId,
}: {
  value: string;
  onChange: (style: string) => void;
  label: string;
  color?: string;
  testId: string;
}) {
  const { t } = useTranslation();
  const list = useRef<HTMLDivElement>(null);
  const styles: readonly string[] = (BORDER_LINES as readonly string[]).includes(value)
    ? BORDER_LINES
    : [value, ...BORDER_LINES];
  useEffect(() => {
    list.current?.querySelector('[aria-selected="true"]')?.scrollIntoView?.({ block: 'nearest' });
  }, [value]);
  return (
    <div
      ref={list}
      role="listbox"
      aria-label={label}
      data-testid={testId}
      data-value={value}
      className={own.lineList}
      onKeyDown={(e) => {
        const step = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
        if (!step) return;
        e.preventDefault();
        const next = styles[styles.indexOf(value) + step];
        if (!next) return;
        onChange(next);
        list.current?.querySelector<HTMLElement>(`[data-line="${next}"]`)?.focus();
      }}
    >
      {styles.map((s) => (
        <button
          key={s}
          type="button"
          role="option"
          aria-selected={s === value}
          tabIndex={s === value ? 0 : -1}
          data-line={s}
          data-testid={`${testId}-${s}`}
          aria-label={t(`dlg.borders.lines.${s}`, { defaultValue: s })}
          title={t(`dlg.borders.lines.${s}`, { defaultValue: s })}
          onClick={() => onChange(s)}
        >
          <LineSample style={s} color={color} />
        </button>
      ))}
    </div>
  );
}
