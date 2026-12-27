import { useTranslation } from '@blueoffice/i18n';
import type {
  EditCommand,
  EditResult,
  ListLevelSpec,
  ListNumbering,
  ListNumFormat,
} from '@blueoffice/platform';
import { Dialog, Icon, Popover } from '@blueoffice/ui';
import { ChevronDown } from 'lucide-react';
import { useState, type ReactNode } from 'react';
import styles from './Editor.module.css';

type Run = (cmd: EditCommand) => Promise<EditResult | null>;

/** Level number formats offered (ECMA-376 Part 1, §17.18.59 ST_NumberFormat subset). */
export const LIST_FORMATS: ListNumFormat[] = [
  'decimal',
  'decimalZero',
  'lowerLetter',
  'upperLetter',
  'lowerRoman',
  'upperRoman',
  'bullet',
  'none',
];

/** Default level `i` (0-based) of a new list: `1.`, `1.1.`, … (mirrors `bo_edit::lists::default_level`). */
export function defaultLevel(i: number): ListLevelSpec {
  let text = '';
  for (let k = 1; k <= i + 1; k++) text += `%${k}.`;
  return { format: 'decimal', text, start: 1, indent: 720 * (i + 1), hanging: 360 + 144 * i };
}

/** The nine default levels. */
export function defaultLevels(): ListLevelSpec[] {
  return Array.from({ length: 9 }, (_, i) => defaultLevel(i));
}

function letters(n: number): string {
  if (n <= 0) return String(n);
  const c = String.fromCharCode(65 + ((n - 1) % 26));
  return c.repeat(Math.floor((n - 1) / 26) + 1);
}

function roman(n: number): string {
  if (n < 1 || n >= 4000) return String(n);
  const table: [number, string][] = [
    [1000, 'M'],
    [900, 'CM'],
    [500, 'D'],
    [400, 'CD'],
    [100, 'C'],
    [90, 'XC'],
    [50, 'L'],
    [40, 'XL'],
    [10, 'X'],
    [9, 'IX'],
    [5, 'V'],
    [4, 'IV'],
    [1, 'I'],
  ];
  let s = '';
  let v = n;
  for (const [k, r] of table) {
    while (v >= k) {
      s += r;
      v -= k;
    }
  }
  return s;
}

/** A number in a list format (same rules as `bo_model::format_number`). */
export function formatNumber(n: number, f: ListNumFormat): string {
  switch (f) {
    case 'decimalZero':
      return n < 10 && n >= 0 ? `0${n}` : String(n);
    case 'lowerLetter':
      return letters(n).toLowerCase();
    case 'upperLetter':
      return letters(n);
    case 'lowerRoman':
      return roman(n).toLowerCase();
    case 'upperRoman':
      return roman(n);
    case 'bullet':
    case 'none':
      return '';
    default:
      return String(n);
  }
}

/** Label of level `ilvl` when each level `k` stands at `counts[k]` (default: its start). */
export function levelLabel(levels: ListLevelSpec[], ilvl: number, counts: number[] = []): string {
  const lv = levels[ilvl];
  if (!lv) return '';
  // §17.9.11 lvlText: %1…%9 are replaced by the levels' current numbers.
  return lv.text.replace(/%([1-9])/g, (_, d: string) => {
    const k = Number(d) - 1;
    const l = levels[k];
    if (!l) return '';
    // §17.9.4 isLgl: every number of a legal-style level as a decimal.
    const legal = lv.legal && l.format !== 'bullet' && l.format !== 'none';
    return formatNumber(counts[k] ?? l.start, legal ? 'decimal' : l.format);
  });
}

const HEADINGS = Array.from({ length: 9 }, (_, i) => `Heading${i + 1}`);

