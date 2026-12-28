/**
 * Home tab commands with dialogs of their own: conditional formatting, Go To Special and its
 * short cuts, the kinds of paste, fill in the other directions, clear notes and links, the
 * standard column width, and today's date and time.
 */
import { useTranslation } from '@blueoffice/i18n';
import type {
  CfRuleSpec,
  FilterSpec,
  SheetCommand,
  SheetHost,
  SheetIcon,
  SheetRange,
  SpecialCells,
  SpecialKind,
  SheetObjectLink,
} from '@blueoffice/platform';
import { Dialog, DialogButtons, DialogField, DialogGroup } from '@blueoffice/ui';
import { useState } from 'react';
import type { SheetEditorState } from './BlueSheetEditor';
import type { ClearScope } from './cfMenu';
import type { QuickRule } from './cfPresets';
import { CfQuickDialog, CfRuleDialog } from './cfRuleDialog';
import type { CellPlace } from './gridCommands';
import { GoToSpecialDialog, type SpecialChoice } from './goToSpecial';
import { SizeDialog } from './homeControls';
import { MessageBox, Notice } from './messageBox';
import type { SheetPasteBase } from './pasteOptions';
import { pasteCommands, PasteSpecialDialog, type PasteChoice } from './pasteSpecial';
import type { PickRange } from './rangePick';
import styles from './sheetDialogs.module.css';

export type HomeDialog =
  | { kind: 'cfNew'; start?: CfRuleSpec }
  | { kind: 'cfQuick'; rule: QuickRule }
  | { kind: 'goSpecial' }
  | { kind: 'pasteSpecial' }
  | { kind: 'fillSheets' }
  | { kind: 'justify'; range: SheetRange }
  | { kind: 'defaultWidth'; size: number }
  | { kind: 'notice'; title: string; text: string };

/** The ranges `clearCf` works on for each choice of Clear Rules. */
export function clearRanges(
  scope: ClearScope,
  selection: readonly SheetRange[],
  table: SheetRange | null | undefined,
  pivot: SheetRange | null | undefined,
): readonly SheetRange[] {
  if (scope === 'sheet') return [{ r0: 0, c0: 0, r1: 1_048_575, c1: 16_383 }];
  if (scope === 'table') return table ? [table] : [];
  if (scope === 'pivot') return pivot ? [pivot] : [];
  return selection;
}

/** Several commands as one undo step. */
export const oneStep = (cmds: SheetCommand[]): SheetCommand =>
  cmds.length === 1 ? cmds[0]! : { cmd: 'batch', cmds };

/** Today's date or the time as it is typed into a cell. */
export function nowText(what: 'date' | 'time', language: string, now = new Date()): string {
  return new Intl.DateTimeFormat(
    language,
    what === 'date'
      ? { day: 'numeric', month: 'numeric', year: 'numeric' }
      : { hour: 'numeric', minute: '2-digit' },
  )
    .format(now)
    .replace(/[\u202f\u00a0]/g, ' ');
}

