/**
 * Table Design and Table Layout of BlueSlide: the tabs of a selected table, in the order of
 * desktop presentation programs. The engine side is `slide_edit::table_cmds`.
 */
import type { CommandRegistry } from '@blueoffice/editor';
import { useTranslation } from '@blueoffice/i18n';
import type {
  SlideCellVert,
  SlideCommand,
  SlideEditResult,
  SlidePaintColor,
  SlidePaintEffect,
  SlidePaintFill,
  SlideTableBorder,
  SlideTableFormat,
  SlideTablePen,
  SlideTableStyle,
} from '@blueoffice/platform';
import {
  Dialog,
  Icon,
  Popover,
  StyleStrip,
  type RibbonGroup,
  type RibbonItem,
  type RibbonTab,
} from '@blueoffice/ui';
import { ChevronDown } from 'lucide-react';
import { useEffect, useMemo, useState, type ReactNode } from 'react';
import { ShapeColorMenu, type PaletteLoader } from './format/ShapeColorMenu';
import { shadowTiles, reflectionTiles } from './format/effectTiles';
import { EffectsMenu as TextEffectsMenu } from './fxMenus';
import { NumberField, Tiles, cssOf, lengthUnit, plain, roundTo, scheme } from './format/fields';
import format from './format/format.module.css';
import dialog from './officeFeel.module.css';
import { arrangeGroup } from './objectTabs';
import { kit, noPalette, type RibbonContext } from './ribbonTabs';
import styles from './tableTabs.module.css';

type T = RibbonContext['t'];

// ---------------------------------------------------------------------------- State

/** Drawing with the pen, or taking lines away. */
export type TableTool = 'draw' | 'erase' | null;

export interface TableTools {
  pen: SlideTablePen;
  setPen: (pen: SlideTablePen) => void;
  tool: TableTool;
  setTool: (tool: TableTool) => void;
  gridlines: boolean;
  setGridlines: (on: boolean) => void;
  dialog: 'split' | 'margins' | null;
  setDialog: (d: 'split' | 'margins' | null) => void;
}

const GRIDLINES_KEY = 'bo.slide.tableGridlines';

/** Pen, tool and dialogs of the table tabs. */
export function useTableTools(): TableTools {
  const [pen, setPen] = useState<SlideTablePen>({ color: scheme('tx1'), width: 1 });
  const [tool, setTool] = useState<TableTool>(null);
  const [open, setDialog] = useState<TableTools['dialog']>(null);
  // Shown until turned off, as in the reference; kept per browser.
  const [gridlines, show] = useState(() => {
    try {
      return localStorage.getItem(GRIDLINES_KEY) !== '0';
    } catch {
      return true;
    }
  });
  return useMemo(
    () => ({
      pen,
      setPen,
      tool,
      setTool,
      gridlines,
      setGridlines: (on) => {
        show(on);
        try {
          localStorage.setItem(GRIDLINES_KEY, on ? '1' : '0');
        } catch {
          // Storage unavailable: the choice lasts for this session.
        }
      },
      dialog: open,
      setDialog,
    }),
    [pen, tool, gridlines, open],
  );
}

/** Text commands of shapes, for the cells of a selected table. */
export function onTable(cmd: SlideCommand, edit: SlideEditResult | null): SlideCommand {
  if (!edit?.tableFormat) return cmd;
  if (cmd.cmd === 'wordArtStyle') return { ...cmd, cmd: 'tableWordArt' };
  if (cmd.cmd === 'setTextPaint') return { ...cmd, cmd: 'tableTextPaint' };
  return cmd;
}

// ---------------------------------------------------------------------------- Commands

const OPTIONS = [
  ['table.headerRow', 'headerRow', 'firstRow'],
  ['table.totalRow', 'totalRow', 'lastRow'],
  ['table.bandedRows', 'bandedRows', 'bandRow'],
  ['table.firstColumn', 'firstColumn', 'firstCol'],
  ['table.lastColumn', 'lastColumn', 'lastCol'],
  ['table.bandedColumns', 'bandedColumns', 'bandCol'],
] as const;

/** Borders ▾, in groups. */
const BORDERS: readonly (readonly SlideTableBorder[])[] = [
  ['none', 'all', 'outside', 'inside'],
  ['top', 'bottom', 'left', 'right'],
  ['insideH', 'insideV', 'diagDown', 'diagUp'],
];

const VERTS: readonly SlideCellVert[] = ['horz', 'vert', 'vert270', 'wordArtVert'];
const ANCHORS = [
  ['t', 'Top'],
  ['ctr', 'Middle'],
  ['b', 'Bottom'],
] as const;
const ALIGNS = [
  ['left', 'Left', 3],
  ['center', 'Center', 5.5],
  ['right', 'Right', 8],
] as const;

/** Left, top, right, bottom, points. */
const MARGINS: readonly (readonly [string, [number, number, number, number]])[] = [
  ['normal', [7.2, 3.6, 7.2, 3.6]],
  ['none', [0, 0, 0, 0]],
  ['narrow', [3.6, 3.6, 3.6, 3.6]],
  ['wide', [10.8, 10.8, 10.8, 10.8]],
];

export interface TableState {
  hasDeck?: boolean;
  hasTable: boolean;
  table?: SlideTableFormat;
}

