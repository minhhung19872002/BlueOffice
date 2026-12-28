/**
 * The Equation tab of BlueDoc (CORE-MATH-011), with the groups of the desktop word processor:
 * Tools, Conversions, Symbols and Structures. The structures come from the engine, drawn as the
 * document shows them; picking one puts it at the caret of the equation.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { EditResult, MathSection } from '@blueoffice/platform';
import { Popover, symbolEntry, type RibbonItem, type RibbonTab } from '@blueoffice/ui';
import { ChevronDown } from 'lucide-react';
import { useEffect, useState } from 'react';
import { equationSelected } from './controller';
import { kit, type DocRibbonContext } from './docRibbonTabs';
import { SYMBOL_SETS } from './equationSymbols';
import styles from './EquationTab.module.css';
import { EquationMenuPanel, EquationPicture } from './InsertMenus';

/** Asks the engine for a gallery. */
type LoadGallery = (gallery: string) => Promise<MathSection[] | null>;

/** Pixels per point of the structures in a gallery. */
const SCALE = 1.6;
/** Symbols of the strip in the ribbon. */
const STRIP = 20;

/** The galleries: ribbon name, large or small, columns of their panels. */
const GALLERIES = [
  ['fraction', true, 4],
  ['script', true, 4],
  ['radical', true, 4],
  ['integral', true, 3],
  ['largeOperator', true, 5],
  ['bracket', false, 4],
  ['function', false, 3],
  ['accent', false, 4],
  ['limitLog', false, 3],
  ['operator', false, 4],
  ['matrix', false, 4],
] as const;

/** Galleries already asked for (they do not depend on the document). */
const loaded = new Map<string, MathSection[]>();

/** Content of a structure menu: titled sections of drawn structures. */
export function StructurePanel({
  gallery,
  columns,
  query,
  pick,
  close,
}: {
  gallery: string;
  columns: number;
  query: LoadGallery;
  pick: (id: string) => void;
  close: () => void;
}) {
  const { t } = useTranslation();
  const [sections, setSections] = useState<MathSection[]>(() => loaded.get(gallery) ?? []);
  useEffect(() => {
    if (loaded.has(gallery)) return;
    let live = true;
    void query(gallery).then((r) => {
      if (!r) return;
      loaded.set(gallery, r);
      if (live) setSections(r);
    });
    return () => {
      live = false;
    };
  }, [gallery, query]);
  return (
    <div
      role="menu"
      aria-label={t(`equation.galleries.${gallery}`)}
      className={styles.panel}
      data-testid={`structures-${gallery}`}
    >
      {sections.map((s) => (
        <div key={s.id} role="group" aria-label={t(`equation.sections.${s.id}`)}>
          <div className={styles.heading} aria-hidden="true">
            {t(`equation.sections.${s.id}`)}
          </div>
          <div
            className={styles.tiles}
            style={{ gridTemplateColumns: `repeat(${columns}, minmax(64px, 1fr))` }}
          >
            {s.items.map((i) => {
              const name = t(`equation.structures.${i.name}`, { what: i.what });
              return (
                <button
                  key={i.id}
                  type="button"
                  role="menuitem"
                  className={styles.tile}
                  data-structure={i.id}
                  aria-label={name}
                  title={name}
                  // A formula wider than a tile takes the room of several.
                  style={{
                    gridColumn: `span ${Math.min(columns, Math.max(1, Math.ceil(((i.picture?.w ?? 0) * SCALE + 16) / 72)))}`,
                  }}
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => {
                    close();
                    pick(i.id);
                  }}
                >
                  <EquationPicture picture={i.picture} linear={i.what} scale={SCALE} />
                </button>
              );
            })}
          </div>
        </div>
      ))}
    </div>
  );
}

function SymbolButton({
  char,
  role,
  disabled,
  onPick,
}: {
  char: string;
  role?: 'menuitem';
  disabled?: boolean;
  onPick: (char: string) => void;
}) {
  const name = symbolEntry(char.codePointAt(0) ?? 0)?.name ?? char;
  return (
    <button
      type="button"
      role={role}
      className={styles.symbol}
      data-symbol={char}
      aria-label={name}
      title={name}
      aria-disabled={disabled}
      onMouseDown={(e) => e.preventDefault()}
      onClick={() => {
        if (!disabled) onPick(char);
      }}
    >
      {char}
    </button>
  );
}

/** The symbols in the ribbon: two rows of the chosen set; the arrow opens all sets. */
export function EquationSymbols({
  onInsert,
  disabled,
  compact,
}: {
  onInsert: (char: string) => void;
  disabled: boolean;
  /** Only the drop-down (the one-row ribbon). */
  compact?: boolean;
}) {
  const { t } = useTranslation();
  const [set, setSet] = useState('basicMath');
  const label = t('equation.symbols');
  const symbols = SYMBOL_SETS[set] ?? [];
  const more = (
    <Popover
      label={label}
      disabled={disabled}
      testId="equation-symbols"
      menuId="equation.symbols"
      className={compact ? undefined : styles.more}
      trigger={
        <>
          {compact && <span>{label}</span>}
          <ChevronDown size={compact ? 12 : 14} />
        </>
      }
    >
      {(close) => (
        <div className={styles.symbolPanel}>
          <select
            className={styles.set}
            aria-label={t('equation.symbolSet')}
            data-testid="equation-symbol-set"
            value={set}
            onChange={(e) => setSet(e.target.value)}
          >
            {Object.keys(SYMBOL_SETS).map((id) => (
              <option key={id} value={id}>
                {t(`equation.symbolSets.${id}`)}
              </option>
            ))}
          </select>
          <div role="menu" aria-label={label} className={styles.symbolGrid}>
            {symbols.map((s) => (
              <SymbolButton
                key={s}
                char={s}
                role="menuitem"
                onPick={(c) => {
                  close();
                  onInsert(c);
                }}
              />
            ))}
          </div>
        </div>
      )}
    </Popover>
  );
  if (compact) return more;
  return (
    <div className={styles.strip} role="group" aria-label={label} data-testid="equation-strip">
      <div className={styles.stripGrid}>
        {symbols.slice(0, STRIP).map((s) => (
          <SymbolButton key={s} char={s} disabled={disabled} onPick={onInsert} />
        ))}
      </div>
      {more}
    </div>
  );
}