/** Paste menu: command and what it pastes. */
export const PASTES: readonly [string, PasteChoice][] = [
  ['edit.pasteFormulas', { kind: 'formulas' }],
  ['edit.pasteFormulasNumbers', { kind: 'formulasNumbers' }],
  ['edit.pasteSource', { kind: 'sourceTheme' }],
  ['edit.pasteNoBorders', { kind: 'noBorders' }],
  ['edit.pasteWidths', { kind: 'widths' }],
  ['edit.pasteTranspose', { kind: 'all', transpose: true }],
  ['edit.pasteMergeRules', { kind: 'mergeRules' }],
  ['edit.pasteValues', { kind: 'values' }],
  ['edit.pasteValuesNumbers', { kind: 'valuesNumbers' }],
  ['edit.pasteValuesFormats', { kind: 'valuesFormats' }],
  ['edit.pasteFormats', { kind: 'formats' }],
  ['edit.pasteLink', { kind: 'link' }],
  ['edit.pastePicture', { kind: 'picture' }],
  ['edit.pasteLinkedPicture', { kind: 'linkedPicture' }],
];
/** Find & Select menu: command and the cells it selects. */
const SPECIALS: readonly [string, SpecialKind][] = [
  ['edit.goFormulas', 'formulas'],
  ['edit.goConstants', 'constants'],
  ['edit.goNotes', 'comments'],
  ['edit.goConditional', 'conditionalFormats'],
  ['edit.goValidation', 'validation'],
];
/** Cells selected by a key alone. */
const KEY_SPECIALS: readonly [string, SpecialKind | 'currentRegion'][] = [
  ['edit.goVisible', 'visible'],
  ['edit.goArray', 'currentArray'],
  ['edit.goRegion', 'currentRegion'],
  ['edit.goRowDifferences', 'rowDifferences'],
  ['edit.goColumnDifferences', 'columnDifferences'],
];
export const PASTE_MENU = ['edit.paste', ...PASTES.map(([id]) => id), 'edit.pasteSpecial'];
export const FIND_MENU = [
  'edit.find',
  'edit.replace',
  'edit.goto',
  'edit.goToSpecial',
  ...SPECIALS.map(([id]) => id),
  'edit.selectObjects',
  'arrange.selectionPane',
];
export const FILL_MENU = [
  'edit.fillDown',
  'edit.fillRight',
  'edit.fillUp',
  'edit.fillLeft',
  'edit.fillSheets',
  'edit.fillSeries',
  'edit.fillJustify',
  'data.flashFill',
];

/** The floating bar over the shortcut menu of cells: ribbon commands. */
export const MINI_BAR: readonly string[] = [
  'format.fontName',
  'format.fontSize',
  'format.fontGrow',
  'format.fontShrink',
  'format.bold',
  'format.italic',
  'format.fillColorLast',
  'format.fontColorLast',
  'format.bordersLast',
  'format.currency',
  'format.percent',
  'format.comma',
  'format.decimalInc',
  'format.decimalDec',
  'format.mergeCenter',
  'format.painter',
];

/** The cells a formula reads and the formulas that read a cell, on any sheet. */
const LINKED = [
  ['edit.goPrecedents', 'precedents', '['],
  ['edit.goDependents', 'dependents', ']'],
] as const;

type Add = (
  id: string,
  run: (s: SheetEditorState) => Promise<unknown>,
  extra?: { shortcut?: string; isEnabled?: (s: SheetEditorState) => boolean },
) => unknown;

const rangeOf = (s: SheetEditorState): SheetRange => {
  const { anchor, focus } = s.selection;
  return {
    r0: Math.min(anchor.row, focus.row),
    c0: Math.min(anchor.col, focus.col),
    r1: Math.max(anchor.row, focus.row),
    c1: Math.max(anchor.col, focus.col),
  };
};
export const rangesOf = (s: SheetEditorState): SheetRange[] =>
  s.ranges.map(({ r0, c0, r1, c1 }) => ({ r0, c0, r1, c1 }));

/** What the Home commands need of the grid, as it is now: the commands are built once. */
export interface GridTools {
  selectRanges: (ranges: SheetRange[]) => void;
  /** Shows and selects cells of a sheet. */
  show: (sheet: number, ranges: SheetRange[]) => void;
  /** The same; Go To leads back. */
  goTo: (sheet: number, ranges: SheetRange[]) => void;
  paste: (choice: PasteChoice) => Promise<void>;
  /** Starts typing in the active cell. */
  type: (s: SheetEditorState, text: string) => void;
  /** Opens the list of the entries of the column. */
  pickList: () => Promise<void>;
  openLink: (row: number, col: number) => Promise<void>;
  /** Opens the link of an object. */
  followLink: (link: SheetObjectLink) => Promise<void>;
  selectSheet: (by: 1 | -1) => void;
  switchWindow: (by: 1 | -1) => void;
}

/** Holds the latest {@link GridTools} (attached from an effect) for the command registry. */
export class GridLink {
  private tools: GridTools | null = null;
  /** The cell the open menu is for. */
  private at: CellPlace | null = null;

  readonly place = (): CellPlace | null => this.at;
  readonly setPlace = (at: CellPlace | null): void => {
    this.at = at;
  };
  readonly openLink = async (row: number, col: number): Promise<void> =>
    this.tools?.openLink(row, col);
  readonly followLink = async (link: SheetObjectLink): Promise<void> =>
    this.tools?.followLink(link);
  readonly selectSheet = (by: 1 | -1): void => this.tools?.selectSheet(by);
  readonly switchWindow = (by: 1 | -1): void => this.tools?.switchWindow(by);