/** Registers the commands of both tabs; returns what takes them away again. */
export function registerTableTools<S extends TableState>(
  reg: CommandRegistry<S>,
  run: (cmd: SlideCommand) => void,
  tools: TableTools,
): () => void {
  const off: (() => void)[] = [];
  const on = (s: S) => s.hasTable;
  const add = (
    id: string,
    act: (s: S) => void,
    isEnabled: (s: S) => boolean = on,
    isChecked?: (s: S) => boolean,
  ) => off.push(reg.register({ id, isEnabled, isChecked, run: act }));
  for (const [id, , flag] of OPTIONS)
    add(
      id,
      (s) => run({ cmd: 'tableOptions', [flag]: !s.table?.[flag] }),
      on,
      (s) => !!s.table?.[flag],
    );
  add('table.clearStyle', () => run({ cmd: 'setTableStyleId' }));
  for (const which of BORDERS.flat())
    add(
      `table.border.${which}`,
      () => run({ cmd: 'tableBorders', which, ...(which === 'none' ? {} : { pen: tools.pen }) }),
      (s) => on(s) && hasLine(which, s.table?.picked),
    );
  const tool = (t: TableTool) => () => tools.setTool(tools.tool === t ? null : t);
  add(
    'table.draw',
    tool('draw'),
    (s) => s.hasTable || !!s.hasDeck,
    () => tools.tool === 'draw',
  );
  add('table.eraser', tool('erase'), on, () => tools.tool === 'erase');
  add('table.fill', () => run({ cmd: 'tableCellFill', fill: solid(scheme('accent1')) }));
  add('table.noFill', () => run({ cmd: 'tableCellFill', fill: { kind: 'none' } }));

  for (const what of ['table', 'column', 'row'] as const)
    add(`table.select.${what}`, () => run({ cmd: 'tableSelectPart', what }));
  add(
    'table.gridlines',
    () => tools.setGridlines(!tools.gridlines),
    on,
    () => tools.gridlines,
  );
  add('table.deleteTable', () => {
    run({ cmd: 'tableSelectPart', what: 'table' });
    run({ cmd: 'delete' });
  });
  add(
    'table.merge',
    () => run({ cmd: 'tableMerge' }),
    (s) => !!s.table?.canMerge,
  );
  add('table.split', () => tools.setDialog('split'));
  add('table.distributeRows', () => run({ cmd: 'tableDistribute', rows: true }));
  add('table.distributeCols', () => run({ cmd: 'tableDistribute', rows: false }));
  for (const [anchor, name] of ANCHORS)
    add(
      `table.anchor${name}`,
      () => run({ cmd: 'tableCells', anchor }),
      on,
      (s) => s.table?.anchor === anchor,
    );
  for (const vert of VERTS)
    add(
      `table.vert.${vert}`,
      () => run({ cmd: 'tableCells', vert }),
      on,
      (s) => s.table?.vert === vert,
    );
  for (const [id, margins] of MARGINS)
    add(
      `table.margins.${id}`,
      () => run({ cmd: 'tableCells', margins }),
      on,
      (s) => margins.every((v, i) => Math.abs(v - (s.table?.margins?.[i] ?? -1)) < 0.05),
    );
  add('table.margins.custom', () => tools.setDialog('margins'));
  add(
    'table.lockAspect',
    (s) => run({ cmd: 'setLockAspect', on: !s.table?.lockAspect }),
    on,
    (s) => !!s.table?.lockAspect,
  );
  return () => off.forEach((f) => f());
}

const solid = (color: SlidePaintColor): SlidePaintFill => ({ kind: 'solid', color });

/** Whether the selected cells have such a line: one cell has none inside. */
export function hasLine(
  which: SlideTableBorder,
  [rows, cols]: readonly [number, number] = [2, 2],
): boolean {
  if (which === 'inside') return rows > 1 || cols > 1;
  if (which === 'insideH') return rows > 1;
  if (which === 'insideV') return cols > 1;
  return true;
}

// ---------------------------------------------------------------------------- Style gallery

const GROUPS = ['custom', 'document', 'light', 'medium', 'dark'] as const;
type StyleGroup = (typeof GROUPS)[number];

/** Name of a style: what the deck calls it, else its look and colour. */
export function styleName(t: T, s: SlideTableStyle): string {
  if (s.name) return s.name;
  const [, look = s.look, n = ''] = /^([a-z]+)(\d?)$/.exec(s.look) ?? [];
  const base = t(`slideTable.look.${look}`, { n });
  return s.accent > 0 ? t('slideTable.withAccent', { name: base, n: s.accent }) : base;
}

const Preview = ({ svg }: { svg: string }) => (
  // Drawn by the engine from colours and numbers only; as a picture it cannot run anything.
  <img
    className={styles.preview}
    alt=""
    draggable={false}
    src={`data:image/svg+xml,${encodeURIComponent(svg)}`}
  />
);

