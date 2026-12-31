/**
 * References › Table of Contents (TOC field, ECMA-376 Part 1, §17.16.5.68): the gallery with
 * BlueDoc's designs, the Custom dialog with its options, Update Table, and marking an entry
 * (TC field, §17.16.5.66). Each sends one engine command.
 */
import { useTranslation } from '@blueoffice/i18n';
import type {
  DocStyleEntry,
  DocStyleSpec,
  EditCommand,
  EditResult,
  TocLeader,
  TocSpec,
  TocState,
} from '@blueoffice/platform';
import {
  Dialog,
  DialogButton,
  DialogButtons,
  DialogCheck,
  DialogField,
  DialogGroup,
  Spin,
  shade,
  type SpinUnit,
} from '@blueoffice/ui';
import { useEffect, useId, useState, type CSSProperties, type ReactNode } from 'react';
import { useThemeColors } from './DocColorPalette';
import { StyleDialog } from './StyleDialog';
import own from './TocDialogs.module.css';

type Run = (cmd: EditCommand) => Promise<EditResult | null>;

const COUNT: SpinUnit = { suffix: '', per: 1, step: 1 };
const LEADERS: readonly TocLeader[] = ['none', 'dot', 'hyphen', 'underscore'];
/** Looks (`bo_edit::toc::FORMATS`); `template` leaves the styles of the document. */
export const TOC_FORMATS = ['template', 'clear', 'ruled', 'compact', 'accent', 'report'] as const;
export type TocFormat = (typeof TOC_FORMATS)[number];

const DEFAULT: TocSpec = {
  levels: 3,
  headings: true,
  styles: [],
  outline: true,
  entries: false,
  pageNumbers: true,
  rightAlign: true,
  leader: 'dot',
  links: true,
};

/** The designs of the gallery. */
export const TOC_DESIGNS: readonly {
  id: string;
  format: TocFormat;
  leader: TocLeader;
  levels: number;
}[] = [
  { id: 'dotted', format: 'clear', leader: 'dot', levels: 3 },
  { id: 'ruled', format: 'ruled', leader: 'none', levels: 3 },
  { id: 'accent', format: 'accent', leader: 'underscore', levels: 3 },
  { id: 'report', format: 'report', leader: 'dot', levels: 3 },
  { id: 'chapters', format: 'compact', leader: 'hyphen', levels: 1 },
];

/** The colour of the designs: the document's first accent, 25 % darker, as the styles get it. */
export function useTocAccent(): string {
  const theme = useThemeColors();
  return theme ? `#${shade(theme.accent1, -25)}` : 'currentColor';
}

/** How level `n` looks in a preview (the styles of `bo_edit::toc::format_level`, in small). */
export function levelCss(format: TocFormat, n: number, accent: string): CSSProperties {
  const indent = (step: number) => ({ paddingInlineStart: step * (n - 1) });
  const first = n === 1;
  switch (format) {
    case 'clear':
      return { ...indent(14), fontWeight: first ? 700 : 400 };
    case 'ruled':
      return {
        ...indent(10),
        fontWeight: first ? 700 : 400,
        borderBottom: first ? `1px solid ${accent}` : undefined,
      };
    case 'compact':
      return { ...indent(9), fontSize: first ? '0.95em' : '0.86em' };
    case 'accent':
      return { ...indent(12), fontWeight: first ? 700 : 400, color: first ? accent : undefined };
    case 'report':
      return {
        ...indent(14),
        fontWeight: n <= 2 ? 700 : 400,
        fontStyle: n === 3 ? 'italic' : 'normal',
        textTransform: first ? 'uppercase' : undefined,
      };
    default:
      return indent(11);
  }
}

/** A picture of a table of contents. */
function TocPicture({
  spec,
  format,
  accent,
  title,
  className,
}: {
  spec: Pick<TocSpec, 'levels' | 'pageNumbers' | 'rightAlign' | 'leader'>;
  format: TocFormat;
  accent: string;
  title?: string;
  className?: string;
}) {
  const { t } = useTranslation();
  return (
    <span className={className ? `${own.paper} ${className}` : own.paper} aria-hidden="true">
      {title && <strong style={{ display: 'block', fontSize: 13 }}>{title}</strong>}
      {Array.from({ length: spec.levels }, (_, i) => i + 1).map((n) => (
        <span key={n} className={own.line} style={levelCss(format, n, accent)}>
          <span>{t('toc.sample', { n })}</span>
          {spec.pageNumbers && (
            <>
              <span className={own.leader} data-leader={spec.rightAlign ? spec.leader : 'space'} />
              <span>{2 * n - 1}</span>
            </>
          )}
        </span>
      ))}
    </span>
  );
}

