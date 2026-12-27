/**
 * Equations on slides (CORE-MATH-009, CORE-MATH-011): Insert › Equation with its ready-made ones,
 * the Equation tab, and the box that changes the content of the selected equation. The engine reads and writes the linear form
 * (`equation`, `insertEquation`, `setEquation`).
 */
import { useState } from 'react';
import {
  type CommandRegistry,
  EquationDialog,
  equationInsertGroups,
  EquationMenuPanel,
} from '@blueoffice/editor';

import type { SlideCommand, SlideEditResult } from '@blueoffice/platform';
import type { RibbonItem, RibbonTab } from '@blueoffice/ui';
import type { SlideController } from './controller';

type Equations = NonNullable<SlideEditResult['equation']>;
type Ctrl = Pick<SlideController, 'run' | 'query'>;
/** What the Equation tab needs of an editor; the sheet has its own. */
export interface EquationRunner {
  run: (cmd: SlideCommand) => Promise<unknown>;
  query: (cmd: SlideCommand) => Promise<Pick<SlideEditResult, 'structures'> | null>;
}

/** The equations of the selected box, `null` when it has none that can be edited. */
export async function selectedEquations(ctrl: Ctrl): Promise<Equations | null> {
  const q = (await ctrl.query({ cmd: 'equation' }))?.equation;
  return q && q.id !== null && q.items.some((i) => i !== null) ? q : null;
}

/** Equation ▾: the ready-made equations drawn as they come out, a new one, the equation box. */
export function equationMenu(
  item: RibbonItem,
  ctrl: Ctrl,
  onNew: () => void,
  dialog: { label: string; run: () => void },
): RibbonItem {
  return {
    ...item,
    menuContent: (close) => (
      <EquationMenuPanel
        load={async () => (await ctrl.query({ cmd: 'equation' }))?.equation?.templates ?? []}
        onPick={(e) => void ctrl.run({ cmd: 'insertEquation', text: e.linear })}
        onNew={onNew}
        extra={[{ id: 'equation.dialog', enabled: true, ...dialog }]}
        close={close}
      />
    ),
  };
}

/** The Equation tab: the tools of the equation with the caret, or of the selected box. */
export function slideEquationTab({
  t,
  ctrl,
  menu,
  item,
  latex,
  math,
  after,
}: {
  t: (key: string) => string;
  ctrl: EquationRunner;
  /** Equation ▾. */
  menu: RibbonItem;
  item: (id: string, label: string) => RibbonItem;
  /** The linear form is LaTeX. */
  latex: boolean;
  math: SlideEditResult['math'];
  /** The keyboard goes back to the equation. */
  after: () => void;
}): RibbonTab {
  const run = (cmd: SlideCommand) => void ctrl.run(cmd).then(after);
  const named = (id: string, checked: boolean): RibbonItem => ({
    ...item(`equation.${id}`, t(`commands.equation.${id}`)),
    size: 'small',
    labelled: true,
    iconName: `eq.${id}`,
    checked,
  });
  const entry = (id: string): RibbonItem => ({
    ...item(`equation.${id}`, t(`equation.convert.${id}`)),
    tooltip: undefined,
    iconName: '',
  });
  return {
    id: 'equationTools',
    context: 'equation',
    label: t('ribbon.objectTabs.equation'),
    groups: [
      { id: 'equationEdit', label: t('equation.groups.tools'), items: [menu] },
      {
        id: 'equationConvert',
        label: t('equation.groups.conversions'),
        smallColumns: true,
        items: [
          named('unicode', !latex),
          named('latex', latex),
          named('text', !!math?.text),
          {
            id: 'equation.convert',
            label: t('ribbon.objectTabs.groupConvert'),
            iconName: 'eq.convert',
            size: 'large',
            menuOnly: true,
            compactMenu: true,
            onSelect: () => {},
            menu: ['professional', 'linear', 'professionalAll', 'linearAll'].map(entry),
          },
        ],
      },
      ...equationInsertGroups({
        t,
        disabled: false,
        insert: (text) => run({ cmd: 'mathInsert', text }),
        query: async (gallery) =>
          (await ctrl.query({ cmd: 'mathStructures', gallery }))?.structures ?? null,
        pick: (id) => run({ cmd: 'mathStructure', id }),
      }),
    ],
  };
}

/** The commands of the Equation tab; `latex` hears which linear form is in use. */
export function registerEquationCommands<
  S extends { isEquation?: boolean; shapeEquation?: boolean },
>(
  registry: CommandRegistry<S>,
  run: (cmd: SlideCommand) => Promise<unknown>,
  {
    latex,
    inText,
    after,
  }: {
    latex: (on: boolean) => void;
    /** Whether what is typed in the equation is ordinary text. */
    inText: () => boolean;
    after: () => void;
  },
): void {
  const add = (id: string, cmd: () => SlideCommand) =>
    registry.register({
      id: `equation.${id}`,
      isEnabled: (s) => !!(s.isEquation ?? s.shapeEquation),
      run: async () => {
        await run(cmd());
        after();
      },
    });
  const form = (on: boolean) => () => {
    latex(on);
    return { cmd: 'mathLatex' as const, on };
  };
  add('unicode', form(false));
  add('latex', form(true));
  add('text', () => ({ cmd: 'mathText', on: !inText() }));
  add('professional', () => ({ cmd: 'mathFormat', linear: false }));
  add('linear', () => ({ cmd: 'mathFormat', linear: true }));
  add('professionalAll', () => ({ cmd: 'mathFormat', linear: false, all: true }));
  add('linearAll', () => ({ cmd: 'mathFormat', linear: true, all: true }));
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