function StyleGallery({
  load,
  version,
  current,
  t,
  onPick,
  onClear,
}: {
  load: () => Promise<SlideTableStyle[] | null>;
  /** Changes when the previews do (theme, options). */
  version: string;
  current: string | undefined;
  t: T;
  onPick: (id: string, keep: boolean) => void;
  onClear: () => void;
}) {
  const [list, setList] = useState<SlideTableStyle[]>([]);
  const [menu, setMenu] = useState<string | null>(null);
  const [filter, setFilter] = useState<StyleGroup | 'all'>('all');
  useEffect(() => {
    let live = true;
    load().then(
      (l) => live && setList(l ?? []),
      () => undefined,
    );
    return () => {
      live = false;
    };
  }, [load, version]);
  const choices = list.map((s) => ({
    id: s.id,
    label: styleName(t, s),
    preview: <Preview svg={s.svg} />,
  }));
  // The strip starts with the usual looks; the whole list is under the arrow.
  const first = choices.findIndex((_, i) => list[i]?.look === 'medium2');
  const strip = first > 0 ? [...choices.slice(first), ...choices.slice(0, first)] : choices;
  return (
    <StyleStrip
      label={t('ribbon.groups.tableStyles')}
      testId="table-styles"
      tall
      choices={strip}
      current={current ?? null}
      count={7}
      onPick={(id) => onPick(id, false)}
    >
      {(close) => (
        <div className={styles.gallery}>
          <div className={styles.filter}>
            <select
              aria-label={t('slideTable.filter')}
              data-testid="table-style-filter"
              value={filter}
              onChange={(e) => setFilter(e.target.value as StyleGroup | 'all')}
            >
              <option value="all">{t('slideTable.group.all')}</option>
              {GROUPS.filter((g) => list.some((s) => s.group === g)).map((g) => (
                <option key={g} value={g}>
                  {t(`slideTable.group.${g}`)}
                </option>
              ))}
            </select>
          </div>
          <div className={styles.scroll}>
            {GROUPS.map((g) => {
              const of = choices.filter((_, i) => list[i]?.group === g);
              if (of.length === 0 || (filter !== 'all' && filter !== g)) return null;
              return (
                <div key={g} role="group" aria-label={t(`slideTable.group.${g}`)}>
                  <div className={styles.heading}>{t(`slideTable.group.${g}`)}</div>
                  <div className={styles.styles}>
                    {of.map((c) => (
                      <button
                        key={c.id}
                        type="button"
                        data-table-style={c.id}
                        aria-label={c.label}
                        aria-pressed={c.id === current}
                        title={c.label}
                        onMouseDown={(e) => e.preventDefault()}
                        onClick={() => {
                          close();
                          onPick(c.id, false);
                        }}
                        onContextMenu={(e) => {
                          e.preventDefault();
                          e.stopPropagation();
                          setMenu(menu === c.id ? null : c.id);
                        }}
                      >
                        {c.preview}
                      </button>
                    ))}
                    {of.some((c) => c.id === menu) && menu && (
                      <div className={styles.styleMenu} role="group">
                        {(['apply', 'applyKeep'] as const).map((k) => (
                          <button
                            key={k}
                            type="button"
                            data-testid={`table-style-${k}`}
                            onMouseDown={(e) => e.preventDefault()}
                            onClick={() => {
                              close();
                              setMenu(null);
                              onPick(menu, k === 'applyKeep');
                            }}
                          >
                            {t(`slideTable.${k}`)}
                          </button>
                        ))}
                      </div>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
          <button
            type="button"
            className={styles.wide}
            data-testid="table-style-clear"
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => {
              close();
              onClear();
            }}
          >
            <Icon name="slide.reset" size={16} />
            {t('slideTable.clear')}
          </button>
        </div>
      )}
    </StyleStrip>
  );
}

// ---------------------------------------------------------------------------- Shading

const GRADIENTS: readonly (readonly [string, number | 'circle'])[] = [
  ['down', 90],
  ['right', 0],
  ['downRight', 45],
  ['upRight', 315],
  ['centre', 'circle'],
];

const gradient = (accent: string, way: number | 'circle'): SlidePaintFill => ({
  kind: 'gradient',
  stops: [
    { pos: 0, color: scheme(accent, 40, 60) },
    { pos: 100, color: scheme(accent) },
  ],
  ...(way === 'circle' ? { path: 'circle' as const, angle: 0 } : { angle: way }),
  rotate: true,
});

const picture = (data: string, tile: boolean): SlidePaintFill => ({
  kind: 'picture',
  data,
  offsets: [0, 0, 0, 0],
  transparency: 0,
  rotate: true,
  ...(tile
    ? { tile: { tx: 0, ty: 0, sx: 100, sy: 100, algn: 'tl' as const, flip: 'none' as const } }
    : {}),
});

/** A part of the Shading menu that unfolds in place. */
function Fold({ id, label, children }: { id: string; label: string; children: ReactNode }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button
        type="button"
        className={styles.wide}
        data-testid={id}
        aria-expanded={open}
        onMouseDown={(e) => e.preventDefault()}
        onClick={() => setOpen(!open)}
      >
        {label}
        <ChevronDown size={12} aria-hidden="true" className={styles.foldArrow} />
      </button>
      {open && children}
    </>
  );
}

function Textures({
  t,
  query,
  onPick,
}: {
  t: T;
  query: (cmd: SlideCommand) => Promise<SlideEditResult | null>;
  onPick: (png: string) => void;
}) {
  const [list, setList] = useState<{ id: string; png: string }[]>([]);
  useEffect(() => {
    let live = true;
    void query({ cmd: 'textures' }).then((r) => live && setList(r?.textures ?? []));
    return () => {
      live = false;
    };
  }, [query]);
  return (
    <div className={format.textures}>
      <Tiles
        columns={4}
        onPick={onPick}
        items={list.map((x) => ({
          id: x.id,
          label: t(`slideFormat.textures.${x.id}`),
          value: x.png,
          face: (
            <span
              className={format.texture}
              style={{ backgroundImage: `url(data:image/png;base64,${x.png})` }}
            />
          ),
        }))}
      />
    </div>
  );
}

function ShadingMenu({ c, o, close }: { c: RibbonContext; o: TableTabOptions; close: () => void }) {
  const { t, run } = c;
  const fill = (f: SlidePaintFill | undefined) => {
    close();
    run({ cmd: 'tableCellFill', ...(f ? { fill: f } : {}) });
  };
  const load = c.palette ?? noPalette;
  return (
    <ShapeColorMenu
      load={load}
      none={t('slideFormat.noFill')}
      onPick={(color) => fill(color ? solid(color) : { kind: 'none' })}
    >
      <button
        type="button"
        className={styles.wide}
        data-testid="table-fill-picture"
        onMouseDown={(e) => e.preventDefault()}
        onClick={() => {
          close();
          void o.pickPicture().then((data) => {
            if (data) run({ cmd: 'tableCellFill', fill: picture(data, false) });
          });
        }}
      >
        {t('slideTable.picture')}
      </button>
      <Fold id="table-fill-gradient" label={t('slideTable.gradient')}>
        <Tiles
          columns={5}
          onPick={(f: SlidePaintFill) => fill(f)}
          items={[1, 2, 3, 4, 5, 6].flatMap((n) =>
            GRADIENTS.map(([id, way]) => ({
              id: `${n}-${id}`,
              label: t('slideTable.gradientOf', { way: t(`slideTable.way.${id}`), n }),
              value: gradient(`accent${n}`, way),
              face: <GradientFace load={load} accent={`accent${n}`} way={way} />,
            })),
          )}
        />
      </Fold>
      <Fold id="table-fill-texture" label={t('slideFormat.texture')}>
        <Textures t={t} query={o.query} onPick={(png) => fill(picture(png, true))} />
      </Fold>
      <Fold id="table-fill-background" label={t('slideTable.background')}>
        <ShapeColorMenu
          load={load}
          none={t('slideTable.noBackground')}
          onPick={(color) => {
            close();
            run({ cmd: 'tableBackground', fill: color ? solid(color) : { kind: 'none' } });
          }}
        />
      </Fold>
    </ShapeColorMenu>
  );
}

function GradientFace({
  load,
  accent,
  way,
}: {
  load: PaletteLoader;
  accent: string;
  way: number | 'circle';
}) {
  const [rgb, setRgb] = useState('808080');
  useEffect(() => {
    let live = true;
    load().then(
      (p) => {
        const c = p?.theme.flatMap((x) => x.colors).find((x) => x.scheme === accent && !x.lumMod);
        if (live && c) setRgb(c.rgb);
      },
      () => undefined,
    );
    return () => {
      live = false;
    };
  }, [load, accent]);
  const light = `color-mix(in srgb, #${rgb} 40%, white)`;
  return (
    <span
      className={format.tileFill}
      style={{
        backgroundImage:
          way === 'circle'
            ? `radial-gradient(${light}, #${rgb})`
            : `linear-gradient(${way + 90}deg, ${light}, #${rgb})`,
      }}
    />
  );
}

// ---------------------------------------------------------------------------- Pen

const DASHES = [
  ['solid', undefined],
  ['sysDot', '1 1'],
  ['sysDash', '3 1'],
  ['dash', '4 3'],
  ['dashDot', '4 3 1 3'],
  ['lgDash', '8 3'],
  ['lgDashDot', '8 3 1 3'],
  ['lgDashDotDot', '8 3 1 3 1 3'],
] as const;
const WEIGHTS = [0.25, 0.5, 0.75, 1, 1.5, 2.25, 3, 4.5, 6];

function PenLine({ dash, width, w }: { dash?: string; width: number; w: number }) {
  const px = Math.max(1, (width * 4) / 3);
  return (
    <svg width={w} height="12" aria-hidden="true">
      <path
        d={`M0 6h${w}`}
        stroke="currentColor"
        strokeWidth={px}
        strokeDasharray={dash
          ?.split(' ')
          .map((v) => Number(v) * px)
          .join(' ')}
      />
    </svg>
  );
}

function PenList<V extends string | number>({
  label,
  testId,
  value,
  lines,
  onPick,
}: {
  label: string;
  testId: string;
  value: V;
  lines: readonly { id: V; name: string; caption?: string; dash?: string; width: number }[];
  onPick: (id: V) => void;
}) {
  const now = lines.find((l) => l.id === value);
  const face = (l: (typeof lines)[number], w: number) => (
    <>
      {l.caption && <span className={styles.caption}>{l.caption}</span>}
      <PenLine dash={l.dash} width={l.width} w={l.caption ? w - 36 : w} />
    </>
  );
  return (
    <Popover
      label={now ? `${label}: ${now.name}` : label}
      testId={testId}
      menuId={testId}
      className={styles.penBox}
      trigger={
        <>
          {now && face(now, 76)}
          <ChevronDown size={12} aria-hidden="true" />
        </>
      }
    >
      {(close) => (
        <div className={styles.penLines} role="menu" aria-label={label}>
          {lines.map((l) => (
            <button
              key={l.id}
              type="button"
              role="menuitemradio"
              aria-checked={l.id === value}
              aria-label={l.name}
              title={l.name}
              data-choice={l.id}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => {
                close();
                onPick(l.id);
              }}
            >
              {face(l, 150)}
            </button>
          ))}
        </div>
      )}
    </Popover>
  );
}

function PenControls({
  c,
  tools: { pen, setPen, setTool },
}: {
  c: RibbonContext;
  tools: TableTools;
}) {
  const { t } = c;
  // Another pen is meant for drawing, as in the reference.
  const change = (p: Partial<SlideTablePen>) => {
    setPen({ ...pen, ...p });
    setTool('draw');
  };
  const load = c.palette ?? noPalette;
  return (
    <div className={styles.pen} role="group" aria-label={t('tableBorders.pen')}>
      <PenList
        label={t('slideTable.penStyle')}
        testId="table-pen-style"
        value={pen.dash ?? 'solid'}
        lines={DASHES.map(([id, dash]) => ({
          id: id as string,
          name: t(`slideFormat.dashes.${id}`),
          dash,
          width: 1.5,
        }))}
        onPick={(dash) => change({ dash: dash === 'solid' ? undefined : dash })}
      />
      <PenList
        label={t('slideTable.penWeight')}
        testId="table-pen-weight"
        value={pen.width}
        lines={WEIGHTS.map((w) => ({
          id: w,
          name: t('docRibbon.table.points', { n: w.toLocaleString() }),
          caption: t('docRibbon.table.points', { n: w.toLocaleString() }),
          width: w,
        }))}
        onPick={(width) => change({ width })}
      />
      <Popover
        label={t('tableBorders.penColor')}
        testId="table-pen-color"
        menuId="table-pen-color"
        className={styles.penBox}
        trigger={
          <>
            <Icon name="slide.outline" size={16} />
            <PenColor load={load} color={pen.color} />
            <span className={styles.caption}>{t('tableBorders.penColor')}</span>
            <ChevronDown size={12} aria-hidden="true" />
          </>
        }
      >
        {(close) => (
          <ShapeColorMenu
            load={load}
            onPick={(color) => {
              close();
              if (color) change({ color });
            }}
          />
        )}
      </Popover>
    </div>
  );
}

/** The pen's colour as drawn. */
function PenColor({ load, color }: { load: PaletteLoader; color: SlidePaintColor }) {
  const [palette, setPalette] = useState<Awaited<ReturnType<PaletteLoader>>>(null);
  useEffect(() => {
    let live = true;
    load().then(
      (p) => live && setPalette(p),
      () => undefined,
    );
    return () => {
      live = false;
    };
  }, [load]);
  const rgb =
    color.rgb ||
    palette?.theme.flatMap((x) => x.colors).find((x) => x.scheme === color.scheme && !x.lumMod)
      ?.rgb;
  return <span className={styles.penColor} style={{ background: cssOf(plain(rgb || '000000')) }} />;
}

// ---------------------------------------------------------------------------- Effects

function EffectsMenu({ c, close }: { c: RibbonContext; close: () => void }) {
  const { t, run } = c;
  const now = c.edit?.tableFormat?.effects ?? [];
  const part = (
    kind: 'shadow' | 'reflection',
    label: string,
    items: { id: string; label: string; value: SlidePaintEffect; face: ReactNode }[],
  ) => (
    <div role="group" aria-label={label}>
      <div className={styles.heading}>{label}</div>
      <Tiles
        columns={6}
        onPick={(effect: SlidePaintEffect | null) => {
          close();
          run(effect ? { cmd: 'tableEffect', effect } : { cmd: 'tableEffect', clear: kind });
        }}
        items={[
          {
            id: `no-${kind}`,
            label: t('slideFormat.noEffect'),
            value: null as SlidePaintEffect | null,
            face: <span className={format.shape} />,
            on: !now.some((e) => e.kind === kind),
          },
          ...items,
        ]}
      />
    </div>
  );
  return (
    <div className={styles.effects}>
      {part('shadow', t('slideFormat.shadow'), shadowTiles(t))}
      {part('reflection', t('slideFormat.reflection'), reflectionTiles(t))}
    </div>
  );
}

// ---------------------------------------------------------------------------- Table Design

export interface TableTabOptions {
  tools: TableTools;
  language: string;
  query: (cmd: SlideCommand) => Promise<SlideEditResult | null>;
  /** A picture file as base64. */
  pickPicture: () => Promise<string | null>;
  /** Changes with the theme. */
  look: string;
  loadStyles: () => Promise<SlideTableStyle[] | null>;
  /** WordArt Styles, as on the shape tab. */
  wordArt: RibbonGroup[];
}

export function tableDesignTab(c: RibbonContext, o: TableTabOptions): RibbonTab {
  const { t, item, run, edit } = c;
  const { check, drop, control } = kit(c);
  const f = edit?.tableFormat;
  const big = (id: string, label: string, iconName: string): RibbonItem => ({
    ...item(id, label, null),
    iconName,
  });
  const version = [o.look, ...OPTIONS.map(([, , k]) => (f?.[k] ? 1 : 0))].join('|');
  return {
    id: 'tableDesign',
    context: 'table',
    label: t('ribbon.tabs.tableDesign'),
    groups: [
      {
        id: 'tableStyleOptions',
        label: t('ribbon.groups.tableStyleOptions'),
        smallColumns: true,
        threeRows: true,
        items: OPTIONS.map(([id, name]) => check(id, t(`tableStyles.optionNames.${name}`))),
      },
      {
        id: 'tableStyles',
        label: t('ribbon.groups.tableStyles'),
        smallColumns: true,
        threeRows: true,
        items: [
          {
            ...control(
              'table.styles',
              t('ribbon.groups.tableStyles'),
              <StyleGallery
                load={o.loadStyles}
                version={version}
                current={f?.style}
                t={t}
                onPick={(id, keep) => run({ cmd: 'setTableStyleId', id, ...(keep && { keep }) })}
                onClear={() => run({ cmd: 'setTableStyleId' })}
              />,
            ),
            size: 'large',
          },
          drop('table.shading', t('docRibbon.table.shading'), 'slide.fill', [], {
            size: 'small',
            labelled: true,
            menuContent: (close) => <ShadingMenu c={c} o={o} close={close} />,
          }),
          drop(
            'table.borders',
            t('docRibbon.table.borders'),
            'doc.tableBorders',
            BORDERS.flatMap((group) =>
              group.map((which) => ({
                ...item(`table.border.${which}`, t(`slideTable.border.${which}`), null),
                icon: <BorderIcon which={which} />,
              })),
            ),
            { size: 'small', labelled: true },
          ),
          drop('table.effects', t('slideRibbon.shapeEffects'), 'slide.effects', [], {
            label: t('slideStyles.effects'),
            size: 'small',
            labelled: true,
            menuContent: (close) => <EffectsMenu c={c} close={close} />,
          }),
        ],
      },
      ...o.wordArt.map((g) => ({
        ...g,
        id: 'tableWordArt',
        smallColumns: true,
        items: [
          ...g.items,
          drop('table.textFill', t('slideObject.textFill'), 'format.fontColor', [], {
            size: 'small',
            labelled: true,
            menuContent: (close) => (
              <ShapeColorMenu
                load={c.palette ?? noPalette}
                none={t('slideFormat.noFill')}
                onPick={(color) => {
                  close();
                  run({ cmd: 'tableTextPaint', fill: color ? solid(color) : { kind: 'none' } });
                }}
              />
            ),
          }),
          drop('table.textOutline', t('slideObject.textOutline'), 'slide.outline', [], {
            size: 'small',
            labelled: true,
            menuContent: (close) => (
              <ShapeColorMenu
                load={c.palette ?? noPalette}
                none={t('slideRibbon.noOutline')}
                onPick={(color) => {
                  close();
                  run({
                    cmd: 'tableTextPaint',
                    line: { fill: color ? solid(color) : { kind: 'none' } },
                  });
                }}
              />
            ),
          }),
          drop('table.textEffects', t('shapeEffects.textEffects'), 'format.textEffects', [], {
            size: 'small',
            labelled: true,
            menuContent: (close) => <TextEffectsMenu c={c} of="cells" close={close} />,
          }),
        ],
        launcher: {
          id: 'format.textPane',
          label: t('commands.format.textPane'),
          onSelect: () => c.exec('format.textPane'),
        },
      })),
      {
        id: 'tableDrawBorders',
        label: t('slideTable.drawBorders'),
        items: [
          {
            ...control('table.pen', t('tableBorders.pen'), <PenControls c={c} tools={o.tools} />),
            size: 'large',
          },
          big('table.draw', t('docRibbon.table.drawTable'), 'doc.drawTable'),
          big('table.eraser', t('docRibbon.table.eraser'), 'doc.tableEraser'),
        ],
      },
    ],
  };
}

/** A cell field with the drawn borders thick and the others dotted. */
function BorderIcon({ which }: { which: SlideTableBorder }) {
  const on = (...w: SlideTableBorder[]) => w.includes(which) || which === 'all';
  const lines: [string, boolean][] = [
    ['M2 2h12', on('outside', 'top')],
    ['M2 14h12', on('outside', 'bottom')],
    ['M2 2v12', on('outside', 'left')],
    ['M14 2v12', on('outside', 'right')],
    ['M2 8h12', on('inside', 'insideH')],
    ['M8 2v12', on('inside', 'insideV')],
    ...(which === 'diagDown' ? [['M2 2l12 12', true] as [string, boolean]] : []),
    ...(which === 'diagUp' ? [['M2 14L14 2', true] as [string, boolean]] : []),
  ];
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      {lines.map(([d, thick]) => (
        <path
          key={d}
          d={d}
          stroke="currentColor"
          strokeWidth={thick ? 1.5 : 1}
          strokeDasharray={thick ? undefined : '1 1.4'}
          opacity={thick ? 1 : 0.55}
        />
      ))}
    </svg>
  );
}

// ---------------------------------------------------------------------------- Table Layout

/** Height and width in two rows, each with its icon. */
function SizeFields({
  t,
  id,
  language,
  height,
  width,
  names,
  onChange,
}: {
  t: T;
  id: string;
  language: string;
  height: number | undefined;
  width: number | undefined;
  names: [height: string, width: string];
  onChange: (side: 'height' | 'width', points: number) => void;
}) {
  const u = lengthUnit(language);
  const box = (side: 'height' | 'width', value: number | undefined, label: string) => (
    <div className={styles.size} title={t(label)}>
      <Icon name={side === 'height' ? 'doc.rowHeight' : 'doc.colWidth'} size={16} />
      <NumberField
        id={`${id}-${side}`}
        label={t(label)}
        value={value === undefined ? null : roundTo(value / u.per)}
        unit={u.label}
        min={0}
        max={roundTo(4000 / u.per)}
        step={u.step}
        onChange={(v) => onChange(side, v * u.per)}
      />
    </div>
  );
  return (
    <div className={styles.sizes}>
      {box('height', height, names[0])}
      {box('width', width, names[1])}
    </div>
  );
}

/** The six text places: along the line above, in the height of the cell below. */
function CellAlign({ c }: { c: RibbonContext }) {
  const { t, exec, edit } = c;
  const buttons = [
    ...ALIGNS.map(([id, name, x]) => ({
      cmd: `format.align${name}`,
      name: `slideTable.align${name}`,
      on: edit?.format.align === id,
      d: `M3 5h14M${x} 9h9M3 13h14`,
      box: false,
    })),
    ...ANCHORS.map(([id, name]) => ({
      cmd: `table.anchor${name}`,
      name: `slideTable.align${name}`,
      on: edit?.tableFormat?.anchor === id,
      d: `M3 ${{ t: 5, ctr: 8, b: 11 }[id]}h14m-11 3h8`,
      box: true,
    })),
  ];
  return (
    <div className={styles.aligns} role="group" aria-label={t('docRibbon.table.alignment')}>
      {buttons.map((b) => (
        <button
          key={b.cmd}
          type="button"
          aria-label={t(b.name)}
          title={t(b.name)}
          aria-pressed={b.on}
          data-command={b.cmd}
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => exec(b.cmd)}
        >
          <svg width="20" height="18" viewBox="0 0 20 18" fill="none" aria-hidden="true">
            {b.box && <path d="M1.5 1.5h17v15h-17z" stroke="var(--bo-ic-ink)" />}
            <path d={b.d} stroke="var(--bo-ic-blue)" strokeWidth="1.4" />
          </svg>
        </button>
      ))}
    </div>
  );
}

export function tableLayoutTab(c: RibbonContext, o: TableTabOptions): RibbonTab {
  const { t, item, run, edit } = c;
  const { named, drop, control, check } = kit(c);
  const f = edit?.tableFormat;
  const at = (id: string, key: string) => item(id, t(key), null);
  const big = (id: string, key: string, iconName: string): RibbonItem => ({
    ...at(id, key),
    iconName,
  });
  const small = (id: string, key: string, iconName: string) => named(id, t(key), { iconName });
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
          drop('table.select', t('docRibbon.table.select'), 'doc.tableSelect', [
            at('table.select.table', 'docRibbon.table.part.table'),
            at('table.select.column', 'docRibbon.table.part.column'),
            at('table.select.row', 'docRibbon.table.part.row'),
          ]),
          small('table.gridlines', 'docRibbon.table.viewGridlines', 'doc.tableGrid'),
        ],
      },
      {
        id: 'tableRowsColumns',
        label: t('docRibbon.table.rowsColumns'),
        smallColumns: true,
        threeRows: true,
        items: [
          drop('table.delete', t('docRibbon.table.delete'), 'doc.tableDelete', [
            at('table.deleteCols', 'slideTable.deleteColumns'),
            at('table.deleteRows', 'slideTable.deleteRows'),
            at('table.deleteTable', 'slideTable.deleteTable'),
          ]),
          big('table.insertRowAbove', 'docRibbon.table.rowAbove', 'doc.rowAbove'),
          small('table.insertRowBelow', 'docRibbon.table.rowBelow', 'doc.rowBelow'),
          small('table.insertColLeft', 'docRibbon.table.columnLeft', 'doc.columnLeft'),
          small('table.insertColRight', 'docRibbon.table.columnRight', 'doc.columnRight'),
        ],
      },
      {
        id: 'tableMerge',
        label: t('slideEditor.groupMerge'),
        items: [
          big('table.merge', 'docRibbon.table.mergeCells', 'doc.mergeCells'),
          big('table.split', 'docRibbon.table.splitCells', 'doc.splitCells'),
        ],
      },
      {
        id: 'tableCellSize',
        label: t('docRibbon.table.cellSize'),
        smallColumns: true,
        threeRows: true,
        items: [
          {
            ...control(
              'table.cellSize',
              t('docRibbon.table.cellSize'),
              <SizeFields
                t={t}
                id="table-cell"
                language={o.language}
                height={f?.rowHeight}
                width={f?.colWidth}
                names={['slideTable.rowHeight', 'slideTable.colWidth']}
                onChange={(side, v) => run({ cmd: 'tableCellSize', [side]: v })}
              />,
            ),
            size: 'large',
          },
          small('table.distributeRows', 'slideTable.distributeRows', 'doc.distributeRows'),
          small('table.distributeCols', 'slideTable.distributeColumns', 'doc.distributeColumns'),
        ],
      },
      {
        id: 'tableAlignment',
        label: t('docRibbon.table.alignment'),
        items: [
          {
            ...control('table.alignment', t('docRibbon.table.alignment'), <CellAlign c={c} />),
            size: 'large',
          },
          drop(
            'table.textDirection',
            t('docRibbon.table.textDirection'),
            'slide.textDirection',
            VERTS.map((v) => at(`table.vert.${v}`, `slideTable.vert.${v}`)),
          ),
          drop('table.cellMargins', t('docRibbon.table.cellMargins'), 'doc.cellMargins', [
            ...MARGINS.map(([id]) => at(`table.margins.${id}`, `slideTable.margin.${id}`)),
            at('table.margins.custom', 'slideTable.margin.custom'),
          ]),
        ],
      },
      {
        id: 'tableSize',
        label: t('slideTable.tableSize'),
        smallColumns: true,
        threeRows: true,
        items: [
          {
            ...control(
              'table.size',
              t('slideTable.tableSize'),
              <SizeFields
                t={t}
                id="table-size"
                language={o.language}
                height={f?.height}
                width={f?.width}
                names={['slideFormat.h', 'slideFormat.w']}
                onChange={(side, v) => run({ cmd: 'tableSize', [side]: v })}
              />,
            ),
            size: 'large',
          },
          check('table.lockAspect', t('slideTable.lockAspect')),
        ],
      },
      arrangeGroup(c, 'tableArrange', false, true),
    ],
  };
}