const TOC_COMMANDS = [
  'references.customToc',
  'references.removeToc',
  'references.saveToc',
] as const;
type TocCommand = (typeof TOC_COMMANDS)[number];

/** The menu of References › Table of Contents. */
export function TocGallery({
  run,
  close,
  onCommand,
  saved,
  canSave = false,
}: {
  run: Run;
  close: () => void;
  onCommand: (id: TocCommand) => void;
  /** One's own tables of contents. */
  saved?: ReactNode;
  /** Something is selected that can be saved. */
  canSave?: boolean;
}) {
  const { t } = useTranslation();
  const title = t('toc.contents');
  const accent = useTocAccent();
  const insert = (cmd: Omit<Extract<EditCommand, { cmd: 'insertToc' }>, 'cmd'>) => {
    close();
    void run({ cmd: 'insertToc', title, control: true, replace: true, ...cmd });
  };
  return (
    <div className={own.gallery} role="menu" aria-label={t('docRibbon.toc')}>
      <div className={own.heading} aria-hidden="true">
        {t('toc.builtIn')}
      </div>
      {TOC_DESIGNS.map((d) => (
        <button
          key={d.id}
          type="button"
          role="menuitem"
          className={own.design}
          data-toc-design={d.id}
          onMouseDown={(e) => e.preventDefault()}
          onClick={() =>
            insert({
              spec: { ...DEFAULT, format: d.format, leader: d.leader, levels: d.levels },
            })
          }
        >
          <span className={own.name}>{t(`toc.designs.${d.id}`)}</span>
          <TocPicture
            title={title}
            format={d.format}
            accent={accent}
            spec={{ ...DEFAULT, levels: d.levels, leader: d.leader }}
          />
        </button>
      ))}
      <button
        type="button"
        role="menuitem"
        className={own.design}
        data-toc-design="manual"
        onMouseDown={(e) => e.preventDefault()}
        onClick={() =>
          insert({ manual: [1, 2, 3].map((n) => `${t('toc.typeHere', { n })}\t${n}`) })
        }
      >
        <span className={own.name}>{t('toc.designs.manual')}</span>
      </button>
      {saved}
      {TOC_COMMANDS.map((id) => (
        <button
          key={id}
          disabled={id === 'references.saveToc' && !canSave}
          type="button"
          role="menuitem"
          className={own.entry}
          data-command={id}
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => {
            close();
            onCommand(id);
          }}
        >
          {t(`commands.${id}`)}
        </button>
      ))}
    </div>
  );
}

/** Style name → level text of the Options page. */
type Levels = Record<string, string>;

/** The levels the choices give each style. */
export function levelsOf(spec: TocSpec, styles: TocState['styles']): Levels {
  const out: Levels = {};
  for (const s of styles) {
    if (spec.headings && s.level && s.level <= spec.levels) out[s.name] = String(s.level);
  }
  for (const s of spec.styles) {
    const name = styles.find((x) => x.name.toLowerCase() === s.style.toLowerCase())?.name;
    out[name ?? s.style] = String(s.level);
  }
  return out;
}

/**
 * The choices of a table built from `levels`: headings 1 to n at their own level are a range
 * (`\o`), anything else is a list (`\t`).
 */
export function withLevels(spec: TocSpec, levels: Levels, styles: TocState['styles']): TocSpec {
  const listed = Object.entries(levels)
    .map(([style, v]) => ({ style, level: Number(v) }))
    .filter((s) => Number.isInteger(s.level) && s.level >= 1 && s.level <= 9);
  const own = new Map(styles.flatMap((s) => (s.level ? [[s.name, s.level] as const] : [])));
  let n = 0;
  while (listed.some((s) => own.get(s.style) === n + 1 && s.level === n + 1)) n++;
  return {
    ...spec,
    headings: n > 0,
    levels: n || Math.max(1, ...listed.map((s) => s.level)),
    styles: listed.filter((s) => own.get(s.style) !== s.level || s.level > n),
  };
}

const levelOk = (v: string) => v === '' || /^[1-9]$/.test(v);

