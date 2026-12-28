/**
 * Table Design › Table Styles: the opened gallery. Our own designs in the colours of the document's
 * theme (`bo_edit::table_sets`), the simple looks, the table styles the document has, and the
 * commands Modify, New and Clear.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { EditCommand, EditResult, OrganizerStyle, TablePartSpec } from '@blueoffice/platform';
import { shade, type ThemeColors, type Translate } from '@blueoffice/ui';
import { useEffect, useRef, useState, useSyncExternalStore, type ReactNode } from 'react';
import { useThemeColors } from './DocColorPalette';
import editorStyles from './Editor.module.css';
import { cellCss, TableStyleDialog } from './TableStyleDialog';
import type { LookOptions } from './TableStyles';
import styles from './TableSets.module.css';

type Query = (cmd: EditCommand) => Promise<EditResult | null>;

export const SET_SLOTS = [
  'text1',
  'accent1',
  'accent2',
  'accent3',
  'accent4',
  'accent5',
  'accent6',
] as const;
/** `ST_ThemeColor` names (§17.18.97). */
type SetSlot = (typeof SET_SLOTS)[number];

/** Percent lighter (+) or darker (−) than the theme colour. */
type Lum = number;
interface Design {
  id: string;
  lines: 'none' | 'ends' | 'rows' | 'box' | 'all';
  line: Lum;
  body?: Lum;
  head?: Lum;
  side?: boolean;
  band?: Lum;
  /** Width of the line below the header, in eighths of a point. */
  rule: number;
}

/** As `DESIGNS` of `bo_edit::table_sets`. */
export const DESIGNS: Design[] = [
  { id: 'rules', lines: 'ends', line: 0, band: 80, rule: 8 },
  { id: 'ledger', lines: 'rows', line: 60, rule: 12 },
  { id: 'frame', lines: 'box', line: 0, head: 80, rule: 4 },
  { id: 'mesh', lines: 'all', line: 40, head: 60, band: 80, rule: 8 },
  { id: 'soft', lines: 'none', line: 0, head: 60, band: 80, rule: 12 },
  { id: 'banner', lines: 'rows', line: 40, head: 0, band: 80, rule: 0 },
  { id: 'block', lines: 'none', line: 0, body: 80, head: 0, side: true, band: 60, rule: 0 },
  { id: 'night', lines: 'none', line: 0, body: -25, head: -50, band: 0, rule: 0 },
];

const N = 5;

function colorOf(theme: ThemeColors, slot: SetSlot, lum: Lum): string {
  // The text colour has nothing darker (as `themed` of the engine).
  const l = slot === 'text1' && lum <= 0 ? (lum === 0 ? 35 : lum === -25 ? 25 : 5) : lum;
  return `#${shade(theme[slot === 'text1' ? 'tx1' : slot], l)}`;
}

/** A small table in design `d`. */
export function SetPreview({
  d,
  slot,
  theme,
  o,
}: {
  d: Design;
  slot: SetSlot;
  theme: ThemeColors;
  o: LookOptions;
}) {
  const line = `1px solid ${colorOf(theme, slot, d.line)}`;
  const rule = `${d.rule > 8 ? 2 : 1}px solid ${colorOf(theme, slot, 0)}`;
  const cells = [];
  for (let r = 0; r < N; r += 1) {
    for (let c = 0; c < N; c += 1) {
      const header = o.headerRow && r === 0;
      const total = o.totalRow && r === N - 1;
      const side = (o.firstColumn && c === 0) || (o.lastColumn && c === N - 1);
      const first = o.headerRow ? 1 : 0;
      const band =
        (o.bandedRows && r >= first && (r - first) % 2 === 0) ||
        (o.bandedColumns && (c - (o.firstColumn ? 1 : 0)) % 2 === 0);
      const fill =
        (header || total) && d.head !== undefined
          ? d.head
          : side && d.side
            ? d.head
            : band && d.band !== undefined
              ? d.band
              : d.body;
      const inner = d.lines === 'all' || d.lines === 'rows';
      const box = d.lines === 'all' || d.lines === 'box';
      cells.push(
        <span
          key={`${r}-${c}`}
          style={{
            background: fill === undefined ? undefined : colorOf(theme, slot, fill),
            color: fill !== undefined && fill <= 0 ? '#fff' : undefined,
            borderTop:
              total && d.rule ? rule : (r === 0 ? d.lines !== 'none' : inner) ? line : undefined,
            borderBottom:
              header && d.rule ? rule : r === N - 1 && d.lines !== 'none' ? line : undefined,
            borderLeft: (c === 0 ? box : d.lines === 'all') ? line : undefined,
            borderRight: c === N - 1 && box ? line : undefined,
          }}
        />,
      );
    }
  }
  return <span className={`${editorStyles.lookPreview} ${styles.preview}`}>{cells}</span>;
}

