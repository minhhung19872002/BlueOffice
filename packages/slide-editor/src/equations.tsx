/**
 * Equations on slides (CORE-MATH-009): Insert › Equation with its ready-made ones, and the box
 * that changes the content of the selected equation. The engine reads and writes the linear form
 * (`equation`, `insertEquation`, `setEquation`).
 */
import { useState } from 'react';
import { EquationDialog, EquationMenuPanel } from '@blueoffice/editor';

import type { SlideEditResult } from '@blueoffice/platform';
import type { RibbonItem } from '@blueoffice/ui';
import type { SlideController } from './controller';

type Equations = NonNullable<SlideEditResult['equation']>;
type Ctrl = Pick<SlideController, 'run' | 'query'>;

/** The equations of the selected box, `null` when it has none that can be edited. */
export async function selectedEquations(ctrl: Ctrl): Promise<Equations | null> {
  const q = (await ctrl.query({ cmd: 'equation' }))?.equation;
  return q && q.id !== null && q.items.some((i) => i !== null) ? q : null;
}

/** Equation ▾: the ready-made equations drawn as they come out, then a new one. */
export function equationMenu(item: RibbonItem, ctrl: Ctrl, onNew: () => void): RibbonItem {
  return {
    ...item,
    menuContent: (close) => (
      <EquationMenuPanel
        load={async () => (await ctrl.query({ cmd: 'equation' }))?.equation?.templates ?? []}
        onPick={(e) => void ctrl.run({ cmd: 'insertEquation', text: e.linear })}
        onNew={onNew}
        close={close}
      />
    ),
  };
}

/** The equation box: a new equation, or one of the `equations` of the selected shape. */
export function SlideEquationDialog({
  t,
  ctrl,
  equations,
  onClose,
}: {
  t: (key: string) => string;
  ctrl: Ctrl;
  /** What `equation` answered; the shape's equations are edited when it has some. */
  equations: Equations;
  onClose: () => void;
}) {
  const own = equations.items.flatMap((info, index) => (info ? [{ info, index }] : []));
  const [at, setAt] = useState(0);
  const one = equations.id === null ? undefined : own[at];
  return (
    <EquationDialog
      // Another equation of the box starts from its own text.
      key={at}
      initial={one?.info ?? null}
      templates={equations.templates}
      box
      onClose={onClose}
      onInsert={(text, latex) => {
        onClose();
        void ctrl.run(
          one && equations.id !== null
            ? { cmd: 'setEquation', id: equations.id, index: one.index, text, latex }
            : { cmd: 'insertEquation', text, latex },
        );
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