  attach(tools: GridTools): void {
    this.tools = tools;
  }

  readonly selectRanges = (ranges: SheetRange[]): void => this.tools?.selectRanges(ranges);
  readonly show = (sheet: number, ranges: SheetRange[]): void => this.tools?.show(sheet, ranges);
  readonly goTo = (sheet: number, ranges: SheetRange[]): void => this.tools?.goTo(sheet, ranges);
  readonly paste = async (choice: PasteChoice): Promise<void> => this.tools?.paste(choice);
  readonly type = (s: SheetEditorState, text: string): void => this.tools?.type(s, text);
  readonly pickList = async (): Promise<void> => this.tools?.pickList();
}

/** Holds what Insert Function and the function lists do with the cell and formula of now. */
export class FunctionLink {
  private opener: (() => void) | null = null;
  private putter: ((name: string) => Promise<void>) | null = null;

  openWith(open: () => void): void {
    this.opener = open;
  }

  putWith(put: (name: string) => Promise<void>): void {
    this.putter = put;
  }

  readonly open = (): void => this.opener?.();
  readonly put = async (name: string): Promise<void> => this.putter?.(name);
}

/** Selects what Go To Special asks for; false when the sheet has none. */
export async function selectSpecial(
  s: SheetEditorState,
  { kind, values, same }: SpecialChoice,
  { selectRanges, goTo }: Pick<GridTools, 'selectRanges' | 'goTo'>,
  first = false,
): Promise<'ok' | 'none' | 'tooMany' | 'objects'> {
  if (kind === 'objects') return 'objects';
  if (kind === 'currentRegion') {
    const range = await s.host.exec<SheetRange>({
      cmd: 'region',
      sheet: s.sheet,
      range: rangeOf(s),
    });
    if (range) selectRanges([range]);
    return 'ok';
  }
  const { row, col } = s.selection.active;
  const got = await s.host.exec<SpecialCells | null>({
    cmd: 'specialCells',
    sheet: s.sheet,
    ranges: rangesOf(s),
    row,
    col,
    kind,
    ...(values ? { values } : {}),
    ...(same ? { same } : {}),
    ...(first ? { first } : {}),
  });
  if (got?.tooMany) return 'tooMany';
  if (!got?.ranges.length) return 'none';
  if (got.sheet === undefined && !first) selectRanges(got.ranges);
  else goTo(got.sheet ?? s.sheet, got.ranges);
  return 'ok';
}