function TocOptions({
  spec,
  state,
  onOk,
  onClose,
}: {
  spec: TocSpec;
  state: TocState;
  onOk: (spec: TocSpec) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [useStyles, setUseStyles] = useState(spec.headings || spec.styles.length > 0);
  const [levels, setLevels] = useState(() => levelsOf(spec, state.styles));
  const [outline, setOutline] = useState(spec.outline);
  const [entries, setEntries] = useState(spec.entries);
  // Headings first, in order, then the other styles by name.
  const [list] = useState(() =>
    [...state.styles].sort(
      (a, b) => (a.level ?? 10) - (b.level ?? 10) || a.name.localeCompare(b.name),
    ),
  );
  const any = (useStyles && Object.values(levels).some((v) => v !== '')) || outline || entries;
  const valid = any && (!useStyles || Object.values(levels).every(levelOk));
  return (
    <Dialog
      open
      dense
      width={360}
      title={t('toc.optionsTitle')}
      testId="toc-options"
      onOpenChange={(o) => !o && onClose()}
      footer={
        <DialogButtons
          testId="toc-options-ok"
          onCancel={onClose}
          onOk={() => {
            if (!valid) return;
            const base = { ...spec, outline, entries };
            onOk(
              useStyles
                ? withLevels(base, levels, state.styles)
                : { ...base, headings: false, styles: [] },
            );
          }}
        >
          <DialogButton
            text={t('toc.reset')}
            testId="toc-options-reset"
            onClick={() => {
              setUseStyles(true);
              setLevels(levelsOf(DEFAULT, state.styles));
              setOutline(true);
              setEntries(false);
            }}
          />
        </DialogButtons>
      }
    >
      <div className={own.rows}>
        <span>{t('toc.buildFrom')}</span>
        <DialogCheck
          text={t('toc.fromStyles')}
          testId="toc-from-styles"
          checked={useStyles}
          onChange={setUseStyles}
        />
        <div className={own.styles}>
          <table>
            <thead>
              <tr>
                <th scope="col">{t('toc.availableStyles')}</th>
                <th scope="col">{t('toc.level')}</th>
              </tr>
            </thead>
            <tbody>
              {list.map((s) => (
                <tr key={s.name}>
                  <td>{s.name}</td>
                  <td>
                    <input
                      type="text"
                      inputMode="numeric"
                      autoComplete="off"
                      maxLength={1}
                      disabled={!useStyles}
                      aria-label={t('toc.levelOf', { style: s.name })}
                      aria-invalid={!levelOk(levels[s.name] ?? '')}
                      data-toc-style={s.name}
                      value={levels[s.name] ?? ''}
                      onChange={(e) => setLevels((l) => ({ ...l, [s.name]: e.target.value }))}
                    />
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        <DialogCheck
          text={t('toc.fromOutline')}
          testId="toc-from-outline"
          checked={outline}
          onChange={setOutline}
        />
        <DialogCheck
          text={t('toc.fromEntries')}
          testId="toc-from-entries"
          checked={entries}
          onChange={setEntries}
        />
      </div>
    </Dialog>
  );
}

export interface TableStyle {
  id: string;
  name: string;
}

/** Modify…: the styles of a table, each changed in the style dialog. */
export function TableStyles({
  run,
  title,
  list,
  onClose,
}: {
  run: Run;
  title: string;
  list: TableStyle[];
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [id, setId] = useState(list[0]?.id ?? '');
  const [edit, setEdit] = useState<{ spec: DocStyleSpec; styles: DocStyleEntry[] } | null>(null);
  const [error, setError] = useState<string | null>(null);
  if (edit)
    return (
      <StyleDialog
        mode="modify"
        styleId={id}
        initial={edit.spec}
        styles={edit.styles}
        error={error}
        onCancel={() => setEdit(null)}
        onOk={(spec) =>
          void run({ cmd: 'styleModify', id, spec }).then((r) => {
            if (r?.error) setError(r.error);
            else setEdit(null);
          })
        }
      />
    );
  return (
    <Dialog
      open
      dense
      width={300}
      title={title}
      testId="toc-styles"
      onOpenChange={(o) => !o && onClose()}
      footer={
        <DialogButtons testId="toc-styles-ok" onCancel={onClose} onOk={onClose}>
          <DialogButton
            text={t('toc.modify')}
            testId="toc-styles-modify"
            onClick={() =>
              void Promise.all([run({ cmd: 'styleDetails', id }), run({ cmd: 'styleList' })]).then(
                ([d, l]) => {
                  const spec = d?.styleMgr?.spec;
                  setError(null);
                  if (spec) setEdit({ spec, styles: l?.styles ?? [] });
                },
              )
            }
          />
        </DialogButtons>
      }
    >
      <DialogField text={t('toc.styles')} above>
        <select
          size={9}
          data-testid="toc-styles-list"
          value={id}
          onChange={(e) => setId(e.target.value)}
        >
          {list.map((s) => (
            <option key={s.id} value={s.id}>
              {s.name}
            </option>
          ))}
        </select>
      </DialogField>
    </Dialog>
  );
}

/** Custom Table of Contents…: all the choices, for a new table or for the one there is. */
export function TocDialog({ run, onClose }: { run: Run; onClose: () => void }) {
  const { t } = useTranslation();
  const accent = useTocAccent();
  const [state, setState] = useState<TocState | null>(null);
  const [spec, setSpec] = useState<TocSpec>(DEFAULT);
  const [format, setFormat] = useState<TocFormat>('template');
  const [page, setPage] = useState<'main' | 'options' | 'styles' | 'replace'>('main');
  useEffect(() => {
    let live = true;
    void run({ cmd: 'tocState' }).then((r) => {
      if (!live || !r?.toc) return;
      setState(r.toc);
      setSpec(r.toc.spec);
    });
    return () => {
      live = false;
    };
  }, [run]);
  const set = (p: Partial<TocSpec>) => setSpec((s) => ({ ...s, ...p }));
  const insert = (replace: boolean) => {
    onClose();
    void run({ cmd: 'insertToc', spec: { ...spec, format }, replace });
  };
  const main = () => setPage('main');
  if (page === 'options' && state)
    return (
      <TocOptions
        spec={spec}
        state={state}
        onClose={main}
        onOk={(s) => {
          setSpec(s);
          main();
        }}
      />
    );
  if (page === 'styles')
    return (
      <TableStyles
        run={run}
        title={t('toc.stylesTitle')}
        list={Array.from({ length: 9 }, (_, i) => ({
          id: `TOC${i + 1}`,
          name: t('toc.styleN', { n: i + 1 }),
        }))}
        onClose={main}
      />
    );
  if (page === 'replace')
    return (
      <Dialog
        open
        dense
        width={360}
        title={t('toc.title')}
        testId="toc-replace"
        onOpenChange={(o) => !o && main()}
        footer={
          <DialogButtons
            testId="toc-replace-yes"
            ok={t('toc.yes')}
            onOk={() => insert(true)}
            onCancel={main}
          >
            <DialogButton
              text={t('toc.no')}
              testId="toc-replace-no"
              onClick={() => insert(false)}
            />
          </DialogButtons>
        }
      >
        {t('toc.replaceQuestion')}
      </Dialog>
    );
  const preview = {
    ...spec,
    levels: Math.max(spec.headings ? spec.levels : 1, ...spec.styles.map((s) => s.level)),
  };
  return (
    <Dialog
      open
      dense
      width={520}
      title={t('toc.title')}
      testId="toc-dialog"
      onOpenChange={(o) => !o && onClose()}
      footer={
        <DialogButtons
          testId="toc-ok"
          onCancel={onClose}
          onOk={() => (state?.exists ? setPage('replace') : insert(false))}
        />
      }
    >
      <div className={own.columns}>
        <DialogGroup title={t('toc.printPreview')}>
          <TocPicture spec={preview} format={format} accent={accent} className={own.preview} />
        </DialogGroup>
        <DialogGroup title={t('toc.webPreview')}>
          <TocPicture
            // On screen the links take the place of the page numbers (`\z`).
            spec={{ ...preview, pageNumbers: spec.pageNumbers && !spec.links }}
            format={format}
            accent={accent}
            className={own.preview}
          />
        </DialogGroup>
        <div className={own.rows}>
          <DialogCheck
            text={t('toc.pageNumbers')}
            testId="toc-page-numbers"
            checked={spec.pageNumbers}
            onChange={(pageNumbers) => set({ pageNumbers })}
          />
          <DialogCheck
            text={t('toc.rightAlign')}
            testId="toc-right-align"
            checked={spec.rightAlign}
            disabled={!spec.pageNumbers}
            onChange={(rightAlign) => set({ rightAlign })}
          />
          <DialogField text={t('toc.leader')} width={72}>
            <select
              data-testid="toc-leader"
              disabled={!spec.pageNumbers || !spec.rightAlign}
              value={spec.leader}
              onChange={(e) => set({ leader: e.target.value as TocLeader })}
            >
              {LEADERS.map((l) => (
                <option key={l} value={l}>
                  {t(`toc.leaders.${l}`)}
                </option>
              ))}
            </select>
          </DialogField>
        </div>
        <div className={own.rows}>
          <DialogCheck
            text={t('toc.links')}
            testId="toc-links"
            checked={spec.links}
            onChange={(links) => set({ links })}
          />
        </div>
      </div>
      <DialogGroup title={t('toc.general')} className={own.rows}>
        <DialogField text={t('toc.formats')} width={84}>
          <select
            data-testid="toc-format"
            value={format}
            onChange={(e) => setFormat(e.target.value as TocFormat)}
          >
            {TOC_FORMATS.map((f) => (
              <option key={f} value={f}>
                {t(`toc.formatNames.${f}`)}
              </option>
            ))}
          </select>
        </DialogField>
        <DialogField text={t('toc.showLevels')} width={84}>
          <Spin
            value={spec.levels}
            unit={COUNT}
            min={1}
            max={9}
            testId="toc-levels"
            onChange={(levels) => set({ levels, headings: true })}
          />
        </DialogField>
        <div className={own.actions}>
          <DialogButton
            text={t('toc.options')}
            testId="toc-options-open"
            onClick={() => setPage('options')}
          />
          <DialogButton
            text={t('toc.modify')}
            testId="toc-modify"
            onClick={() => setPage('styles')}
          />
        </div>
      </DialogGroup>
    </Dialog>
  );
}

/** Update Table: only the page numbers, or the whole table. */
export function UpdateTocDialog({ run, onClose }: { run: Run; onClose: () => void }) {
  const { t } = useTranslation();
  const [pages, setPages] = useState(true);
  const name = useId();
  const choice = (on: boolean, text: string, testId: string) => (
    <DialogField text={text} reverse>
      <input
        type="radio"
        name={name}
        data-testid={testId}
        data-autofocus={on === pages || undefined}
        checked={pages === on}
        onChange={() => setPages(on)}
      />
    </DialogField>
  );
  return (
    <Dialog
      open
      dense
      width={340}
      title={t('toc.updateTitle')}
      testId="toc-update"
      onOpenChange={(o) => !o && onClose()}
      footer={
        <DialogButtons
          testId="toc-update-ok"
          onCancel={onClose}
          onOk={() => {
            onClose();
            void run({ cmd: 'updateToc', pages });
          }}
        />
      }
    >
      <div className={own.rows} role="radiogroup" aria-label={t('toc.updateHint')}>
        <span>{t('toc.updateHint')}</span>
        {choice(true, t('toc.updatePages'), 'toc-update-pages')}
        {choice(false, t('toc.updateAll'), 'toc-update-all')}
      </div>
    </Dialog>
  );
}

/** Alt+Shift+O: the selected text as an entry of the table of contents. */
export function TocEntryDialog({ run, onClose }: { run: Run; onClose: () => void }) {
  const { t } = useTranslation();
  const [text, setText] = useState('');
  const [level, setLevel] = useState(1);
  useEffect(() => {
    let live = true;
    void run({ cmd: 'copy' }).then((r) => {
      const selected = r?.clip?.text?.split(/\r?\n/)[0]?.trim();
      if (live && selected) setText(selected);
    });
    return () => {
      live = false;
    };
  }, [run]);
  return (
    <Dialog
      open
      dense
      width={360}
      title={t('toc.entryTitle')}
      testId="toc-entry"
      onOpenChange={(o) => !o && onClose()}
      footer={
        <DialogButtons
          testId="toc-entry-ok"
          ok={t('toc.mark')}
          onCancel={onClose}
          onOk={() => {
            if (!text.trim()) return;
            onClose();
            void run({ cmd: 'markTocEntry', text, level });
          }}
        />
      }
    >
      <div className={own.rows}>
        <DialogField text={t('toc.entry')} width={64}>
          <input
            type="text"
            data-autofocus
            data-testid="toc-entry-text"
            value={text}
            onChange={(e) => setText(e.target.value)}
          />
        </DialogField>
        <DialogField text={t('toc.level')} width={64}>
          <Spin
            value={level}
            unit={COUNT}
            min={1}
            max={9}
            testId="toc-entry-level"
            onChange={setLevel}
          />
        </DialogField>
      </div>
    </Dialog>
  );
}
