import type {
  EditCommand,
  PatternFills,
  SectionState,
  TableEdit,
  TableState,
} from '@blueoffice/platform';
import { ColorPalette, withTheme } from './DocColorPalette';
import { StyleStrip, type RibbonGroup, type RibbonItem, type RibbonTab } from '@blueoffice/ui';
import { useId, type ReactNode } from 'react';
import { useTranslation } from '@blueoffice/i18n';
import { arrangeGroup, borderCommands, kit, type DocRibbonContext } from './docRibbonTabs';
import { BORDER_GROUPS, BorderChoices, cellBorder, type BorderChoice } from './ParagraphBorders';
import { DOCUMENT_PROPERTIES } from './BuildingBlocks';
import { Field, lengthUnit } from './LayoutParagraph';
import { PictureSize } from './PictureFormat';
import { PictureEffectsPanel } from './PictureStyles';
import { changeShape } from './shapeFormat/catalog';
import { GalleryPreview, usePreview, type ShowPreview } from './shapeFormat/livePreview';
import {
  SHAPE_STYLES,
  lookSteps,
  lookText,
  mix,
  shapeLook,
  type ShapeLook,
} from './shapeFormat/looks';
import {
  ShapeFillPanel,
  ShapeOutlinePanel,
  TextEffectsPanel,
  TextFillPanel,
  TextOutlinePanel,
  WordArtPanel,
  type WarpPictures,
} from './shapeFormat/panels';
import { EditShapeEntries } from './shapeFormat/EditShapeEntries';
import { ShapesGallery } from './shapeFormat/ShapesGallery';
import { PenPresets, TablePenControls, type TablePen } from './TableBorderPen';
import {
  LookPreview,
  lookEdit,
  TABLE_LOOKS,
  TableStyleOptions,
  type LookOptions,
  type TableLookChoice,
} from './TableStyles';
import { markedLook, OwnStylePreview, TableStyleGallery, stripLooks } from './TableSets';
import editorStyles from './Editor.module.css';
import styles from './ContextTabs.module.css';

/**
 * The Mailings tab and BlueDoc's tabs for what is selected: Table Design, Table Layout, Shape
 * Format, Header & Footer. Groups, order and sizes follow black-box measurements of the desktop
 * word processor (1600 px wide at 125 %), as docRibbonTabs.tsx.
 */

// ---------------------------------------------------------------------------- Table Design

export interface DocTableTools {
  look: TableLookChoice;
  /** What was chosen while the document still answers: shown at once. */
  ahead: TableLookChoice | null;
  onLook: (look: TableLookChoice, applied: Promise<unknown>) => void;
  pen: TablePen;
  onPen: (pen: TablePen) => void;
}