/** The Symbols and Structures groups of an Equation tab, for every editor. */
export function equationInsertGroups({
  t,
  disabled,
  insert,
  query,
  pick,
}: {
  t: (key: string) => string;
  disabled: boolean;
  insert: (text: string) => void;
  query: LoadGallery;
  pick: (id: string) => void;
}): RibbonTab['groups'] {
  return [
    {
      id: 'equationSymbols',
      label: t('equation.symbols'),
      items: [
        {
          id: 'equation.symbols',
          label: t('equation.symbols'),
          size: 'large',
          onSelect: () => {},
          render: <EquationSymbols onInsert={insert} disabled={disabled} />,
          simplifiedRender: <EquationSymbols onInsert={insert} disabled={disabled} compact />,
        },
      ],
    },
    {
      id: 'equationStructures',
      label: t('equation.groups.structures'),
      smallColumns: true,
      items: GALLERIES.map(([id, large, columns]) => ({
        id: `equation.${id}`,
        label: t(`equation.galleries.${id}`),
        iconName: `eq.${id}`,
        menu: [],
        menuOnly: true,
        compactMenu: true,
        size: large ? ('large' as const) : ('small' as const),
        ...(large ? {} : { labelled: true }),
        enabled: !disabled,
        onSelect: () => {},
        menuContent: (close: () => void) => (
          <StructurePanel gallery={id} columns={columns} query={query} pick={pick} close={close} />
        ),
      })),
    },
  ];
}

/** An equation is being edited or selected as a whole. */
export const canSaveEquation = (r: EditResult | null | undefined): boolean =>
  !!r?.math || equationSelected(r);

/** The Equation tab. */
export function equationTab(c: DocRibbonContext): RibbonTab {
  const { t, state, exec, query, runFocus } = c;
  const { named, drop, entry } = kit(c);
  const math = state.edit?.math;
  const latex = !!state.edit?.equation?.latex;
  const insert = (text: string) =>
    void runFocus(math ? { cmd: 'mathInsert', text } : { cmd: 'insertText', text });
  const radio = (item: RibbonItem, checked: boolean): RibbonItem => ({ ...item, checked });
  return {
    id: 'equationTools',
    context: 'equation',
    label: t('ribbon.objectTabs.equation'),
    groups: [
      {
        id: 'equationEdit',
        label: t('equation.groups.tools'),
        items: [
          drop('equation.menu', 'commands.insert.equation', 'insert.equation', [], {
            menuContent: (close) => (
              <EquationMenuPanel
                load={async () => (await query({ cmd: 'equationTemplates' }))?.templates ?? []}
                onPick={(e) =>
                  void runFocus({
                    cmd: 'insertEquation',
                    text: e.linear,
                    latex: false,
                    display: false,
                    replace: false,
                  })
                }
                onNew={() => exec('insert.equation')}
                query={query}
                onBlock={(key) => void runFocus({ cmd: 'insertBuildingBlock', key })}
                extra={[
                  {
                    id: 'equation.editInPlace',
                    label: t('commands.equation.editInPlace'),
                    enabled: !math,
                    run: () => exec('equation.editInPlace'),
                  },
                  {
                    id: 'equation.dialog',
                    label: t('commands.equation.dialog'),
                    enabled: true,
                    run: () => exec('equation.dialog'),
                  },
                  {
                    id: 'equation.save',
                    label: t('commands.equation.save'),
                    enabled: canSaveEquation(state.edit),
                    run: () => exec('equation.save'),
                  },
                ]}
                close={close}
              />
            ),
          }),
        ],
      },
      {
        id: 'equationConvert',
        label: t('equation.groups.conversions'),
        launcher: {
          id: 'equation.options',
          label: t('equation.optionsDialog.title'),
          onSelect: () => exec('equation.options'),
          enabled: !!state.doc,
        },
        smallColumns: true,
        items: [
          radio(named('equation.unicode', 'commands.equation.unicode', 'eq.unicode'), !latex),
          radio(named('equation.latex', 'commands.equation.latex', 'eq.latex'), latex),
          radio(named('equation.text', 'commands.equation.text', 'eq.text'), !!math?.text),
          drop('equation.convert', 'ribbon.objectTabs.groupConvert', 'eq.convert', [
            entry('equation.professional', 'equation.convert.professional'),
            entry('equation.linear', 'equation.convert.linear'),
            entry('equation.professionalAll', 'equation.convert.professionalAll'),
            entry('equation.linearAll', 'equation.convert.linearAll'),
          ]),
        ],
      },
      ...equationInsertGroups({
        t,
        disabled: !state.doc,
        insert,
        query: async (gallery) =>
          (await query({ cmd: 'mathStructures', gallery }))?.structures ?? null,
        pick: (id) => void runFocus({ cmd: 'mathStructure', id }),
      }),
    ],
  };
}
