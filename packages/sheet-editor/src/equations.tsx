/**
 * Equations over the cells: Insert › Equation with its ready-made ones, and the box that changes
 * the content of an equation. The engine reads and writes the linear form (`equation`,
 * `insertEquation`, `setEquation`).
 */
import { useState } from 'react';
import { EquationDialog, EquationMenuPanel } from '@blueoffice/editor';
import { useTranslation } from '@blueoffice/i18n';

import type { SheetEquations, SheetHost } from '@blueoffice/platform';
import type { RibbonItem } from '@blueoffice/ui';

/** What the box is open for: a new equation (`index` null) or those of a shape. */
export interface EquationBox {
  sheet: number;
  index: number | null;
  equations: SheetEquations;
}

/** The equations of shape `index` for the box, `null` when it has none that can be edited. */
export async function shapeEquations(
  host: SheetHost,
  sheet: number,
  index: number,
): Promise<EquationBox | null> {
  const equations = await host.exec<SheetEquations>({ cmd: 'equation', sheet, index });
  return equations.items.some((i) => i !== null) ? { sheet, index, equations } : null;
}

/** Equation ▾: the ready-made equations drawn as they come out, then a new one. */
export function equationMenu(
  item: RibbonItem,
  host: SheetHost | null,
  sheet: number,
  onPick: (text: string) => void,
  dialog: { label: string; run: () => void },
): RibbonItem {
  if (!host) return item;
  return {
    ...item,
    menuContent: (close) => (
      <EquationMenuPanel
        load={async () => (await host.exec<SheetEquations>({ cmd: 'equation', sheet })).templates}
        onPick={(e) => onPick(e.linear)}
        onNew={item.onSelect}
        extra={[{ id: 'equation.dialog', enabled: true, ...dialog }]}
        close={close}
      />
    ),
  };
}

/** The equation box. */
export function SheetEquationDialog({
  box,
  onApply,
  onClose,
}: {
  box: EquationBox;
  /** `item`: the place of the equation among those of the shape, `null` for a new one. */
  onApply: (text: string, latex: boolean, item: number | null) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const own = box.equations.items.flatMap((info, index) => (info ? [{ info, index }] : []));
  const [at, setAt] = useState(0);
  const one = box.index === null ? undefined : own[at];
  return (
    <EquationDialog
      // Another equation of the box starts from its own text.
      key={at}
      initial={one?.info ?? null}
      templates={box.equations.templates}
      box
      onClose={onClose}
      onInsert={(text, latex) => {
        onClose();
        onApply(text, latex, one?.index ?? null);
      }}
    >
      {one && own.length > 1 && (
        <label>
          {t('equation.which')}{' '}
          <select
            data-testid="equation-which"
            value={at}
            onChange={(e) => setAt(Number(e.target.value))}
          >
            {own.map(({ info, index }, i) => (
              <option key={index} value={i}>
                {`${i + 1}: ${info.linear}`}
              </option>
            ))}
          </select>
        </label>
      )}
    </EquationDialog>
  );
}