/** Define a new multilevel list: per level format, text, start, indents and linked style. */
export function DefineListDialog({
  onApply,
  onClose,
  initial,
  initialLevel = 0,
  canChange = false,
  askName = false,
  fixed = false,
  title,
  error,
}: {
  onApply: (
    levels: ListLevelSpec[],
    apply: boolean,
    how: { change: boolean; name: string },
  ) => void;
  onClose: () => void;
  /** Levels to start from (the list at the caret, a list style). */
  initial?: ListLevelSpec[] | undefined;
  initialLevel?: number;
  /** The list at the caret can be changed instead of a new one made. */
  canChange?: boolean;
  /** Ask for the name of a new list style. */
  askName?: boolean;
  /** An existing list style: nothing to apply it to. */
  fixed?: boolean;
  title?: string | undefined;
  error?: string | null;
}) {
  const { t } = useTranslation();
  const [levels, setLevels] = useState<ListLevelSpec[]>(() => initial ?? defaultLevels());
  const [sel, setSel] = useState(initialLevel);
  const [change, setChange] = useState(canChange);
  const [name, setName] = useState('');
  const [apply, setApply] = useState(true);
  const lv = levels[sel] ?? defaultLevel(sel);
  const patch = (p: Partial<ListLevelSpec>) =>
    setLevels((ls) => ls.map((l, i) => (i === sel ? { ...l, ...p } : l)));
  const replace = (next: ListLevelSpec) =>
    setLevels((ls) => ls.map((l, i) => (i === sel ? next : l)));
  const pt = (tw: number) => Math.round(tw / 2) / 10;
  const num = (v: string, min: number, max: number) => {
    const n = Math.round(Number(v));
    return Number.isFinite(n) ? Math.min(max, Math.max(min, n)) : min;
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={title ?? t('listDialog.title')}
      testId="define-list-dialog"
      footer={
        <>
          <button type="button" className={styles.dialogButton} onClick={onClose}>
            {t('security.cancel')}
          </button>
          <button
            type="button"
            className={styles.dialogPrimary}
            data-testid="define-list-ok"
            disabled={askName && !name.trim()}
            onClick={() =>
              onApply(
                levels.map((l) => (l.style ? l : { ...l, style: null })),
                apply,
                { change, name: name.trim() },
              )
            }
          >
            {t('listDialog.ok')}
          </button>
        </>
      }
    >
      {askName && (
        <label className={styles.field}>
          <span>{t('docStyles.dialog.name')}</span>
          <input
            data-testid="list-style-name"
            value={name}
            maxLength={253}
            onChange={(e) => setName(e.target.value)}
          />
        </label>
      )}
      {error && (
        <div className={styles.hint} role="alert" data-testid="define-list-error">
          {error}
        </div>
      )}
      {canChange && (
        <div className={styles.menuRow} role="radiogroup" aria-label={t('listDialog.target')}>
          {([true, false] as const).map((v) => (
            <label key={String(v)} className={styles.field}>
              <input
                type="radio"
                name="list-target"
                data-testid={v ? 'list-target-this' : 'list-target-new'}
                checked={change === v}
                onChange={() => setChange(v)}
              />
              {t(v ? 'listDialog.changeThis' : 'listDialog.makeNew')}
            </label>
          ))}
        </div>
      )}
      <div className={styles.menuRow} role="radiogroup" aria-label={t('listDialog.level')}>
        {levels.map((_, i) => (
          <button
            key={i}
            type="button"
            role="radio"
            aria-checked={i === sel}
            className={i === sel ? styles.dialogPrimary : styles.dialogButton}
            data-testid={`list-level-${i + 1}`}
            onClick={() => setSel(i)}
          >
            {i + 1}
          </button>
        ))}
      </div>
      <div className={styles.formGrid}>
        <label className={styles.field}>
          <span>{t('listDialog.format')}</span>
          <select
            data-testid="list-format"
            value={lv.format}
            onChange={(e) => {
              const format = e.target.value as ListNumFormat;
              patch(format === 'bullet' ? { format, text: '•' } : { format });
            }}
          >
            {!LIST_FORMATS.includes(lv.format) && <option value={lv.format}>{lv.format}</option>}
            {LIST_FORMATS.map((f) => (
              <option key={f} value={f}>
                {t(`listDialog.formats.${f}`)}
              </option>
            ))}
          </select>
        </label>
        <label className={styles.field}>
          <span>{t('listDialog.text')}</span>
          <input
            data-testid="list-text"
            value={lv.text}
            maxLength={255}
            onChange={(e) => patch({ text: e.target.value })}
          />
        </label>
        <label className={styles.field}>
          <span>{t('listDialog.start')}</span>
          <input
            type="number"
            min={0}
            max={32767}
            data-testid="list-start"
            value={lv.start}
            onChange={(e) => patch({ start: num(e.target.value, 0, 32767) })}
          />
        </label>
        <label className={styles.field}>
          <span>{t('listDialog.style')}</span>
          <select
            data-testid="list-style"
            value={lv.style ?? ''}
            onChange={(e) => patch({ style: e.target.value || null })}
          >
            <option value="">{t('listDialog.noStyle')}</option>
            {lv.style && !HEADINGS.includes(lv.style) && (
              <option value={lv.style}>{lv.style}</option>
            )}
            {HEADINGS.map((h, i) => (
              <option key={h} value={h}>
                {t('listDialog.heading', { n: i + 1 })}
              </option>
            ))}
          </select>
        </label>
        {sel > 0 && (
          <label className={styles.field}>
            <span>{t('listDialog.restartAfter')}</span>
            {/* §17.9.10 lvlRestart: one-based level, 0 = never, absent = the level above. */}
            <select
              data-testid="list-restart"
              value={lv.restart == null ? '' : String(lv.restart)}
              onChange={(e) =>
                patch({ restart: e.target.value === '' ? null : Number(e.target.value) })
              }
            >
              <option value="">{t('listDialog.restartDefault')}</option>
              {Array.from({ length: sel }, (_, k) => (
                <option key={k} value={String(k + 1)}>
                  {t('listDialog.levelSample', { n: k + 1 })}
                </option>
              ))}
              <option value="0">{t('listDialog.restartNever')}</option>
            </select>
          </label>
        )}
        <label className={styles.field}>
          <span>{t('listDialog.align')}</span>
          {/* §17.9.7 lvlJc. */}
          <select
            data-testid="list-align"
            value={lv.align ?? 'left'}
            onChange={(e) => {
              const rest = { ...lv };
              delete rest.align;
              const v = e.target.value;
              replace(v === 'center' || v === 'right' ? { ...rest, align: v } : rest);
            }}
          >
            {(['left', 'center', 'right'] as const).map((a) => (
              <option key={a} value={a}>
                {t(`listDialog.aligns.${a}`)}
              </option>
            ))}
          </select>
        </label>
        <label className={styles.field}>
          <span>{t('listDialog.follow')}</span>
          {/* §17.9.28 suff. */}
          <select
            data-testid="list-suffix"
            value={lv.suffix ?? 'tab'}
            onChange={(e) => {
              const rest = { ...lv };
              delete rest.suffix;
              const v = e.target.value;
              replace(v === 'space' || v === 'nothing' ? { ...rest, suffix: v } : rest);
            }}
          >
            {(['tab', 'space', 'nothing'] as const).map((a) => (
              <option key={a} value={a}>
                {t(`listDialog.follows.${a}`)}
              </option>
            ))}
          </select>
        </label>
        <label className={styles.field}>
          <span>{t('listDialog.font')}</span>
          <input
            data-testid="list-font"
            value={lv.font ?? ''}
            placeholder={t('listDialog.fontOfText')}
            onChange={(e) => {
              const rest = { ...lv };
              delete rest.font;
              replace(e.target.value ? { ...rest, font: e.target.value } : rest);
            }}
          />
        </label>
        <label className={styles.field}>
          {/* §17.9.4 isLgl. */}
          <input
            type="checkbox"
            data-testid="list-legal"
            checked={!!lv.legal}
            onChange={(e) => patch({ legal: e.target.checked })}
          />
          {t('listDialog.legal')}
        </label>
        <label className={styles.field}>
          <span>{t('listDialog.indent')}</span>
          <input
            type="number"
            min={0}
            step={0.5}
            data-testid="list-indent"
            value={pt(lv.indent)}
            onChange={(e) => {
              const indent = num(String(Number(e.target.value) * 20), 0, 31680);
              patch({ indent, hanging: Math.min(lv.hanging, indent) });
            }}
          />
          <span className={styles.unit}>pt</span>
        </label>
        <label className={styles.field}>
          <span>{t('listDialog.hanging')}</span>
          <input
            type="number"
            min={0}
            step={0.5}
            data-testid="list-hanging"
            value={pt(lv.hanging)}
            onChange={(e) =>
              patch({ hanging: num(String(Number(e.target.value) * 20), 0, lv.indent) })
            }
          />
          <span className={styles.unit}>pt</span>
        </label>
        <div className={styles.hint}>{t('listDialog.textHint')}</div>
      </div>
      <div className={styles.menuRow}>
        <button
          type="button"
          className={styles.dialogButton}
          data-testid="list-link-headings"
          onClick={() => setLevels((ls) => ls.map((l, i) => ({ ...l, style: HEADINGS[i] })))}
        >
          {t('listDialog.linkHeadings')}
        </button>
        {!change && !fixed && (
          <label className={styles.field}>
            <input
              type="checkbox"
              data-testid="list-apply"
              checked={apply}
              onChange={(e) => setApply(e.target.checked)}
            />
            {t('listDialog.apply')}
          </label>
        )}
      </div>
      <div className={styles.menuTitle}>{t('listDialog.preview')}</div>
      <div data-testid="list-preview" aria-live="polite">
        {levels.map((l, i) => (
          <div
            key={i}
            data-level={i + 1}
            style={{
              paddingLeft: `${Math.max(0, l.indent - l.hanging) / 40}px`,
              fontWeight: i === sel ? 600 : undefined,
            }}
          >
            <span style={l.font ? { fontFamily: `"${l.font}"` } : undefined}>
              {levelLabel(levels, i)}
            </span>
            {l.suffix === 'nothing' ? null : ' '}
            <span className={styles.hint}>
              {l.style
                ? t('listDialog.heading', { n: Number(l.style.replace('Heading', '')) || i + 1 })
                : t('listDialog.levelSample', { n: i + 1 })}
            </span>
          </div>
        ))}
      </div>
    </Dialog>
  );
}