export function registerHomeCommands(
  add: Add,
  c: {
    t: (key: string, values?: Record<string, unknown>) => string;
    language: () => string;
    exec: (cmd: SheetCommand) => Promise<unknown>;
    open: (d: HomeDialog) => void;
    selectRanges: (ranges: SheetRange[]) => void;
    goTo: (sheet: number, ranges: SheetRange[]) => void;
    paste: (choice: PasteChoice) => Promise<void>;
    /** Starts typing in the active cell. */
    type: (s: SheetEditorState, text: string) => void;
    tabColor: (s: SheetEditorState) => void;
    fillDownable: (s: SheetEditorState) => boolean;
    /** The sheet has an AutoFilter. */
    filtering: () => boolean;
    /** The icon a rule shows in the active cell. */
    icon: () => SheetIcon | null;
    /** Opens the list of the entries of the column. */
    pickList: (s: SheetEditorState) => Promise<unknown>;
  },
): void {
  const has = { isEnabled: (s: SheetEditorState) => s.hasWorkbook };
  add('edit.pasteSpecial', async () => c.open({ kind: 'pasteSpecial' }), {
    shortcut: 'Ctrl+Alt+V',
    ...has,
  });
  for (const [id, choice] of PASTES)
    add(
      id,
      () => c.paste(choice),
      id === 'edit.pasteValues' ? { shortcut: 'Ctrl+Shift+V', ...has } : has,
    );

  add('edit.goToSpecial', async () => c.open({ kind: 'goSpecial' }), has);
  const special = (choice: SpecialChoice, first?: boolean) => async (s: SheetEditorState) => {
    const got = await selectSpecial(s, choice, c, first);
    if (got !== 'ok')
      c.open({
        kind: 'notice',
        title: c.t('sheetDlg.special.title'),
        text: c.t(`sheetDlg.special.${got}`),
      });
  };
  for (const [id, kind] of [...SPECIALS, ...KEY_SPECIALS]) add(id, special({ kind }), has);
  for (const [id, kind, key] of LINKED) {
    add(id, special({ kind, same: true }, true), { shortcut: `Ctrl+${key}`, ...has });
    add(`${id}All`, special({ kind }, true), { shortcut: `Ctrl+Shift+${key}`, ...has });
  }

  const back = (up: boolean) => (s: SheetEditorState) =>
    c.exec({ cmd: 'fillBack', sheet: s.sheet, range: rangeOf(s), up });
  add('edit.fillUp', back(true), has);
  add('edit.fillLeft', back(false), has);
  add('edit.fillSheets', async () => c.open({ kind: 'fillSheets' }), {
    isEnabled: (s) => s.hasWorkbook && c.fillDownable(s),
  });
  add(
    'edit.fillJustify',
    async (s) => {
      const range = rangeOf(s);
      const r = (await c.exec({ cmd: 'justify', sheet: s.sheet, range })) as {
        ok: boolean;
        problem?: 'notText' | 'longer';
      } | null;
      if (r?.problem === 'longer') c.open({ kind: 'justify', range });
      else if (r?.problem)
        c.open({
          kind: 'notice',
          title: c.t('sheetDlg.fill.justifyTitle'),
          text: c.t('sheetDlg.fill.notText'),
        });
    },
    has,
  );

  add(
    'edit.clearComments',
    (s) => c.exec({ cmd: 'clearComments', sheet: s.sheet, ranges: rangesOf(s) }),
    has,
  );
  add(
    'edit.clearLinks',
    (s) => c.exec({ cmd: 'clearLinks', sheet: s.sheet, ranges: rangesOf(s) }),
    has,
  );
  // Remove Hyperlinks also takes the look of the link away.
  add(
    'edit.removeLinks',
    (s) =>
      c.exec({
        cmd: 'batch',
        cmds: [
          { cmd: 'clearLinks', sheet: s.sheet, ranges: rangesOf(s) },
          ...rangesOf(s).map((range): SheetCommand => ({
            cmd: 'clearFormats',
            sheet: s.sheet,
            range,
          })),
        ],
      }),
    has,
  );
  add(
    'cells.defaultWidth',
    async (s) => {
      const r = await s.host.exec<{ size: number }>({ cmd: 'defaultWidth', sheet: s.sheet });
      c.open({ kind: 'defaultWidth', size: r.size });
    },
    has,
  );
  add('cells.tabColor', async (s) => c.tabColor(s), has);
  add('edit.pickFromList', c.pickList, has);

  // Filter and sort by what the active cell shows.
  const filterBy =
    (make: (s: SheetEditorState) => Promise<FilterSpec | null>) => async (s: SheetEditorState) => {
      const { row, col } = s.selection.active;
      const filter = await make(s);
      if (!filter) return;
      const cmds: SheetCommand[] = [];
      if (!c.filtering() && !s.table)
        cmds.push({
          cmd: 'toggleFilter',
          sheet: s.sheet,
          range: { r0: row, c0: col, r1: row, c1: col },
        });
      cmds.push({ cmd: 'setFilter', sheet: s.sheet, col, row, filter });
      await c.exec(oneStep(cmds));
    };
  const sortBy = (by: 'cellColor' | 'fontColor' | 'icon') => async (s: SheetEditorState) => {
    const { row, col } = s.selection.active;
    const icon = by === 'icon' ? c.icon() : null;
    const color = by === 'cellColor' ? s.fmt?.fillColor : s.fmt?.fontColor;
    const range = { r0: row, c0: col, r1: row, c1: col };
    const g = await s.host.exec<{ range: SheetRange; hasHeader: boolean }>({
      cmd: 'sortRegion',
      sheet: s.sheet,
      range,
    });
    if (!g || !(by === 'icon' ? icon : color)) return;
    await c.exec({
      cmd: 'sort',
      sheet: s.sheet,
      range: g.range,
      keys: [icon ? { col, by, iconSet: icon.set, iconId: icon.id } : { col, by, color }],
      hasHeader: g.hasHeader,
    });
  };
  add(
    'filter.cellValue',
    filterBy(async (s) => {
      const { row, col } = s.selection.active;
      return { values: [(await s.host.cell(s.sheet, row, col)).display] };
    }),
    has,
  );
  const filled = { isEnabled: (s: SheetEditorState) => s.hasWorkbook && !!s.fmt?.fillColor };
  const colored = { isEnabled: (s: SheetEditorState) => s.hasWorkbook && !!s.fmt?.fontColor };
  add(
    'filter.cellColor',
    filterBy(async (s) => (s.fmt?.fillColor ? { cellColor: s.fmt.fillColor } : null)),
    filled,
  );
  add(
    'filter.fontColor',
    filterBy(async (s) => (s.fmt?.fontColor ? { fontColor: s.fmt.fontColor } : null)),
    colored,
  );
  add('sort.cellColor', sortBy('cellColor'), filled);
  add('sort.fontColor', sortBy('fontColor'), colored);
  const iconed = { isEnabled: (s: SheetEditorState) => s.hasWorkbook && c.icon() !== null };
  add(
    'filter.icon',
    filterBy(async () => {
      const icon = c.icon();
      return icon && { icon };
    }),
    iconed,
  );
  add('sort.icon', sortBy('icon'), iconed);
  add('insert.today', async (s) => c.type(s, nowText('date', c.language())), has);
  add('insert.now', async (s) => c.type(s, nowText('time', c.language())), has);
}

