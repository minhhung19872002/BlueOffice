import type { EditCommand, SectionState, TableEdit, TableState } from '@blueoffice/platform';
import { ColorPalette } from './FontControls';
import { StyleStrip, type RibbonGroup, type RibbonItem, type RibbonTab } from '@blueoffice/ui';
import type { ReactNode } from 'react';
import { useTranslation } from '@blueoffice/i18n';
import { arrangeGroup, kit, type DocRibbonContext } from './docRibbonTabs';
import { Field, lengthUnit } from './LayoutParagraph';
import { PictureSize } from './PictureFormat';
import { BORDER_DASHES, BORDER_WEIGHTS, PictureEffectsPanel } from './PictureStyles';
import { DOC_SHAPES, ShapesGrid } from './ShapesMenu';
import { PEN_PRESETS, PRESETS, TablePenControls, type TablePen } from './TableBorderPen';
import {
  LookPreview,
  lookEdit,
  TABLE_LOOKS,
  TableStyleOptions,
  type LookOptions,
} from './TableStyles';
import { WORD_ART_STYLES } from './WordArtMenu';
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
  const { pen } = tools;
  const table = state.edit?.format.table;
  // A table with a style shows its own look and options.
  const styled = !!table?.style;
  const look = {
    preset: styled ? (table?.look ?? '') : tools.look.preset,
    options: (styled && table?.lookOptions) || tools.look.options,
  };
  const setLook = (preset: string, options: LookOptions) => {
    // No preset: only the options of a table with another style.
    tools.onLook(preset || tools.look.preset, options);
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
                tall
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
        launcher: {
          id: 'table.bordersDialog',
          label: t('paragraphBordersDialog.title'),
          onSelect: () => c.exec('table.bordersDialog'),
          enabled: !!state.edit?.format.table,
        },
        // Icons beside the three rows of the pen: in two rows the group would be higher.
        compactColumns: true,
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
          {
            ...control(
              'table.pen',
              t('tableBorders.pen'),
              <TablePenControls pen={pen} disabled={noDoc} onChange={tools.onPen} />,
            ),
            size: 'large',
          },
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
          named('table.gridlines', 'docRibbon.table.viewGridlines', 'doc.tableGrid'),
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
        items: [
          named('table.draw', 'docRibbon.table.drawTable', 'doc.drawTable'),
          named('table.eraser', 'docRibbon.table.eraser', 'doc.tableEraser'),
        ],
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
              {size('rowHeight', table?.rowHeight || (table ? state.autoRowHeight : 0), (twips) =>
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

// ---------------------------------------------------------------------------- Shape Format

/** Shape styles: BlueOffice's own pairs of fill and outline, by colour. */
const SHAPE_COLORS = ['404040', '2F6DB5', '3F8F5B', 'C8641B', '7A4FB0', '0E7C7B', 'B8860B'];
export const SHAPE_STYLES = (['outline', 'fill', 'soft', 'framed'] as const).flatMap((kind) =>
  SHAPE_COLORS.map((color) => ({ id: `${kind}-${color}`, kind, color })),
);
type ShapeLook = (typeof SHAPE_STYLES)[number];

/** `hex` mixed with white (`k` > 0) or black. */
export function mix(hex: string, k: number): string {
  const to = k > 0 ? 255 : 0;
  return [0, 2, 4]
    .map((i) => {
      const v = parseInt(hex.slice(i, i + 2), 16);
      return Math.round(v + (to - v) * Math.abs(k))
        .toString(16)
        .padStart(2, '0');
    })
    .join('')
    .toUpperCase();
}

/** Fill, outline and its weight of a shape style. */
export function shapeLook({ kind, color }: ShapeLook): [string, string, number] {
  switch (kind) {
    case 'outline':
      return ['FFFFFF', color, 1];
    case 'fill':
      return [color, color, 1];
    case 'soft':
      return [mix(color, 0.75), color, 0.5];
    case 'framed':
      return [color, mix(color, -0.45), 2.25];
  }
}

function ShapeThumb({ look }: { look: ShapeLook }) {
  const [fill, line, weight] = shapeLook(look);
  const dark = look.kind === 'fill' || look.kind === 'framed';
  return (
    <svg width="44" height="34" viewBox="0 0 44 34" aria-hidden="true">
      <rect
        x="3"
        y="3"
        width="38"
        height="28"
        rx="4"
        fill={`#${fill}`}
        stroke={`#${line}`}
        strokeWidth={weight + 0.5}
      />
      <text
        x="22"
        y="21"
        textAnchor="middle"
        fontSize="11.5"
        fontFamily="inherit"
        fill={dark ? '#fff' : '#262626'}
      >
        Abc
      </text>
    </svg>
  );
}

/** Shape effects: the same presets as a picture's. */
const shapeEffect = (cmd: EditCommand): EditCommand =>
  cmd.cmd === 'pictureEffect' ? { ...cmd, cmd: 'shapeEffect' } : cmd;

export interface DocShapeTools {
  /** Inserts a shape. */
  onShape: (shape: (typeof DOC_SHAPES)[number]) => void;
  /** Several commands as one undo step. */
  steps: (cmds: EditCommand[]) => void;
}

export function shapeTab(c: DocRibbonContext, tools: DocShapeTools): RibbonTab {
  const { t, state } = c;
  const { named, big, choice, drop, small, control } = kit(c);
  const f = state.edit?.format;
  const shape = { enabled: !!state.doc && !!f?.shapeTools };
  const send = (cmd: EditCommand) => void c.runFocus(cmd);
  const pickLook = (id: string) => {
    const look = SHAPE_STYLES.find((s) => s.id === id);
    if (!look) return;
    const [fill, line, weight] = shapeLook(look);
    tools.steps([
      { cmd: 'pictureShapeFill', color: fill },
      { cmd: 'pictureShapeOutline', color: line, weight },
    ]);
  };
  const looks = SHAPE_STYLES.map((s) => ({
    id: s.id,
    label: t('docRibbon.shape.look', { kind: t(`docRibbon.shape.kind.${s.kind}`), color: s.color }),
    preview: <ShapeThumb look={s} />,
  }));
  const palette = (testId: string, onPick: (hex: string | null) => void) => (
    <ColorPalette kind="shading" value={null} testId={testId} onPick={onPick} />
  );
  const weights = (data: string, onPick: (w: number) => void) =>
    BORDER_WEIGHTS.map((w) => (
      <Row key={w} data={`${data}:${w}`} onPick={() => onPick(w)}>
        <span>{t('shapeEffects.points', { n: w })}</span>
        <Line weight={w} />
      </Row>
    ));
  const vert = (['horz', 'vert', 'vert270'] as const).map((v) =>
    choice(`shape.direction.${v}`, t(`docRibbon.shape.direction.${v}`), () =>
      send({ cmd: 'shapeTextLayout', vert: v }),
    ),
  );
  const anchors = (['t', 'ctr', 'b'] as const).map((anchor) =>
    choice(`shape.anchor.${anchor}`, t(`docRibbon.shape.anchor.${anchor}`), () =>
      send({ cmd: 'shapeTextAnchor', anchor }),
    ),
  );
  return {
    id: 'shapeFormat',
    context: 'shape',
    occasion: state.drawnShapes,
    label: t('shapeFormat.tab'),
    groups: [
      {
        id: 'insertShapes',
        label: t('docRibbon.shape.insert'),
        smallColumns: true,
        items: [
          drop('shape.insert', 'commands.insert.shapes', 'insert.shapes', [], {
            menuContent: (close) => (
              <ShapesGrid
                onPick={(s) => {
                  close();
                  tools.onShape(s);
                }}
              />
            ),
          }),
          drop('shape.change', 'docRibbon.shape.edit', 'slide.path', [], {
            ...small,
            labelled: false,
            ...shape,
            menuContent: (close) => (
              <ShapesGrid
                onPick={(s) => {
                  close();
                  send({ cmd: 'pictureShapePreset', preset: s.preset });
                }}
              />
            ),
          }),
          kit(c).tiny('insert.textBox', 'docRibbon.shape.textBox', 'insert.textBox'),
        ],
      },
      {
        id: 'shapeStyles',
        label: t('shapeFormat.styles'),
        smallColumns: true,
        items: [
          {
            ...control(
              'shape.styles',
              t('shapeFormat.styles'),
              <StyleStrip
                label={t('shapeFormat.styles')}
                testId="shape-styles"
                choices={looks}
                count={3}
                disabled={!shape.enabled}
                onPick={pickLook}
              >
                {(close) => (
                  <div
                    className={styles.shapeLooks}
                    role="menu"
                    aria-label={t('shapeFormat.styles')}
                  >
                    {looks.map((l) => (
                      <button
                        key={l.id}
                        type="button"
                        role="menuitem"
                        data-shape-look={l.id}
                        aria-label={l.label}
                        title={l.label}
                        onMouseDown={(e) => e.preventDefault()}
                        onClick={() => {
                          close();
                          pickLook(l.id);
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
          drop('shape.fill', 'docRibbon.shape.fill', 'slide.fill', [], {
            ...small,
            ...shape,
            menuContent: (close) =>
              palette('shape-fill', (hex) => {
                close();
                send({ cmd: 'pictureShapeFill', color: hex ?? 'none' });
              }),
          }),
          drop('shape.outline', 'docRibbon.shape.outline', 'doc.pictureBorder', [], {
            ...small,
            ...shape,
            menuContent: (close) => {
              const set = (v: { color?: string; weight?: number; dash?: string }) => {
                close();
                send({ cmd: 'pictureShapeOutline', ...v });
              };
              return (
                <>
                  {palette('shape-outline', (hex) => set({ color: hex ?? 'none' }))}
                  <Rows label={t('pictureStyles.weight')}>
                    {weights('weight', (weight) => set({ weight }))}
                  </Rows>
                  <Rows label={t('pictureStyles.dashes')}>
                    {BORDER_DASHES.map(([dash, pattern]) => (
                      <Row key={dash} data={`dash:${dash}`} onPick={() => set({ dash })}>
                        <span>{t(`pictureStyles.dash.${dash}`)}</span>
                        <Line weight={2} dash={pattern} />
                      </Row>
                    ))}
                  </Rows>
                </>
              );
            },
          }),
          drop('shape.effects', 'docRibbon.shape.effects', 'slide.effects', [], {
            ...small,
            ...shape,
            menuContent: (close) => (
              <PictureEffectsPanel send={(cmd) => send(shapeEffect(cmd))} close={close} />
            ),
          }),
        ],
      },
      {
        id: 'wordArtStyles',
        label: t('docRibbon.shape.wordArt'),
        smallColumns: true,
        items: [
          drop('shape.wordArt', 'docRibbon.shape.quickStyles', 'slide.wordArt', [], {
            ...shape,
            menuContent: (close) => (
              <div className={styles.wordArt} role="menu" aria-label={t('docRibbon.shape.wordArt')}>
                {WORD_ART_STYLES.map((s, index) => (
                  <button
                    key={s.id}
                    type="button"
                    role="menuitem"
                    data-word-art={s.id}
                    title={t(`wordArt.${s.id}`)}
                    aria-label={t(`wordArt.${s.id}`)}
                    style={s.look}
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={() => {
                      close();
                      send({ cmd: 'wordArtStyle', index });
                    }}
                  >
                    A
                  </button>
                ))}
              </div>
            ),
          }),
          ...(
            [
              ['shape.textFill', 'docRibbon.shape.textFill', 'format.fontColor', 'shapeTextFill'],
              [
                'shape.textOutline',
                'docRibbon.shape.textOutline',
                'format.highlighter',
                'shapeTextOutline',
              ],
            ] as const
          ).map(([id, key, icon, cmd]) =>
            drop(id, key, icon, [], {
              size: 'small',
              ...shape,
              menuContent: (close) =>
                palette(id, (hex) => {
                  close();
                  send({ cmd, color: hex ?? 'none' });
                }),
            }),
          ),
          drop(
            'shape.textEffects',
            'docRibbon.shape.textEffects',
            'format.textEffects',
            [
              choice('shape.textEffect.none', t('docRibbon.shape.effect.none'), () =>
                send({ cmd: 'shapeTextEffect', kind: 'none' }),
              ),
              ...(
                [
                  ['shadow', 'outerBottomRight'],
                  ['reflection', 'halfTouching'],
                  ['glow', '8:4472C4'],
                ] as const
              ).map(([kind, preset]) =>
                choice(`shape.textEffect.${kind}`, t(`docRibbon.shape.effect.${kind}`), () =>
                  send({ cmd: 'shapeTextEffect', kind, preset }),
                ),
              ),
            ],
            { size: 'small', ...shape },
          ),
        ],
      },
      {
        id: 'shapeText',
        label: t('ribbon.groups.text'),
        smallColumns: true,
        items: [
          drop('shape.direction', 'docRibbon.shape.textDirection', 'slide.textDirection', vert, {
            ...small,
            ...shape,
          }),
          drop('shape.anchor', 'docRibbon.shape.alignText', 'slide.anchor', anchors, {
            ...small,
            ...shape,
          }),
          named(
            'shape.createLink',
            state.edit?.drawing?.linked
              ? 'docRibbon.shape.breakLink'
              : 'docRibbon.shape.createLink',
            'doc.textLink',
          ),
        ],
      },
      {
        id: 'shapeAccessibility',
        label: t('docRibbon.groups.accessibility'),
        items: [big('picture.altText', 'docRibbon.altText', 'doc.altText')],
      },
      arrangeGroup(c, 'shapeArrange', false),
      {
        id: 'shapeSize',
        label: t('pictureTools.groupSize'),
        collapseFirst: true,
        launcher: {
          id: 'picture.sizeDialog',
          label: t('docRibbon.size.title'),
          onSelect: () => c.exec('picture.sizeDialog'),
          enabled: !!f?.drawing,
        },
        items: [
          {
            ...control(
              'shape.size',
              t('pictureTools.groupSize'),
              <PictureSize
                size={f?.drawing ?? null}
                language={state.language}
                onResize={(width, height) => send({ cmd: 'pictureSize', width, height })}
              />,
            ),
            // The folded group shows it.
            iconName: 'doc.rowHeight',
          },
        ],
      },
    ],
  };
}

// ---------------------------------------------------------------------------- Header & Footer

/** Document Info ▾: field codes (§17.16.5). */
const DOC_INFO = [
  ['author', 'AUTHOR'],
  ['fileName', 'FILENAME'],
  ['path', 'FILENAME \\p'],
  ['title', 'TITLE'],
  ['subject', 'SUBJECT'],
  ['pages', 'NUMPAGES'],
  ['saved', 'SAVEDATE'],
] as const;

export interface DocHeaderTools {
  /** The galleries of Insert › Header & Footer. */
  galleries: RibbonItem[];
  quickParts: RibbonItem;
  /** To the header or footer before / after this one. */
  onStep: (by: 1 | -1) => void;
}

export function headerFooterTab(c: DocRibbonContext, tools: DocHeaderTools): RibbonTab {
  const { t, state } = c;
  const { big, named, tiny, choice, drop, control, check } = kit(c);
  const story = state.edit?.story;
  const section = state.edit?.format.section;
  const u = lengthUnit(state.language);
  const go = (header: boolean) => () =>
    void c.runFocus({ cmd: 'editHeaderFooter', page: story?.page ?? state.page, header });
  const place = (id: 'headerTop' | 'footerBottom', key: 'header' | 'footer') => (
    <Field
      id={id}
      label={t(`docRibbon.hf.${id}`)}
      twips={section?.[key] ?? 0}
      per={u.per}
      suffix={u.label}
      step={u.step}
      min={0}
      disabled={!section}
      iconOnly
      onCommit={(tw) => {
        if (!section) return;
        void c.runFocus({ cmd: 'setPageSetup', setup: setup(section, key, tw), scope: 'section' });
      }}
    />
  );
  const step = (id: 'previous' | 'next', by: 1 | -1, icon: string): RibbonItem => ({
    ...choice(`hf.${id}`, t(`docRibbon.hf.${id}`), () => tools.onStep(by)),
    iconName: icon,
    size: 'small',
    labelled: true,
  });
  return {
    id: 'headerFooter',
    context: 'headerFooter',
    label: t('ribbon.tabs.headerFooter'),
    groups: [
      {
        id: 'hfInsert',
        label: t('ribbon.groups.headerFooter'),
        stacked: true,
        items: tools.galleries,
      },
      {
        id: 'hfContent',
        label: t('ribbon.tabs.insert'),
        smallColumns: true,
        items: [
          big('insert.dateTime', 'docRibbon.hf.dateTime', 'doc.dateTime'),
          drop(
            'hf.docInfo',
            'docRibbon.hf.docInfo',
            'doc.docInfo',
            DOC_INFO.map(([id, instr]) =>
              choice(
                `hf.info.${id}`,
                t(`docRibbon.hf.info.${id}`),
                () => void c.runFocus({ cmd: 'insertField', instr }),
              ),
            ),
          ),
          tools.quickParts,
          named('insert.image', 'docRibbon.hf.pictures', 'insert.image'),
        ],
      },
      {
        id: 'hfNavigation',
        label: t('hf.navigation'),
        smallColumns: true,
        items: [
          {
            ...choice('hf.toHeader', t('hf.gotoHeader'), go(true), {
              enabled: story?.kind === 'footer',
            }),
            iconName: 'doc.toHeader',
            size: 'large',
          },
          {
            ...choice('hf.toFooter', t('hf.gotoFooter'), go(false), {
              enabled: story?.kind === 'header',
            }),
            iconName: 'doc.toFooter',
            size: 'large',
          },
          step('previous', -1, 'doc.hfPrevious'),
          step('next', 1, 'doc.hfNext'),
          named('hf.linkToPrevious', 'docRibbon.hf.link', 'doc.linkPrevious'),
        ],
      },
      {
        id: 'hfOptions',
        label: t('hf.options'),
        smallColumns: true,
        threeRows: true,
        items: [
          check('hf.differentFirst', 'docRibbon.hf.differentFirst'),
          check('hf.differentOddEven', 'docRibbon.hf.differentOddEven'),
          check('hf.showText', 'docRibbon.hf.showText'),
        ],
      },
      {
        id: 'hfPosition',
        smallColumns: true,
        label: t('docRibbon.position'),
        items: [
          control(
            'hf.position',
            t('docRibbon.position'),
            <div className={editorStyles.layoutColumn}>
              {place('headerTop', 'header')}
              {place('footerBottom', 'footer')}
            </div>,
          ),
          tiny('insert.alignTab', 'docRibbon.hf.alignTab', 'doc.alignTab'),
        ],
      },
      {
        id: 'hfClose',
        label: t('docRibbon.hf.closeGroup'),
        items: [big('hf.close', 'docRibbon.hf.close', 'doc.hfClose')],
      },
    ],
  };
}

/** `section` with another distance of its header or footer from the page edge. */
function setup(s: SectionState, key: 'header' | 'footer', twips: number) {
  const next: Partial<SectionState> = { ...s, [key]: twips };
  for (const own of ['index', 'count', 'titlePage', 'evenAndOdd'] as const) delete next[own];
  return next as Omit<SectionState, 'index' | 'count' | 'titlePage' | 'evenAndOdd'>;
}

// ---------------------------------------------------------------------------- Mailings

export interface DocMailTools {
  /** Entries of Rules ▾. */
  rules: readonly string[];
  /** The box with the number of the record shown. */
  record: ReactNode;
}

export function mailingsTab(c: DocRibbonContext, tools: DocMailTools): RibbonTab {
  const { t, state } = c;
  const { big, named, entry, choice, split, drop, small, control } = kit(c);
  const mail = (id: string) => `docRibbon.mail.${id}`;
  const data = { enabled: !!state.doc && !!state.merge };
  const groups: RibbonGroup[] = [
    {
      id: 'mergeCreate',
      label: t('ribbon.groups.mergeCreate'),
      items: [
        big('mailings.envelopes', 'commands.mailings.envelopes', 'doc.envelope'),
        big('mailings.labels', 'commands.mailings.labels', 'doc.labels'),
      ],
    },
    {
      id: 'mergeData',
      label: t(mail('start')),
      items: [
        drop('mailings.start', mail('start'), 'doc.startMerge', [
          entry('mailings.envelopes', 'commands.mailings.envelopes', 'doc.envelope'),
          entry('mailings.labels', 'commands.mailings.labels', 'doc.labels'),
          entry('mailings.wizard', 'commands.mailings.wizard'),
        ]),
        split(big('mailings.selectRecipients', mail('recipients'), 'doc.recipients'), [
          entry('mailings.selectRecipients', mail('fromFile'), 'doc.recipients'),
          entry('mailings.fromServer', 'commands.mailings.fromServer'),
        ]),
        big('mailings.editRecipients', mail('editRecipients'), 'doc.editRecipients'),
      ],
    },
    {
      id: 'mergeWrite',
      label: t(mail('write')),
      smallColumns: true,
      items: [
        big('mailings.highlightFields', mail('highlightFields'), 'doc.highlightFields'),
        big('mailings.addressBlock', mail('addressBlock'), 'doc.addressBlock'),
        big('mailings.greetingLine', mail('greetingLine'), 'doc.greetingLine'),
        split(big('mailings.insertField', mail('insertField'), 'doc.mergeField'), [
          ...(state.merge?.fields ?? []).map((name) =>
            choice(`mailings.field.${name}`, name, () =>
              c.runFocus({ cmd: 'mergeInsertField', name }),
            ),
          ),
          entry('mailings.insertField', 'commands.mailings.insertField'),
        ]),
        drop(
          'mailings.rules',
          'commands.mailings.rules',
          'doc.mergeRules',
          [
            ...tools.rules.map((k) => entry(`mailings.rule.${k}`, `mailMerge.rule.${k}`)),
            entry('mailings.showRules', 'mailMerge.rulesList.menu'),
          ],
          { ...small, ...data },
        ),
        named('mailings.matchFields', mail('matchFields'), 'doc.matchFields'),
        named('mailings.updateLabels', mail('updateLabels'), 'doc.updateLabels'),
      ],
    },
    {
      id: 'mergePreview',
      label: t(mail('preview')),
      smallColumns: true,
      items: [
        big('mailings.preview', mail('preview'), 'doc.previewResults'),
        control('mailings.records', t('commands.mailings.goToRecord'), tools.record),
        named('mailings.findRecipient', mail('findRecipient'), 'doc.findRecipient'),
        named('mailings.checkErrors', mail('checkErrors'), 'doc.checkErrors'),
      ],
    },
    {
      id: 'mergeFinish',
      label: t(mail('finishGroup')),
      items: [
        drop(
          'mailings.finish',
          mail('finish'),
          'doc.finishMerge',
          [
            entry('mailings.finishDocument', 'commands.mailings.finishDocument'),
            entry('mailings.finishPdfs', 'commands.mailings.finishPdfs'),
            entry('mailings.finishEmail', 'commands.mailings.finishEmail'),
            entry('mailings.mergeDocument', 'commands.mailings.mergeDocument'),
            entry('mailings.mergePdf', 'commands.mailings.mergePdf'),
          ],
          data,
        ),
      ],
    },
  ];
  return { id: 'mailings', label: t('ribbon.tabs.mailings'), groups };
}