/** Set numbering value: start a new list at a value or continue the list above. */
export function SetNumberingDialog({ run, onClose }: { run: Run; onClose: () => void }) {
  const { t } = useTranslation();
  const [mode, setMode] = useState<'restart' | 'continue'>('restart');
  const [value, setValue] = useState(1);
  const [error, setError] = useState(false);
  const submit = async () => {
    const numbering: ListNumbering =
      mode === 'restart' ? { kind: 'restart', value } : { kind: 'continue' };
    const r = await run({ cmd: 'setListNumbering', numbering });
    if (!r || r.error) {
      setError(true);
      return;
    }
    onClose();
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('listDialog.setValueTitle')}
      testId="set-numbering-dialog"
      footer={
        <>
          <button type="button" className={styles.dialogButton} onClick={onClose}>
            {t('security.cancel')}
          </button>
          <button
            type="button"
            className={styles.dialogPrimary}
            data-testid="set-numbering-ok"
            onClick={() => void submit()}
          >
            {t('listDialog.ok')}
          </button>
        </>
      }
    >
      <div className={styles.fieldset} role="radiogroup">
        {(['restart', 'continue'] as const).map((m) => (
          <label key={m} className={styles.field}>
            <input
              type="radio"
              name="list-mode"
              data-testid={`numbering-${m}`}
              checked={mode === m}
              onChange={() => setMode(m)}
            />
            {t(`listDialog.${m}`)}
          </label>
        ))}
      </div>
      <label className={styles.field}>
        <span>{t('listDialog.value')}</span>
        <input
          type="number"
          min={0}
          max={32767}
          data-testid="numbering-value"
          disabled={mode !== 'restart'}
          value={value}
          onChange={(e) => {
            const n = Math.round(Number(e.target.value));
            setValue(Number.isFinite(n) ? Math.min(32767, Math.max(0, n)) : 1);
          }}
        />
      </label>
      {error && (
        <div className={styles.hint} role="alert" data-testid="numbering-error">
          {t('listDialog.notInList')}
        </div>
      )}
    </Dialog>
  );
}