/** Fill › Across Worksheets: onto which sheets, and what. */
function FillSheetsDialog({
  sheets,
  sheet,
  onClose,
  onOk,
}: {
  sheets: readonly string[];
  sheet: number;
  onClose: () => void;
  onOk: (sheets: number[], contents: boolean, formats: boolean) => void;
}) {
  const { t } = useTranslation();
  const [to, setTo] = useState<readonly number[]>([]);
  const [what, setWhat] = useState<'all' | 'contents' | 'formats'>('all');
  return (
    <Dialog
      open
      dense
      width={340}
      title={t('sheetDlg.fill.sheetsTitle')}
      testId="fill-sheets"
      onOpenChange={(o) => !o && onClose()}
      footer={
        <DialogButtons
          testId="fill-sheets-ok"
          okDisabled={!to.length}
          onOk={() => onOk([...to], what !== 'formats', what !== 'contents')}
          onCancel={onClose}
          ok={t('sheetDlg.ok')}
          cancel={t('sheetDlg.cancel')}
        />
      }
    >
      <DialogGroup title={t('sheetDlg.fill.to')}>
        <div className={styles.column}>
          {sheets.map((name, i) =>
            i === sheet ? null : (
              <label key={name}>
                <input
                  type="checkbox"
                  data-testid={`fill-sheets-${i}`}
                  checked={to.includes(i)}
                  onChange={(e) =>
                    setTo((x) => (e.target.checked ? [...x, i] : x.filter((n) => n !== i)))
                  }
                />{' '}
                {name}
              </label>
            ),
          )}
        </div>
      </DialogGroup>
      <DialogGroup title={t('sheetDlg.fill.what')}>
        <div className={styles.column} role="radiogroup" aria-label={t('sheetDlg.fill.what')}>
          {(['all', 'contents', 'formats'] as const).map((w) => (
            <DialogField key={w} reverse text={t(`sheetDlg.fill.${w}`)}>
              <input
                type="radio"
                name="fill-sheets"
                data-testid={`fill-sheets-${w}`}
                checked={what === w}
                onChange={() => setWhat(w)}
              />
            </DialogField>
          ))}
        </div>
      </DialogGroup>
    </Dialog>
  );
}

