/**
 * The hyperlink, macro and default look of the objects over the cells (ECMA-376 Part 1,
 * §21.1.2.3.5 hlinkClick, §20.5.2.29 sp `macro`, §20.1.6.7 objectDefaults). Macros are only
 * kept with their object, never run.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { SheetCommand, SheetDrawing, SheetHost, SheetObjectLink } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useId, useState } from 'react';
import type { SheetEditorState } from './BlueSheetEditor';
import styles from './SheetEditor.module.css';

/** The objects a dialog is for. */
export interface ObjectTarget {
  sheet: number;
  /** Pictures, shapes and groups. */
  indexes: readonly number[];
  charts: readonly number[];
}

export type ObjectDialog =
  | { kind: 'objectLink'; on: ObjectTarget; link: SheetObjectLink | null }
  | { kind: 'assignMacro'; on: ObjectTarget; names: string[]; name: string };

type S = SheetEditorState;

const targetOf = (s: S): ObjectTarget => ({
  sheet: s.sheet,
  indexes: s.shapes,
  charts: s.chart === null ? [] : [s.chart],
});

/** The link of an object of the sheet. */
export async function objectLink(
  host: SheetHost,
  sheet: number,
  index: number,
): Promise<SheetObjectLink | null> {
  const all = await host.exec<SheetDrawing[]>({ cmd: 'drawings', sheet });
  return all.find((d) => d.kind === 'shapeGroup' && d.index === index)?.link ?? null;
}

/** Tells the links of objects without asking again until the workbook changes. */
export class ObjectLinks {
  private key = '';
  private links: Promise<ReadonlyMap<number, SheetObjectLink>> | null = null;

  readonly of = async (
    host: SheetHost,
    sheet: number,
    revision: number,
    index: number,
  ): Promise<SheetObjectLink | null> => {
    const key = `${sheet}:${revision}`;
    if (key !== this.key || !this.links) {
      this.key = key;
      this.links = host
        .exec<SheetDrawing[]>({ cmd: 'drawings', sheet })
        .then(
          (all) =>
            new Map(
              all.flatMap((d) =>
                d.kind === 'shapeGroup' && d.link ? [[d.index, d.link] as const] : [],
              ),
            ),
        );
    }
    try {
      return (await this.links).get(index) ?? null;
    } catch {
      this.links = null;
      return null;
    }
  };
}

export function registerObjectCommands(
  add: (id: string, run: (s: S) => Promise<void>, extra?: { isEnabled: (s: S) => boolean }) => void,
  o: {
    exec: (cmd: SheetCommand) => Promise<unknown>;
    open: (dialog: ObjectDialog) => void;
    follow: (link: SheetObjectLink) => Promise<void>;
  },
): void {
  const some = { isEnabled: (s: S) => s.shapes.length > 0 };
  const linked = { isEnabled: (s: S) => s.shapes.length > 0 && !!s.shapeKinds.link };
  add(
    'shape.link',
    async (s) => o.open({ kind: 'objectLink', on: targetOf(s), link: s.shapeKinds.link ?? null }),
    some,
  );
  add(
    'shape.openLink',
    async (s) => {
      if (s.shapeKinds.link) await o.follow(s.shapeKinds.link);
    },
    linked,
  );
  add(
    'shape.removeLink',
    async (s) => {
      await o.exec({ cmd: 'setShapeLink', sheet: s.sheet, indexes: s.shapes });
    },
    linked,
  );
  add(
    'shape.assignMacro',
    async (s) => {
      const on = targetOf(s);
      const [names, all] = await Promise.all([
        s.host.exec<string[]>({ cmd: 'macroNames' }),
        s.host.exec<SheetDrawing[]>({ cmd: 'drawings', sheet: s.sheet }),
      ]);
      const first = all.find((d) =>
        on.indexes.length
          ? d.kind === 'shapeGroup' && d.index === on.indexes[0]
          : d.kind === 'chart' && d.index === on.charts[0],
      );
      o.open({ kind: 'assignMacro', on, names, name: first?.macro ?? '' });
    },
    { isEnabled: (s) => s.shapes.length > 0 || s.chart !== null },
  );
  add(
    'shape.setDefault',
    async (s) => {
      const index = s.shapes[0];
      if (index !== undefined) await o.exec({ cmd: 'setShapeDefault', sheet: s.sheet, index });
    },
    { isEnabled: (s) => s.shapes.length === 1 && s.shapeKinds.shapes === 1 && !s.shapeKinds.group },
  );
}

/** Assign Macro: the macros of the workbook, or a name typed for one that is not there yet. */
export function AssignMacroDialog({
  names,
  name: initial,
  onApply,
  onClose,
}: {
  names: readonly string[];
  name: string;
  /** An empty name takes the macro away. */
  onApply: (name: string) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [name, setName] = useState(initial);
  const list = useId();
  // A name of the workbook, a module or a sheet, or of a macro in another file.
  const ok = !/[\r\n\t]/.test(name) && name.length <= 255;
  const apply = () => ok && onApply(name.trim());
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('sheetObjects.macro.title')}
      width={420}
      testId="sheet-assign-macro"
      footer={
        <>
          {initial && (
            <button type="button" className={styles.btn} onClick={() => onApply('')}>
              {t('sheetObjects.macro.remove')}
            </button>
          )}
          <button type="button" className={styles.btn} onClick={onClose}>
            {t('sheetEditor.dlg.cancel')}
          </button>
          <button
            type="button"
            className={styles.btnPrimary}
            data-testid="sheet-assign-macro-ok"
            disabled={!ok}
            onClick={apply}
          >
            {t('sheetEditor.dlg.ok')}
          </button>
        </>
      }
    >
      <form
        className={styles.form}
        onSubmit={(e) => {
          e.preventDefault();
          apply();
        }}
      >
        <label>
          {t('sheetObjects.macro.name')}
          <input
            data-testid="sheet-assign-macro-name"
            autoFocus
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
        </label>
        <label htmlFor={list}>{t('sheetObjects.macro.list')}</label>
        <select
          id={list}
          size={8}
          data-testid="sheet-assign-macro-list"
          value={names.includes(name) ? name : ''}
          onChange={(e) => setName(e.target.value)}
          onDoubleClick={apply}
        >
          {names.map((n) => (
            <option key={n} value={n}>
              {n}
            </option>
          ))}
        </select>
        <p>{t('sheetObjects.macro.never')}</p>
        {names.length === 0 && <p>{t('sheetObjects.macro.none')}</p>}
        <button type="submit" hidden />
      </form>
    </Dialog>
  );
}