/** One entry of the multilevel list menu (a command-registry command). */
export interface ListMenuEntry {
  id: string;
  label: string;
  enabled: boolean;
  onSelect: () => void;
}

/** One choice of the bullet or numbering library: a one-level list (§17.9.6 lvl). */
export interface ListLibraryChoice {
  id: string;
  /** What the tile shows (the bullet, or the first numbers). */
  sample: string[];
  level: ListLevelSpec;
}

/** Level of a library list: text 0.5 in from the margin, the mark 0.25 in left of it. */
const libLevel = (format: ListNumFormat, text: string): ListLevelSpec => ({
  format,
  text,
  start: 1,
  indent: 720,
  hanging: 360,
});

/** Bullet library (Home › Bullets ▾): the common bullet characters. */
export const BULLET_LIBRARY: ListLibraryChoice[] = [
  ['disc', '\u2022'],
  ['circle', '\u25e6'],
  ['square', '\u25aa'],
  ['dash', '\u2013'],
  ['diamond', '\u25c6'],
  ['ring', '\u25cb'],
].map(([id, ch]) => ({
  id: id as string,
  sample: [ch as string],
  level: libLevel('bullet', ch as string),
}));

/** Numbering library (Home › Numbering ▾): the common number formats. */
export const NUMBERING_LIBRARY: ListLibraryChoice[] = (
  [
    ['decimalDot', 'decimal', '%1.', ['1.', '2.', '3.']],
    ['decimalParen', 'decimal', '%1)', ['1)', '2)', '3)']],
    ['upperRoman', 'upperRoman', '%1.', ['I.', 'II.', 'III.']],
    ['upperLetter', 'upperLetter', '%1.', ['A.', 'B.', 'C.']],
    ['lowerLetterParen', 'lowerLetter', '%1)', ['a)', 'b)', 'c)']],
    ['lowerLetter', 'lowerLetter', '%1.', ['a.', 'b.', 'c.']],
    ['lowerRoman', 'lowerRoman', '%1.', ['i.', 'ii.', 'iii.']],
  ] as const
).map(([id, format, text, sample]) => ({ id, sample: [...sample], level: libLevel(format, text) }));