/** Preview of a themed preset (`banner-accent1`) for the strip on the ribbon. */
function StripPreview({ d, slot, o }: { d: Design; slot: SetSlot; o: LookOptions }) {
  const theme = useThemeColors();
  return theme ? <SetPreview d={d} slot={slot} theme={theme} o={o} /> : null;
}

/** Counts the changes of table styles: previews read before one are out of date. */
let styleChanges = 0;
const styleListeners = new Set<() => void>();
const onStyleChange = (f: () => void) => {
  styleListeners.add(f);
  return () => void styleListeners.delete(f);
};
export const tableStylesChanged = () => {
  styleChanges += 1;
  for (const f of styleListeners) f();
};

/** Preview of table style `id` of the document, from the formatting of its parts. */
export function OwnStylePreview({ id, query }: { id: string; query: Query }) {
  const [parts, setParts] = useState<TablePartSpec[] | null>(null);
  const changes = useSyncExternalStore(onStyleChange, () => styleChanges);
  const theme = useThemeColors();
  useEffect(() => {
    let live = true;
    void query({ cmd: 'tableStyleParts', id }).then(
      (r) => live && setParts(r?.styleMgr?.tableParts ?? []),
    );
    return () => {
      live = false;
    };
    // `query` is new at every render; the style is what counts.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [id, changes, theme]);
  return (
    <span className={`${editorStyles.lookPreview} ${styles.preview}`} data-own-style={id}>
      {Array.from({ length: N * N }, (_, i) => {
        const css = cellCss(parts ?? [], Math.floor(i / N), i % N);
        return <span key={i} style={{ ...css, padding: 0, fontSize: undefined }} />;
      })}
    </span>
  );
}

/** What the gallery marks: the look of the table, its other style as `style:<id>`, or nothing. */
export const markedLook = (style: string | undefined, look: string | undefined) =>
  style ? look || `style:${style}` : '';

/** Designs in the order of the strip: the grid with a head and bands first. */
const STRIP_DESIGNS = [...DESIGNS].sort(
  (a, b) => Number(b.id === 'mesh') - Number(a.id === 'mesh'),
);
const isAccent = (slot: SetSlot) => slot !== 'text1';

/**
 * The choices of the strip on the ribbon, six a row: one design a row in the accents of the theme,
 * then the plain looks and the designs in the text colour. A style of the file takes the first
 * place of the first row.
 */
export function stripLooks<C extends { id: string }>(
  t: Translate,
  o: LookOptions,
  own: C[],
  looks: C[],
) {
  const themed = (accents: boolean) =>
    STRIP_DESIGNS.flatMap((d) =>
      SET_SLOTS.filter((slot) => isAccent(slot) === accents).map((slot) => ({
        id: `${d.id}-${slot}`,
        label: setName(t, d, slot),
        preview: <StripPreview d={d} slot={slot} o={o} />,
      })),
    );
  return [...own, ...themed(true), ...looks, ...themed(false)];
}

const setName = (t: Translate, d: Design, slot: SetSlot) =>
  t('tableStyles.setName', {
    design: t(`tableStyles.designs.${d.id}`),
    color: t(`tableStyles.colors.${slot}`),
  });

function Entry({
  id,
  label,
  current,
  onPick,
  children,
}: {
  id: string;
  label: string;
  current: boolean;
  onPick: () => void;
  children: ReactNode;
}) {
  const ref = useRef<HTMLButtonElement>(null);
  // The opened gallery shows the style of the table.
  useEffect(() => {
    if (current) ref.current?.scrollIntoView?.({ block: 'nearest' });
  }, [current]);
  return (
    <button
      ref={ref}
      type="button"
      role="menuitemradio"
      aria-checked={current}
      data-table-look={id}
      aria-label={label}
      title={label}
      onMouseDown={(e) => e.preventDefault()}
      onClick={onPick}
    >
      {children}
    </button>
  );
}

export function TableStyleGallery({
  basic,
  current,
  style,
  options,
  query,
  onPick,
  onDialog,
}: {
  /** The simple looks. */
  basic: { id: string; label: string; preview: ReactNode }[];
  /** The entry to mark ({@link markedLook}). */
  current: string;
  /** The table's style, if it has one. */
  style?: string;
  options: LookOptions;
  query: Query;
  onPick: (preset: string) => void;
  onDialog: (which: 'modify' | 'new') => void;
}) {
  const { t } = useTranslation();
  const theme = useThemeColors();
  const [own, setOwn] = useState<OrganizerStyle[]>([]);
  useEffect(() => {
    let live = true;
    void query({ cmd: 'styleInspector' }).then((r) => {
      if (!live) return;
      setOwn(
        (r?.styleMgr?.others ?? []).filter(
          (s) => s.type === 'table' && s.id !== 'TableNormal' && !/^Bluestar[A-Z]/.test(s.id),
        ),
      );
    });
    return () => {
      live = false;
    };
    // Read when the gallery opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const command = (id: string, text: string, enabled: boolean, run: () => void) => (
    <button
      type="button"
      role="menuitem"
      data-testid={id}
      disabled={!enabled}
      onMouseDown={(e) => e.preventDefault()}
      onClick={run}
    >
      {text}
    </button>
  );
  return (
    <div className={styles.gallery} role="menu" aria-label={t('tableStyles.label')}>
      <div className={styles.scroll}>
        {own.length > 0 && (
          <div role="group" aria-label={t('tableStyles.groups.own')}>
            <h3>{t('tableStyles.groups.own')}</h3>
            <div className={styles.grid}>
              {own.map((s) => (
                <Entry
                  key={s.id}
                  id={`style:${s.id}`}
                  label={s.name}
                  current={current === `style:${s.id}`}
                  onPick={() => onPick(`style:${s.id}`)}
                >
                  <OwnStylePreview id={s.id} query={query} />
                </Entry>
              ))}
            </div>
          </div>
        )}
        <div role="group" aria-label={t('tableStyles.groups.basic')}>
          <h3>{t('tableStyles.groups.basic')}</h3>
          <div className={styles.grid}>
            {basic.map((l) => (
              <Entry
                key={l.id}
                id={l.id}
                label={l.label}
                current={current === l.id}
                onPick={() => onPick(l.id)}
              >
                {l.preview}
              </Entry>
            ))}
          </div>
        </div>
        {theme && (
          <div role="group" aria-label={t('tableStyles.groups.theme')}>
            <h3>{t('tableStyles.groups.theme')}</h3>
            <div className={styles.grid}>
              {DESIGNS.flatMap((d) =>
                SET_SLOTS.map((slot) => (
                  <Entry
                    key={`${d.id}-${slot}`}
                    id={`${d.id}-${slot}`}
                    label={setName(t, d, slot)}
                    current={current === `${d.id}-${slot}`}
                    onPick={() => onPick(`${d.id}-${slot}`)}
                  >
                    <SetPreview d={d} slot={slot} theme={theme} o={options} />
                  </Entry>
                )),
              )}
            </div>
          </div>
        )}
      </div>
      <div className={editorStyles.menu}>
        {command('table-style-modify', t('tableStyles.modify'), !!style, () => onDialog('modify'))}
        {command('table-style-clear', t('tableStyles.clear'), true, () => onPick('clear'))}
        {command('table-style-new', t('tableStyles.new'), true, () => onDialog('new'))}
      </div>
    </div>
  );
}

/** Modify Table Style and New Table Style; starts from style `from`. */
export function TableStyleHost({
  which,
  from,
  query,
  run,
  onClose,
}: {
  which: 'modify' | 'new';
  from?: string;
  query: Query;
  run: Query;
  onClose: () => void;
}) {
  const [parts, setParts] = useState<TablePartSpec[] | null>(null);
  const [name, setName] = useState('');
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    void Promise.all([
      query({ cmd: 'tableStyleParts', id: from ?? 'TableNormal' }),
      query({ cmd: 'styleInspector' }),
    ]).then(([p, s]) => {
      if (!live) return;
      setName(s?.styleMgr?.others?.find((o) => o.id === from)?.name ?? '');
      setParts(p?.styleMgr?.tableParts ?? emptyParts());
    });
    return () => {
      live = false;
    };
    // Read once, when the dialog opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  if (!parts) return null;
  return (
    <TableStyleDialog
      name={name}
      naming={which === 'new'}
      initial={parts}
      error={error}
      onCancel={onClose}
      onOk={(changed, newName) => {
        if (which === 'modify' && (!changed.length || !from)) return onClose();
        const cmd: EditCommand =
          which === 'new'
            ? { cmd: 'tableStyleNew', name: newName, from, parts: changed }
            : { cmd: 'tableStyleModify', id: from!, parts: changed };
        void run(cmd).then((r) => {
          if (r?.error) return setError(r.error);
          tableStylesChanged();
          onClose();
        });
      }}
    />
  );
}

/** Parts of a style that sets nothing (a document without table styles). */
function emptyParts(): TablePartSpec[] {
  return (
    [
      'wholeTable',
      'firstRow',
      'lastRow',
      'firstCol',
      'lastCol',
      'band1Vert',
      'band2Vert',
      'band1Horz',
      'band2Horz',
      'neCell',
      'nwCell',
      'seCell',
      'swCell',
    ] as const
  ).map((part) => ({
    part,
    font: null,
    size: null,
    bold: null,
    italic: null,
    color: null,
    fill: null,
    lines: null,
    border: null,
    vAlign: null,
  }));
}