export function tableDesignTab(c: DocRibbonContext, tools: DocTableTools): RibbonTab {
  const { t, state } = c;
  const { big, drop, choice, control } = kit(c);
  const noDoc = !state.doc;
  const edit = (e: TableEdit) => void c.runFocus({ cmd: 'tableEdit', edit: e });
  const border = (b: BorderChoice) =>
    edit(cellBorder(b, pen, state.edit?.format.table?.cellDiagonals));
  const { pen } = tools;
  const table = state.edit?.format.table;
  // A table with a style shows its own look and options.
  const styled = !!table?.style;
  const look = tools.ahead ?? {
    preset: styled ? (table?.look ?? '') : tools.look.preset,
    options: (styled && table?.lookOptions) || tools.look.options,
  };
  const setLook = (preset: string, options: LookOptions) => {
    // No preset: only the options of a table with another style.
    const kept = preset === 'clear' || preset.startsWith('style:') ? '' : preset;
    tools.onLook(
      { preset: kept, options },
      c.runFocus({ cmd: 'tableEdit', edit: lookEdit(preset, options) }),
    );
  };
  const looks = TABLE_LOOKS.map((l) => ({
    id: l.id,
    label: t(`tableStyles.looks.${l.id}`),
    preview: <LookPreview look={l} o={look.options} />,
  }));
  // A style from the file that is none of ours comes first in the strip.
  const marked = markedLook(table?.style, table?.look);
  const own = marked.startsWith('style:')
    ? [
        {
          id: marked,
          label: table?.style ?? '',
          preview: <OwnStylePreview id={marked.slice(6)} query={c.query} />,
        },
      ]
    : [];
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
        compactFirst: true,
        keepLarge: true,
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
                choices={stripLooks(t, look.options, own, looks)}
                current={marked}
                count={6}
                disabled={noDoc}
                onPick={(id) => setLook(id, look.options)}
              >
                {(close) => (
                  <TableStyleGallery
                    basic={looks}
                    current={marked}
                    style={table?.style}
                    options={look.options}
                    query={c.query}
                    onPick={(id) => {
                      close();
                      setLook(id, look.options);
                    }}
                    onDialog={(which) => {
                      close();
                      c.exec(which === 'new' ? 'table.newStyle' : 'table.modifyStyle');
                    }}
                  />
                )}
              </StyleStrip>,
            ),
            size: 'large',
          },
          drop('table.shading', 'docRibbon.table.shading', 'slide.fill', [], {
            menuContent: (close) => (
              <ColorPalette
                kind="shading"
                value={withTheme(
                  state.edit?.format.table?.shading,
                  state.edit?.format.table?.shadingTheme,
                )}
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
        keepLarge: true,
        items: [
          drop('table.borderStyles', 'docRibbon.table.borderStyles', 'doc.borderStyles', [], {
            menuContent: (close) => (
              <PenPresets
                onPick={(p) => {
                  close();
                  tools.onPen(p);
                }}
                onSample={() => {
                  close();
                  c.exec('table.borderSampler');
                }}
              />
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
            BORDER_GROUPS.flat().map((b) =>
              choice(`table.borders.${b}`, t(`tableBorders.presets.${b}`), () => border(b)),
            ),
            {
              menuContent: (close) => (
                <BorderChoices
                  label={t('docRibbon.table.borders')}
                  close={close}
                  cells
                  onPick={border}
                  commands={borderCommands(c.item)}
                />
              ),
            },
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
        keepLarge: true,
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
        collapseBelow: 900,
        collapseFirst: true,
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
        keepLarge: true,
        label: t('docRibbon.table.rowsColumns'),
        smallColumns: true,
        launcher: {
          id: 'table.insertCells',
          label: t('commands.table.insertCells'),
          onSelect: () => exec('table.insertCells'),
          enabled: !!table,
        },
        items: [
          drop('table.delete', 'docRibbon.table.delete', 'doc.tableDelete', [
            entry('table.deleteCells', 'commands.table.deleteCells'),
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
        collapseBelow: 900,
        collapseFirst: true,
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
        collapseBelow: 900,
        collapseFirst: true,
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
        collapseFirst: true,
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

function ShapeThumb({ look }: { look: ShapeLook }) {
  const [fill, line, weight] = shapeLook(look);
  const id = useId();
  const shaded = look.kind === 'shaded' || look.kind === 'raised';
  const glow = look.kind === 'glowing' ? `drop-shadow(0 0 2px #${look.color})` : undefined;
  return (
    <svg width="44" height="34" viewBox="0 0 44 34" aria-hidden="true">
      {shaded && (
        <linearGradient id={id} x2="0" y2="1">
          <stop stopColor={`#${fill}`} />
          <stop offset="1" stopColor={`#${mix(fill, -0.45)}`} />
        </linearGradient>
      )}
      <rect
        x="3"
        y="3"
        width="38"
        height="28"
        rx="4"
        fill={shaded ? `url(#${id})` : fill === 'none' ? '#fff' : `#${fill}`}
        fillOpacity={fill === 'none' ? 0 : 1}
        stroke={line === 'none' ? 'none' : `#${line}`}
        strokeWidth={weight + 0.5}
        style={{
          filter: look.kind === 'raised' ? 'drop-shadow(0 1.5px 1px rgb(0 0 0 / 50%))' : glow,
        }}
      />
      <text
        x="22"
        y="21"
        textAnchor="middle"
        fontSize="11.5"
        fontFamily="inherit"
        fill={fill === 'none' ? 'currentColor' : `#${lookText(look)}`}
      >
        Abc
      </text>
    </svg>
  );
}

/** The whole gallery of shape styles. */
function ShapeLooks({
  label,
  looks,
  text,
  onPick,
}: {
  label: string;
  looks: { id: string; look: ShapeLook; label: string; preview: ReactNode }[];
  text: boolean;
  onPick: (id: string) => void;
}) {
  const preview = usePreview();
  return (
    <div className={styles.shapeLooks} role="menu" aria-label={label}>
      {looks.map((l) => (
        <button
          key={l.id}
          type="button"
          role="menuitem"
          data-shape-look={l.id}
          aria-label={l.label}
          title={l.label}
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => onPick(l.id)}
          {...preview(...lookSteps(l.look, text))}
        >
          {l.preview}
        </button>
      ))}
    </div>
  );
}

/** Shape effects: the same presets as a picture's. */
const shapeEffect = (cmd: EditCommand): EditCommand =>
  cmd.cmd === 'pictureEffect' ? { ...cmd, cmd: 'shapeEffect' } : cmd;

export interface DocShapeTools {
  /** Inserts a shape of the gallery. */
  onShape: (id: string) => void;
  /** Several commands as one undo step. */
  steps: (cmds: EditCommand[]) => void;
  /** Live preview of the galleries. */
  preview: ShowPreview;
  /** Fills the shape with a picture from a file. */
  onPictureFill: () => void;
  loadPatterns: () => Promise<PatternFills | null>;
  /** Drawings of Text Effects › Transform. */
  loadWarps: () => Promise<WarpPictures>;
}

export function shapeTab(c: DocRibbonContext, tools: DocShapeTools): RibbonTab {
  const { t, state } = c;
  const { named, big, choice, drop, small, control } = kit(c);
  const f = state.edit?.format;
  const shape = { enabled: !!state.doc && !!f?.shapeTools };
  const send = (cmd: EditCommand) => void c.runFocus(cmd);
  // The object is a text box or a shape with text.
  const text = !!state.edit?.drawing?.textBox;
  const pickLook = (id: string) => {
    const look = SHAPE_STYLES.find((s) => s.id === id);
    if (look) tools.steps(lookSteps(look, text));
  };
  const looks = SHAPE_STYLES.map((s) => ({
    id: s.id,
    look: s,
    label: t('docRibbon.shape.look', { kind: t(`docRibbon.shape.kind.${s.kind}`), color: s.color }),
    preview: <ShapeThumb look={s} />,
  }));
  /** A menu whose choices are previewed on the page; a choice closes it. */
  const live = (panel: (pick: (cmd: EditCommand) => void) => ReactNode) => (close: () => void) => (
    <GalleryPreview show={tools.preview}>
      {panel((cmd) => {
        close();
        send(cmd);
      })}
    </GalleryPreview>
  );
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
        keepLarge: true,
        label: t('docRibbon.shape.insert'),
        smallColumns: true,
        items: [
          drop('shape.insert', 'commands.insert.shapes', 'insert.shapes', [], {
            menuContent: (close) => (
              <ShapesGallery
                label={t('commands.insert.shapes')}
                onPick={(id) => {
                  close();
                  tools.onShape(id);
                }}
              />
            ),
          }),
          drop('shape.change', 'docRibbon.shape.edit', 'slide.path', [], {
            ...small,
            labelled: false,
            ...shape,
            menuContent: (close) => (
              <GalleryPreview show={tools.preview}>
                <EditShapeEntries c={c} close={close} />
                <ShapesGallery
                  label={t('docRibbon.shape.edit')}
                  change
                  onPick={(id) => {
                    close();
                    tools.steps(changeShape(id));
                  }}
                />
              </GalleryPreview>
            ),
          }),
          kit(c).tiny('insert.textBox', 'docRibbon.shape.textBox', 'insert.textBox'),
        ],
      },
      {
        id: 'shapeStyles',
        keepLarge: true,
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
                  <GalleryPreview show={tools.preview}>
                    <ShapeLooks
                      label={t('shapeFormat.styles')}
                      looks={looks}
                      text={text}
                      onPick={(id) => {
                        close();
                        pickLook(id);
                      }}
                    />
                  </GalleryPreview>
                )}
              </StyleStrip>,
            ),
            size: 'large',
          },
          drop('shape.fill', 'docRibbon.shape.fill', 'slide.fill', [], {
            ...small,
            ...shape,
            menuContent: (close) =>
              live((pick) => (
                <ShapeFillPanel
                  color="2E75B6"
                  pick={pick}
                  loadPatterns={tools.loadPatterns}
                  onPicture={() => {
                    close();
                    tools.onPictureFill();
                  }}
                />
              ))(close),
          }),
          drop('shape.outline', 'docRibbon.shape.outline', 'doc.pictureBorder', [], {
            ...small,
            ...shape,
            menuContent: live((pick) => <ShapeOutlinePanel pick={pick} />),
          }),
          drop('shape.effects', 'docRibbon.shape.effects', 'slide.effects', [], {
            ...small,
            ...shape,
            menuContent: (close) => (
              <GalleryPreview show={(cmds) => tools.preview(cmds && cmds.map(shapeEffect))}>
                <PictureEffectsPanel send={(cmd) => send(shapeEffect(cmd))} close={close} />
              </GalleryPreview>
            ),
          }),
        ],
      },
      {
        id: 'wordArtStyles',
        keepLarge: true,
        label: t('docRibbon.shape.wordArt'),
        smallColumns: true,
        items: [
          drop('shape.wordArt', 'docRibbon.shape.quickStyles', 'slide.wordArt', [], {
            ...shape,
            menuContent: live((pick) => <WordArtPanel pick={pick} />),
          }),
          drop('shape.textFill', 'docRibbon.shape.textFill', 'format.fontColor', [], {
            size: 'small',
            ...shape,
            menuContent: live((pick) => <TextFillPanel pick={pick} />),
          }),
          drop('shape.textOutline', 'docRibbon.shape.textOutline', 'format.highlighter', [], {
            size: 'small',
            ...shape,
            menuContent: live((pick) => <TextOutlinePanel pick={pick} />),
          }),
          drop('shape.textEffects', 'docRibbon.shape.textEffects', 'format.textEffects', [], {
            size: 'small',
            ...shape,
            menuContent: live((pick) => (
              <TextEffectsPanel pick={pick} loadWarps={tools.loadWarps} />
            )),
          }),
        ],
      },
      {
        id: 'shapeText',
        keepLarge: true,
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
        keepLarge: true,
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
                free={f?.drawing?.lockAspect === false}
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
  const { apart, big, named, tiny, entry, choice, drop, control, check } = kit(c);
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
        keepLarge: true,
        label: t('ribbon.groups.headerFooter'),
        stacked: true,
        items: tools.galleries,
      },
      {
        id: 'hfContent',
        keepLarge: true,
        label: t('ribbon.tabs.insert'),
        smallColumns: true,
        items: [
          big('insert.dateTime', 'docRibbon.hf.dateTime', 'doc.dateTime'),
          drop('hf.docInfo', 'docRibbon.hf.docInfo', 'doc.docInfo', [
            ...DOC_INFO.map(([id, instr]) =>
              choice(
                `hf.info.${id}`,
                t(`docRibbon.hf.info.${id}`),
                () => void c.runFocus({ cmd: 'insertField', instr }),
              ),
            ),
            // The other properties of the document, then any field.
            ...DOCUMENT_PROPERTIES.filter(([name]) => !DOC_INFO.some(([id]) => id === name)).map(
              ([name, instr], i) => {
                const line = choice(
                  `hf.property.${name}`,
                  t(`backstage.props.${name}`),
                  () => void c.runFocus({ cmd: 'insertField', instr }),
                );
                return i === 0 ? apart(line) : line;
              },
            ),
            apart(entry('insert.field', 'commands.insert.field')),
          ]),
          tools.quickParts,
          named('insert.image', 'docRibbon.hf.pictures', 'insert.image'),
        ],
      },
      {
        id: 'hfNavigation',
        keepLarge: true,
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
        keepLarge: true,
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
        keepLarge: true,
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
      collapseBelow: 900,
      compactNamed: true,
      label: t('ribbon.groups.mergeCreate'),
      items: [
        big('mailings.envelopes', 'commands.mailings.envelopes', 'doc.envelope'),
        big('mailings.labels', 'commands.mailings.labels', 'doc.labels'),
      ],
    },
    {
      id: 'mergeData',
      compactNamed: true,
      label: t(mail('start')),
      items: [
        drop('mailings.start', mail('start'), 'doc.startMerge', [
          ...(['letters', 'email', 'envelopes', 'labels', 'directory', 'normal'] as const).map(
            (k) =>
              entry(
                `mailings.kind.${k}`,
                mail(`kinds.${k}`),
                k === 'envelopes' ? 'doc.envelope' : k === 'labels' ? 'doc.labels' : undefined,
              ),
          ),
          entry('mailings.wizard', 'commands.mailings.wizard'),
        ]),
        split(big('mailings.selectRecipients', mail('recipients'), 'doc.recipients'), [
          entry('mailings.newList', mail('newList'), 'doc.editRecipients'),
          entry('mailings.selectRecipients', mail('fromFile'), 'doc.recipients'),
          entry('mailings.fromServer', 'commands.mailings.fromServer'),
        ]),
        big('mailings.editRecipients', mail('editRecipients'), 'doc.editRecipients'),
      ],
    },
    {
      id: 'mergeWrite',
      compactNamed: true,
      label: t(mail('write')),
      smallColumns: true,
      items: [
        {
          ...big('mailings.highlightFields', mail('highlightFields'), 'doc.highlightFields'),
          compactAs: 'large',
        },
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
          { ...small, ...data, compactAs: 'icon' },
        ),
        {
          ...named('mailings.matchFields', mail('matchFields'), 'doc.matchFields'),
          compactAs: 'icon',
        },
        {
          ...named('mailings.updateLabels', mail('updateLabels'), 'doc.updateLabels'),
          compactAs: 'icon',
        },
      ],
    },
    {
      id: 'mergePreview',
      collapseBelow: 900,
      keepLarge: true,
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
      keepLarge: true,
      label: t(mail('finishGroup')),
      items: [
        drop(
          'mailings.finish',
          mail('finish'),
          'doc.finishMerge',
          [
            entry('mailings.finishDocument', 'commands.mailings.finishDocument'),
            entry('mailings.finishPrint', 'commands.mailings.finishPrint'),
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