/** One choice of the multilevel library: its levels, and the labels of the first three. */
export interface MultilevelChoice {
  id: string;
  levels: ListLevelSpec[];
  /** Its levels number the headings. */
  headings?: boolean;
}

const nine = (f: (i: number) => ListLevelSpec) => Array.from({ length: 9 }, (_, i) => f(i));
/** `%1.%2.%3` up to level `i`. */
const legalText = (i: number) => Array.from({ length: i + 1 }, (_, k) => `%${k + 1}`).join('.');
const KINDS: ListNumFormat[] = ['decimal', 'lowerLetter', 'lowerRoman'];
const heading = (i: number) => `Heading${i + 1}`;

/** Multilevel library (Home › Multilevel List ▾). */
export const MULTILEVEL_LIBRARY: MultilevelChoice[] = [
  {
    id: 'outline',
    levels: nine((i) => ({
      format: KINDS[i % 3] as ListNumFormat,
      text: i < 3 ? `%${i + 1})` : i < 6 ? `(%${i + 1})` : `%${i + 1}.`,
      start: 1,
      indent: 360 * (i + 1),
      hanging: 360,
    })),
  },
  {
    id: 'legal',
    levels: nine((i) => ({
      format: 'decimal',
      text: `${legalText(i)}.`,
      start: 1,
      indent: [360, 792, 1224, 1728, 2232, 2736, 3240, 3744, 4320][i] as number,
      hanging: [360, 432, 504, 648, 792, 936, 1080, 1224, 1440][i] as number,
    })),
  },
  {
    id: 'symbols',
    levels: nine((i) => ({
      format: 'bullet',
      text: ['\u25c6', '\u25b8', '\u25aa', '\u2022'][i % 4] as string,
      start: 1,
      indent: 360 * (i + 1),
      hanging: 360,
    })),
  },
  {
    id: 'headingLegal',
    headings: true,
    levels: nine((i) => ({
      format: 'decimal',
      text: legalText(i),
      start: 1,
      indent: 432 + 144 * i,
      hanging: 432 + 144 * i,
      style: heading(i),
    })),
  },
  {
    id: 'headingOutline',
    headings: true,
    levels: nine((i) => ({
      format: (
        ['upperRoman', 'upperLetter', 'decimal', 'lowerLetter', 'decimal', 'lowerLetter'] as const
      )[i % 6] as ListNumFormat,
      text: i < 3 ? `%${i + 1}.` : i < 4 ? `%${i + 1})` : `(%${i + 1})`,
      start: 1,
      indent: 720 * i,
      hanging: 0,
      style: heading(i),
    })),
  },
  {
    id: 'headingChapter',
    headings: true,
    levels: nine((i) => ({
      format: i === 0 ? 'decimal' : 'none',
      text: i === 0 ? '{{chapter}} %1' : '',
      start: 1,
      indent: 0,
      hanging: 0,
      style: heading(i),
      suffix: i === 0 ? 'space' : 'nothing',
    })),
  },
];