export function HomeDialogs({
  dialog,
  state,
  sheets,
  pivotIndex,
  pick,
  onClose,
  exec,
  fail,
  paste,
  selectRanges,
  goTo,
  selectObjects,
}: {
  dialog: HomeDialog | null;
  state: SheetEditorState;
  sheets: readonly string[];
  /** The active cell is in this PivotTable. */
  pivotIndex: number | null;
  pick: PickRange;
  onClose: () => void;
  exec: (cmd: SheetCommand) => Promise<unknown>;
  fail: (e: unknown) => void;
  paste: (choice: PasteChoice) => Promise<void>;
  selectRanges: (ranges: SheetRange[]) => void;
  goTo: GridTools['goTo'];
  /** Selects every object of the sheet; false when it has none. */
  selectObjects: () => boolean;
}) {
  const { t } = useTranslation();
  const [notice, setNotice] = useState('');
  const { host, sheet } = state;
  const ranges = rangesOf(state);
  const addRule = async (rule: CfRuleSpec, pivot = false) => {
    const range = ranges[ranges.length - 1];
    if (!range) return;
    onClose();
    // The rule belongs to all the ranges; its formula is seen from the active cell.
    await exec({
      cmd: 'addCf',
      sheet,
      range,
      more: ranges.slice(0, -1),
      rule,
      ...(pivot ? { pivot } : {}),
    });
  };
  if (notice)
    return (
      <Notice
        title={t('sheetDlg.special.title')}
        text={notice}
        testId="home-notice"
        onClose={() => {
          setNotice('');
          onClose();
        }}
      />
    );
  switch (dialog?.kind) {
    case 'cfNew':
      return (
        <CfRuleDialog
          {...(dialog.start ? { start: dialog.start } : {})}
          inPivot={pivotIndex !== null}
          pick={pick}
          onClose={onClose}
          onRule={addRule}
        />
      );
    case 'cfQuick':
      return (
        <CfQuickDialog
          rule={dialog.rule}
          host={host}
          sheet={sheet}
          ranges={ranges}
          active={state.selection.active}
          pick={pick}
          onClose={onClose}
          onRule={(rule) => void addRule(rule)}
        />
      );
    case 'goSpecial':
      return (
        <GoToSpecialDialog
          onClose={onClose}
          onOk={(choice) => {
            void selectSpecial(state, choice, { selectRanges, goTo })
              .then((got) => {
                const none = got === 'objects' ? !selectObjects() : got !== 'ok';
                if (none) setNotice(t(`sheetDlg.special.${got === 'objects' ? 'noObjects' : got}`));
                else onClose();
              })
              .catch(fail);
          }}
        />
      );
    case 'pasteSpecial':
      return <PasteSpecialDialog onClose={onClose} onPaste={(choice) => void paste(choice)} />;
    case 'fillSheets':
      return (
        <FillSheetsDialog
          sheets={sheets}
          sheet={sheet}
          onClose={onClose}
          onOk={(to, contents, formats) => {
            onClose();
            void exec(
              oneStep(
                ranges.map((range) => ({
                  cmd: 'fillSheets',
                  sheet,
                  range,
                  sheets: to,
                  contents,
                  formats,
                })),
              ),
            );
          }}
        />
      );
    case 'justify':
      return (
        <MessageBox
          title={t('sheetDlg.fill.justifyTitle')}
          text={t('sheetDlg.fill.longer')}
          testId="fill-justify"
          choices={[
            {
              id: 'ok',
              label: t('sheetDlg.ok'),
              run: () => {
                onClose();
                void exec({ cmd: 'justify', sheet, range: dialog.range, extend: true });
              },
            },
            { id: 'cancel', label: t('sheetDlg.cancel'), run: onClose },
          ]}
        />
      );
    case 'defaultWidth':
      return (
        <SizeDialog
          rows={false}
          title={t('sheetDlg.fill.defaultWidth')}
          initial={dialog.size}
          onClose={onClose}
          onApply={(width) => {
            onClose();
            void exec({ cmd: 'defaultWidth', sheet, width });
          }}
        />
      );
    case 'notice':
      return (
        <Notice title={dialog.title} text={dialog.text} testId="home-notice" onClose={onClose} />
      );
    default:
      return null;
  }
}

/** Pastes the copied cells; the filled range, or `null` when nothing is copied. */
export async function pasteChoice(
  host: SheetHost,
  choice: PasteChoice,
  base: SheetPasteBase,
): Promise<SheetRange | null> {
  const cmds = pasteCommands(choice, base);
  const r = await host.exec<unknown>(oneStep(cmds));
  const first = (Array.isArray(r) ? r[0] : r) as { range?: SheetRange } | null;
  return first?.range ?? null;
}
