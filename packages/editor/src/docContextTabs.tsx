import type { TableEdit, TableState } from '@blueoffice/platform';
import { ColorPalette } from './FontControls';
import { StyleStrip, type RibbonTab } from '@blueoffice/ui';
import type { ReactNode } from 'react';
import { useTranslation } from '@blueoffice/i18n';
import { kit, type DocRibbonContext } from './docRibbonTabs';
import { Field, lengthUnit } from './LayoutParagraph';
import { PEN_PRESETS, PRESETS, TablePenControls, type TablePen } from './TableBorderPen';
import {
  LookPreview,
  lookEdit,
  TABLE_LOOKS,
  TableStyleOptions,
  type LookOptions,
} from './TableStyles';
import editorStyles from './Editor.module.css';
import styles from './ContextTabs.module.css';

/**
 * The Mailings tab and BlueDoc's tabs for what is selected: Table Design, Table Layout, Shape
 * Format, Header & Footer. Groups, order and sizes follow black-box measurements of the desktop
 * word processor (1600 px wide at 125 %), as docRibbonTabs.tsx.
 */

/** Two columns of names in a menu are made of this row. */
function Rows({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className={editorStyles.menu} role="menu" aria-label={label}>
      {children}
    </div>
  );
}

function Row({
  data,
  onPick,
  children,
}: {
  data: string;
  onPick: () => void;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      role="menuitem"
      data-choice={data}
      onMouseDown={(e) => e.preventDefault()}
      onClick={onPick}
    >
      {children}
    </button>
  );
}

/** A line `weight` points thick with a §20.1.10.49 dash pattern. */
const Line = ({ weight, dash, color }: { weight: number; dash?: string; color?: string }) => (
  <svg width="70" height="10" aria-hidden="true">
    <path
      d="M0 5h70"
      stroke={color ?? 'currentColor'}
      strokeWidth={Math.max(0.6, weight)}
      strokeDasharray={dash}
    />
  </svg>
);

// ---------------------------------------------------------------------------- Table Design

export interface DocTableTools {
  look: { preset: string; options: LookOptions };
  onLook: (preset: string, options: LookOptions) => void;
  pen: TablePen;
  onPen: (pen: TablePen) => void;
}