// ---------------------------------------------------------------------------- Dialogs

function Buttons({ onOk, onClose }: { onOk: () => void; onClose: () => void }) {
  const { t } = useTranslation();
  return (
    <>
      <button
        type="button"
        className={dialog.dialogButton}
        data-testid="table-dialog-ok"
        onClick={onOk}
      >
        {t('slideFeel.ok')}
      </button>
      <button type="button" className={dialog.dialogButton} onClick={onClose}>
        {t('slideFeel.cancel')}
      </button>
    </>
  );
}

function SplitDialog({ run, onClose }: { run: (c: SlideCommand) => void; onClose: () => void }) {
  const { t } = useTranslation();
  const [cols, setCols] = useState(2);
  const [rows, setRows] = useState(1);
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && onClose()}
      title={t('docRibbon.table.splitCells')}
      testId="table-split"
      width={320}
      footer={
        <Buttons
          onClose={onClose}
          onOk={() => {
            onClose();
            run({ cmd: 'tableSplitCells', rows, cols });
          }}
        />
      }
    >
      <NumberField
        id="table-split-cols"
        label={t('slideR10.table.cols')}
        value={cols}
        min={1}
        max={30}
        onChange={(v) => setCols(Math.round(v))}
      />
      <NumberField
        id="table-split-rows"
        label={t('slideR10.table.rows')}
        value={rows}
        min={1}
        max={50}
        onChange={(v) => setRows(Math.round(v))}
      />
    </Dialog>
  );
}