/** Multilevel list ribbon dropdown. */
export function MultilevelMenu({
  entries,
  disabled,
  level,
  onPick,
  onLevel,
}: {
  entries: ListMenuEntry[];
  disabled: boolean;
  /** List level at the caret; absent: not in a list. */
  level?: number;
  onPick?: (levels: ListLevelSpec[]) => void;
  /** Change List Level; null: None. */
  onLevel?: (level: number | null) => void;
}) {
  const { t } = useTranslation();
  return (
    <Popover
      label={t('commands.format.multilevel')}
      disabled={disabled}
      testId="multilevel-list"
      trigger={
        <>
          <Icon name="format.multilevel" size={16} />
          <ChevronDown size={12} />
        </>
      }
    >
      {(close) => (
        <LibraryPanel
          label={t('listLibrary.multilevel')}
          close={close}
          level={level}
          onLevel={onLevel}
          entries={entries}
        >
          {onPick &&
            MULTILEVEL_LIBRARY.map((c) => {
              // The word is the document's text: in the language of the program.
              const levels = c.levels.map((l) => ({
                ...l,
                text: l.text.replace('{{chapter}}', t('listLibrary.chapter')),
              }));
              const rows = [0, 1, 2].map(
                (i) =>
                  `${levelLabel(levels, i)}${c.headings ? ` ${t('listLibrary.heading', { n: i + 1 })}` : ''}`,
              );
              return (
                <Tile
                  key={c.id}
                  id={c.id}
                  rows={rows}
                  steps
                  onClick={() => {
                    close();
                    onPick(levels);
                  }}
                />
              );
            })}
        </LibraryPanel>
      )}
    </Popover>
  );
}

/** A choice of a library: a page cut-out with its first three marks. */
function Tile({
  id,
  rows,
  steps,
  onClick,
}: {
  id: string;
  rows: string[];
  /** Each row further in than the one above. */
  steps?: boolean;
  onClick: () => void;
}) {
  const { t } = useTranslation();
  return (
    <button
      type="button"
      role="menuitem"
      className={styles.libraryTile}
      data-list-choice={id}
      aria-label={t('listLibrary.item', { sample: rows.join(' ') })}
      title={rows.join(' ')}
      onMouseDown={(e) => e.preventDefault()}
      onClick={onClick}
    >
      {rows.length === 1 ? (
        <span className={styles.libraryMark}>{rows[0]}</span>
      ) : (
        rows.map((line, i) => (
          <span key={i} className={styles.libraryLine} style={{ marginLeft: steps ? i * 6 : 0 }}>
            <span>{line}</span>
            <span className={styles.libraryRule} />
          </span>
        ))
      )}
    </button>
  );
}