export function tableDesignTab(c: DocRibbonContext, tools: DocTableTools): RibbonTab {
  const { t, state } = c;
  const { big, drop, choice, control } = kit(c);
  const noDoc = !state.doc;
  const edit = (e: TableEdit) => void c.runFocus({ cmd: 'tableEdit', edit: e });
  const { look, pen } = tools;
  const setLook = (preset: string, options: LookOptions) => {
    tools.onLook(preset, options);
    edit(lookEdit(preset, options));
  };
  const looks = TABLE_LOOKS.map((l) => ({
    id: l.id,
    label: t(`tableStyles.looks.${l.id}`),
    preview: <LookPreview look={l} o={look.options} />,
  }));
  return {
    id: 'tableDesign',
    context: 'table',
    label: t('ribbon.tabs.tableDesign'),
    groups: [
      {
        id: 'tableStyleOptions',
        label: t('ribbon.groups.tableStyleOptions'),
        items: [
          control(
            'table.styleOptions',
            t('ribbon.groups.tableStyleOptions'),
            <TableStyleOptions
              options={look.options}
              disabled={noDoc}
              onChange={(options) => setLook(look.preset, options)}
            />,
          ),
        ],
      },
      {
        id: 'tableStyles',
        label: t('ribbon.groups.tableStyles'),
        items: [
          {
            ...control(
              'table.styles',
              t('tableStyles.label'),
              <StyleStrip
                label={t('tableStyles.label')}
                testId="table-styles"
                choices={looks}
                current={look.preset}
                count={6}
                disabled={noDoc}
                onPick={(id) => setLook(id, look.options)}
              >
                {(close) => (
                  <div
                    className={editorStyles.lookGrid}
                    role="menu"
                    aria-label={t('tableStyles.label')}
                  >
                    {looks.map((l) => (
                      <button
                        key={l.id}
                        type="button"
                        role="menuitem"
                        data-table-look={l.id}
                        aria-label={l.label}
                        title={l.label}
                        onMouseDown={(e) => e.preventDefault()}
                        onClick={() => {
                          close();
                          setLook(l.id, look.options);
                        }}
                      >
                        {l.preview}
                      </button>
                    ))}
                  </div>
                )}
              </StyleStrip>,
            ),
            size: 'large',
          },
          drop('table.shading', 'docRibbon.table.shading', 'slide.fill', [], {
            menuContent: (close) => (
              <ColorPalette
                kind="shading"
                value={state.edit?.format.table?.shading ?? null}
                testId="cell-shading"
                onPick={(hex) => {
                  close();
                  edit({ kind: 'shading', hex });
                }}
              />
            ),
          }),
        ],
      },
      {
        id: 'tableBorders',
        label: t('docRibbon.table.borders'),
        items: [
          drop('table.borderStyles', 'docRibbon.table.borderStyles', 'doc.borderStyles', [], {
            menuContent: (close) => (
              <Rows label={t('docRibbon.table.borderStyles')}>
                {PEN_PRESETS.map((p) => (
                  <Row
                    key={`${p.size}${p.color ?? ''}${p.style}`}
                    data={`${p.style}:${p.size}:${p.color ?? 'auto'}`}
                    onPick={() => {
                      close();
                      tools.onPen(p);
                    }}
                  >
                    <Line weight={p.size / 8} color={p.color ? `#${p.color}` : undefined} />
                    <span>{t('docRibbon.table.points', { n: p.size / 8 })}</span>
                  </Row>
                ))}
              </Rows>
            ),
          }),
          control(
            'table.pen',
            t('tableBorders.pen'),
            <TablePenControls pen={pen} disabled={noDoc} onChange={tools.onPen} />,
          ),
          drop(
            'table.bordersMenu',
            'docRibbon.table.borders',
            'doc.tableBorders',
            PRESETS.map((preset) =>
              choice(`table.borders.${preset}`, t(`tableBorders.presets.${preset}`), () =>
                edit(
                  preset === 'none'
                    ? { kind: 'borders', preset }
                    : { kind: 'borders', preset, pen },
                ),
              ),
            ),
          ),
          big('table.borderPainter', 'docRibbon.table.borderPainter', 'doc.borderPainter'),
        ],
      },
    ],
  };
}

// ---------------------------------------------------------------------------- Table Layout

const HORIZONTAL = ['Left', 'Center', 'Right'] as const;
const VERTICAL = ['Top', 'Center', 'Bottom'] as const;

/** Alignment: nine places of the text in the cell. */
function CellAlign({
  table,
  onPick,
}: {
  table: TableState | null | undefined;
  onPick: (v: (typeof VERTICAL)[number], h: (typeof HORIZONTAL)[number]) => void;
}) {
  const { t } = useTranslation();
  const y0 = { Top: 4, Center: 7.5, Bottom: 11 };
  return (
    <div className={styles.cellAlign} role="group" aria-label={t('docRibbon.table.alignment')}>
      {VERTICAL.flatMap((v) =>
        HORIZONTAL.map((h) => {
          const name = t(`docRibbon.table.cellAlign.${v}${h}`);
          const long = { Left: 3, Center: 4, Right: 5 }[h];
          return (
            <button
              key={v + h}
              type="button"
              title={name}
              aria-label={name}
              aria-pressed={(table?.vAlign ?? 'Top') === v && table?.cellHAlign === h}
              disabled={!table}
              data-cell-align={`${v}${h}`}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => onPick(v, h)}
            >
              <svg width="20" height="18" viewBox="0 0 20 18" aria-hidden="true">
                <path
                  d="M1.5 1.500h17v15h-17z"
                  fill="var(--bo-ic-page)"
                  stroke="var(--bo-ic-ink)"
                />
                <path
                  d={`M${long} ${y0[v]}h12M${{ Left: 3, Center: 6, Right: 9 }[h]} ${y0[v] + 2.5}h8`}
                  stroke="var(--bo-ic-blue)"
                  strokeWidth="1.4"
                />
              </svg>
            </button>
          );
        }),
      )}
    </div>
  );
}