const SIDES = ['left', 'top', 'right', 'bottom'] as const;

function CellTextDialog({
  table,
  run,
  onClose,
}: {
  table: SlideTableFormat | undefined;
  run: (c: SlideCommand) => void;
  onClose: () => void;
}) {
  const { t, i18n } = useTranslation();
  const u = lengthUnit(i18n.language);
  const [margins, setMargins] = useState(table?.margins ?? MARGINS[0]![1]);
  const [anchor, setAnchor] = useState(table?.anchor ?? 't');
  const [vert, setVert] = useState(table?.vert ?? 'horz');
  const select = (
    id: string,
    label: string,
    value: string,
    options: readonly (readonly [string, string])[],
    set: (v: string) => void,
  ) => (
    <label className={format.row}>
      <span>{label}</span>
      <select data-testid={id} value={value} onChange={(e) => set(e.target.value)}>
        {options.map(([v, text]) => (
          <option key={v} value={v}>
            {text}
          </option>
        ))}
      </select>
    </label>
  );
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && onClose()}
      title={t('slideTable.cellText')}
      testId="table-cell-text"
      width={360}
      footer={
        <Buttons
          onClose={onClose}
          onOk={() => {
            onClose();
            run({ cmd: 'tableCells', margins, anchor, vert: vert as SlideCellVert });
          }}
        />
      }
    >
      <fieldset className={styles.fields}>
        <legend>{t('slideTable.textLayout')}</legend>
        {select(
          'table-cell-anchor',
          t('slideTable.vertical'),
          anchor,
          ANCHORS.map(([v, name]) => [v, t(`slideTable.anchor${name}`)] as const),
          (v) => setAnchor(v as 't' | 'ctr' | 'b'),
        )}
        {select(
          'table-cell-vert',
          t('docRibbon.table.textDirection'),
          vert,
          VERTS.map((v) => [v, t(`slideTable.vert.${v}`)] as const),
          setVert,
        )}
      </fieldset>
      <fieldset className={styles.fields}>
        <legend>{t('slideTable.innerMargin')}</legend>
        {SIDES.map((side, i) => (
          <NumberField
            key={side}
            id={`table-margin-${side}`}
            label={t(`docRibbon.table.margin.${side}`)}
            value={roundTo((margins[i] ?? 0) / u.per)}
            unit={u.label}
            min={0}
            max={roundTo(1000 / u.per)}
            step={u.step / 2}
            onChange={(v) => {
              const next = [...margins] as typeof margins;
              next[i] = v * u.per;
              setMargins(next);
            }}
          />
        ))}
      </fieldset>
    </Dialog>
  );
}

/** The dialog of the table tabs that is open. */
export function TableDialogs({
  tools,
  table,
  run,
}: {
  tools: TableTools;
  table: SlideTableFormat | undefined;
  run: (c: SlideCommand) => void;
}) {
  const close = () => tools.setDialog(null);
  if (tools.dialog === 'split') return <SplitDialog run={run} onClose={close} />;
  if (tools.dialog === 'margins') return <CellTextDialog table={table} run={run} onClose={close} />;
  return null;
}