/** A list library: its choices after None, Change List Level and the commands. */
function LibraryPanel({
  label,
  close,
  level,
  onLevel,
  entries,
  children,
}: {
  label: string;
  close: () => void;
  level?: number;
  onLevel?: (level: number | null) => void;
  entries: ListMenuEntry[];
  children: ReactNode;
}) {
  const { t } = useTranslation();
  const [levels, setLevels] = useState(false);
  const row = (key: string, name: string, run: () => void, extra = {}) => (
    <button
      key={key}
      type="button"
      role="menuitem"
      data-command={key}
      onMouseDown={(e) => e.preventDefault()}
      onClick={run}
      {...extra}
    >
      {name}
    </button>
  );
  return (
    <div className={styles.menu} role="menu" aria-label={label}>
      {children && (
        <>
          <div className={styles.menuHeading}>{label}</div>
          <div className={styles.library}>
            {onLevel && (
              <button
                type="button"
                role="menuitem"
                className={styles.libraryTile}
                data-list-choice="none"
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => {
                  close();
                  onLevel(null);
                }}
              >
                <span style={{ margin: 'auto' }}>{t('listLibrary.none')}</span>
              </button>
            )}
            {children}
          </div>
        </>
      )}
      {onLevel &&
        row('format.listLevel', t('listLibrary.changeLevel'), () => setLevels(!levels), {
          'aria-expanded': levels,
          disabled: level === undefined,
        })}
      {onLevel && levels && (
        <div className={styles.listLevels} role="group" aria-label={t('listLibrary.changeLevel')}>
          {Array.from({ length: 9 }, (_, i) =>
            row(
              `format.listLevel.${i + 1}`,
              String(i + 1),
              () => {
                close();
                onLevel(i);
              },
              {
                role: 'menuitemradio',
                'aria-checked': i === level,
                'aria-label': t('listLibrary.level', { n: i + 1 }),
                title: t('listLibrary.level', { n: i + 1 }),
              },
            ),
          )}
        </div>
      )}
      {entries.map((e) =>
        row(
          e.id,
          e.label,
          () => {
            close();
            e.onSelect();
          },
          { disabled: !e.enabled },
        ),
      )}
    </div>
  );
}

/**
 * The ▾ next to Bullets / Numbering: a library of list kinds; picking one numbers the
 * selected paragraphs with it (a new one-level list, `defineList`).
 */
export function ListLibrary({
  kind,
  disabled,
  onPick,
  level,
  onLevel,
  entries = [],
}: {
  kind: 'bullet' | 'numbering';
  disabled: boolean;
  onPick: (level: ListLevelSpec) => void;
  /** List level at the caret; absent: not in a list. */
  level?: number;
  /** Change List Level; null: None. */
  onLevel?: (level: number | null) => void;
  entries?: ListMenuEntry[];
}) {
  const { t } = useTranslation();
  const choices = kind === 'bullet' ? BULLET_LIBRARY : NUMBERING_LIBRARY;
  const label = t(kind === 'bullet' ? 'listLibrary.bullets' : 'listLibrary.numbering');
  return (
    <Popover
      label={label}
      disabled={disabled}
      testId={`${kind}-library`}
      className={styles.libraryTrigger}
      trigger={<ChevronDown size={12} />}
    >
      {(close) => (
        <LibraryPanel label={label} close={close} level={level} onLevel={onLevel} entries={entries}>
          {choices.map((c) => (
            <Tile
              key={c.id}
              id={c.id}
              rows={c.sample}
              onClick={() => {
                close();
                onPick(c.level);
              }}
            />
          ))}
        </LibraryPanel>
      )}
    </Popover>
  );
}