/** Content of Cell Margins ▾: the default margins of the table's cells (§17.4.42 tblCellMar). */
function CellMargins({
  table,
  language,
  onEdit,
}: {
  table: TableState;
  language: string;
  onEdit: (e: TableEdit) => void;
}) {
  const { t } = useTranslation();
  const u = lengthUnit(language);
  const [left, right] = table.cellMargin;
  const [top, bottom] = table.cellMarginV ?? [0, 0];
  const field = (id: string, twips: number, onCommit: (tw: number) => void) => (
    <Field
      id={id}
      label={t(`docRibbon.table.margin.${id}`)}
      twips={twips}
      per={u.per}
      suffix={u.label}
      step={u.step}
      min={0}
      disabled={false}
      onCommit={onCommit}
    />
  );
  return (
    <div className={styles.margins} role="group" aria-label={t('docRibbon.table.cellMargins')}>
      {field('top', top, (v) => onEdit({ kind: 'cellMarginsVertical', top: v, bottom }))}
      {field('bottom', bottom, (v) => onEdit({ kind: 'cellMarginsVertical', top, bottom: v }))}
      {field('left', left, (v) => onEdit({ kind: 'cellMargins', left: v, right }))}
      {field('right', right, (v) => onEdit({ kind: 'cellMargins', left, right: v }))}
    </div>
  );
}

export function tableLayoutTab(c: DocRibbonContext): RibbonTab {
  const { t, state, exec } = c;
  const { big, named, tiny, entry, choice, split, drop, small, control } = kit(c);
  const table = state.edit?.format.table;
  const edit = (e: TableEdit) => void c.runFocus({ cmd: 'tableEdit', edit: e });
  const u = lengthUnit(state.language);
  const size = (id: 'rowHeight' | 'colWidth', twips: number, onCommit: (tw: number) => void) => (
    <Field
      id={id}
      label={t(`docRibbon.table.${id}`)}
      twips={twips}
      per={u.per}
      suffix={u.label}
      step={u.step}
      min={0}
      disabled={!table}
      iconOnly
      onCommit={onCommit}
    />
  );
  return {
    id: 'tableLayout',
    context: 'table',
    label: t('ribbon.tabs.tableLayout'),
    groups: [
      {
        id: 'tableTable',
        label: t('ribbon.tabs.table'),
        smallColumns: true,
        threeRows: true,
        items: [
          drop(
            'table.select',
            'docRibbon.table.select',
            'doc.tableSelect',
            (['cell', 'column', 'row', 'table'] as const).map((part) =>
              choice(`table.select.${part}`, t(`docRibbon.table.part.${part}`), () =>
                edit({ kind: 'select', part }),
              ),
            ),
            small,
          ),
          split(named('table.properties', 'docRibbon.table.properties', 'doc.tableProperties'), [
            entry('table.properties', 'commands.table.properties'),
            entry('table.wrap', 'commands.table.wrap'),
          ]),
        ],
      },
      {
        id: 'tableDraw',
        label: t('docRibbon.table.draw'),
        smallColumns: true,
        threeRows: true,
        items: [named('table.draw', 'docRibbon.table.drawTable', 'doc.drawTable')],
      },
      {
        id: 'rowsCols',
        label: t('docRibbon.table.rowsColumns'),
        smallColumns: true,
        launcher: {
          id: 'table.insertCell',
          label: t('commands.table.insertCell'),
          onSelect: () => exec('table.insertCell'),
          enabled: !!table,
        },
        items: [
          drop('table.delete', 'docRibbon.table.delete', 'doc.tableDelete', [
            entry('table.deleteCell', 'commands.table.deleteCell'),
            entry('table.deleteColumn', 'commands.table.deleteColumn'),
            entry('table.deleteRow', 'commands.table.deleteRow'),
            entry('table.deleteTable', 'commands.table.deleteTable'),
          ]),
          big('table.insertRowAbove', 'docRibbon.table.rowAbove', 'doc.rowAbove'),
          named('table.insertRowBelow', 'docRibbon.table.rowBelow', 'doc.rowBelow'),
          named('table.insertColumnLeft', 'docRibbon.table.columnLeft', 'doc.columnLeft'),
          named('table.insertColumnRight', 'docRibbon.table.columnRight', 'doc.columnRight'),
        ],
      },
      {
        id: 'merge',
        label: t('ribbon.groups.merge'),
        smallColumns: true,
        threeRows: true,
        items: [
          named('table.mergeCells', 'docRibbon.table.mergeCells', 'doc.mergeCells'),
          named('table.splitCell', 'docRibbon.table.splitCells', 'doc.splitCells'),
          named('table.splitTable', 'docRibbon.table.splitTable', 'doc.splitTable'),
        ],
      },
      {
        id: 'cellSize',
        label: t('docRibbon.table.cellSize'),
        launcher: {
          id: 'table.properties',
          label: t('commands.table.properties'),
          onSelect: () => exec('table.properties'),
          enabled: !!table,
        },
        items: [
          control(
            'table.cellSize',
            t('docRibbon.table.cellSize'),
            <div className={editorStyles.layoutColumn}>
              {size('rowHeight', table?.rowHeight ?? 0, (twips) =>
                edit({ kind: 'rowHeight', twips: twips || null }),
              )}
              {size('colWidth', table?.colWidth ?? 0, (twips) => {
                if (twips > 0) edit({ kind: 'columnWidth', twips });
              })}
            </div>,
          ),
          drop(
            'table.autoFit',
            'docRibbon.table.autoFit',
            'doc.autoFit',
            [
              entry('table.autoFitContents', 'commands.table.autoFitContents'),
              entry('table.autoFitWindow', 'commands.table.autoFitWindow'),
              entry('table.autoFitFixed', 'commands.table.autoFitFixed'),
            ],
            small,
          ),
          tiny('table.distributeRows', 'commands.table.distributeRows', 'doc.distributeRows'),
          tiny(
            'table.distributeColumns',
            'commands.table.distributeColumns',
            'doc.distributeColumns',
          ),
        ],
      },
      {
        id: 'cellAlignment',
        label: t('docRibbon.table.alignment'),
        items: [
          control(
            'table.cellAlign',
            t('docRibbon.table.alignment'),
            <CellAlign
              table={table}
              onPick={(vertical, horizontal) => edit({ kind: 'cellAlign', vertical, horizontal })}
            />,
          ),
          big('table.textDirection', 'docRibbon.table.textDirection', 'doc.textDirection'),
          drop('table.cellMargins', 'docRibbon.table.cellMargins', 'doc.cellMargins', [], {
            enabled: !!table,
            menuContent: () =>
              table ? <CellMargins table={table} language={state.language} onEdit={edit} /> : null,
          }),
        ],
      },
      {
        id: 'tableData',
        label: t('ribbon.groups.tableData'),
        collapseFirst: true,
        smallColumns: true,
        items: [
          big('table.sort', 'docRibbon.table.sort', 'format.sort'),
          named('table.headerRow', 'docRibbon.table.repeatHeader', 'doc.repeatHeader'),
          named('table.toText', 'docRibbon.table.toText', 'doc.tableToText'),
          named('table.formula', 'docRibbon.table.formula', 'doc.tableFormula'),
        ],
      },
    ],
  };
}
