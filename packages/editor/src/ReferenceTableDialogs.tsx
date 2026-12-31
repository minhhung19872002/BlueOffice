/**
 * One dialog for the tables made of the document (ECMA-376 Part 1): index (§17.16.5.29 INDEX),
 * table of contents (§17.16.5.68 TOC), table of figures (`TOC \c`) and table of authorities
 * (§17.16.5.67 TOA), a page each. A page has a picture of its table in the styles of the document,
 * its choices, one of our looks for the styles, and the styles themselves (Modify…).
 */
import { useTranslation } from '@blueoffice/i18n';
import type { EditCommand, EditResult, TocLeader, TocSpec, TocState } from '@blueoffice/platform';
import {
  Dialog,
  DialogButton,
  DialogButtons,
  DialogCheck,
  DialogField,
  DialogGroup,
  DialogTabs,
  Spin,
  type SpinUnit,
} from '@blueoffice/ui';
import { useEffect, useRef, useState, type CSSProperties, type ReactNode } from 'react';
import {
  categoryName,
  figuresInstr,
  indexInstr,
  toaInstr,
  type FiguresOptions,
  type IndexOptions,
  type Leader,
  type ToaOptions,
} from './referenceFields';
import { previewCss } from './StyleDialog';
import {
  DEFAULT,
  TOC_FORMATS,
  TableLetter,
  TableStyles,
  TocOptions,
  levelCss,
  useTocAccent,
  type TableStyle,
  type TocFormat,
} from './TocDialogs';
import own from './TocDialogs.module.css';

type Run = (cmd: EditCommand) => Promise<EditResult | null>;
type T = ReturnType<typeof useTranslation>['t'];

/** The pages, in the order of the tabs. */
const PAGES = ['index', 'toc', 'figures', 'toa'] as const;
export type ReferenceTable = (typeof PAGES)[number];

const COUNT: SpinUnit = { suffix: '', per: 1, step: 1 };
const LEADERS: readonly Leader[] = ['none', 'dot', 'hyphen', 'underscore'];

/** What a page gets from the dialog around it. */
interface PageProps {
  run: Run;
  /** Says what OK does on a page. */
  onOk: (id: ReferenceTable, run: () => void) => void;
  onClose: () => void;
  /** A dialog over this one; null takes it away. */
  open: (dialog: ReactNode) => void;
  /** Goes up when styles have changed. */
  version: number;
}

/** `run` is what OK does while the page `id` is shown. */
function useOk({ onOk }: PageProps, id: ReferenceTable, run: () => void) {
  useEffect(() => onOk(id, run));
}

interface Line {
  text: string;
  page?: string;
  /** Style of its paragraph. */
  style: string;
  /** Level of our looks (`bo_edit::toc::with_table_format`): 1 is a heading. */
  look: number;
  bold?: boolean;
}

/** How paragraphs of the styles `ids` look in the document. */
function useStyleLooks(run: Run, ids: string[], version: number) {
  const [looks, setLooks] = useState<Record<string, CSSProperties>>({});
  const list = ids.join(' ');
  useEffect(() => {
    let live = true;
    const read = (id: string) =>
      run({ cmd: 'styleDetails', id }).then((r): [string, CSSProperties] => {
        const spec = r?.styleMgr?.spec;
        if (!spec) return [id, {}];
        const css = previewCss(spec);
        const indent = Math.max(0, (spec.indentLeft ?? 0) + (spec.indentFirstLine ?? 0));
        return [
          id,
          {
            ...css,
            // Of a line of the font, which is higher than its size.
            lineHeight: Number(css.lineHeight ?? 1) * 1.2,
            marginLeft: 0,
            textIndent: 0,
            paddingLeft: `${indent / 20}pt`,
          },
        ];
      });
    void Promise.all(list.split(' ').map(read)).then((all) => {
      if (live) setLooks(Object.fromEntries(all));
    });
    return () => {
      live = false;
    };
  }, [run, list, version]);
  return looks;
}

/** A picture of the table; `leader` null: the page numbers follow the text after `sep`. */
function TablePicture({
  title,
  lines,
  looks,
  format,
  leader,
  sep = ', ',
  links,
}: {
  title: string;
  lines: Line[];
  looks: Record<string, CSSProperties>;
  format: TocFormat;
  leader: Leader | null;
  sep?: string;
  /** As on a web page: links in the place of page numbers. */
  links?: boolean;
}) {
  const accent = useTocAccent();
  const css = (l: Line): CSSProperties => {
    const base = looks[l.style] ?? {};
    if (format === 'template') return base;
    // A look changes the letters; the indents of an index stay.
    const { paddingInlineStart, ...look } = levelCss(format, l.look, accent);
    if (l.style.startsWith('TOC')) return { ...base, ...look, paddingLeft: paddingInlineStart };
    return l.bold
      ? { ...base, ...look }
      : { ...base, ...look, fontWeight: 400, fontStyle: 'normal' };
  };
  return (
    <div className={own.picture}>
      <span>{title}</span>
      <span className={own.sheet} aria-hidden="true" tabIndex={-1} data-look={format}>
        {lines.map((l, i) => (
          <span key={i} className={own.line} style={css(l)}>
            <span data-link={links || undefined}>
              {leader === null && l.page && !links ? `${l.text}${sep}${l.page}` : l.text}
            </span>
            {leader !== null && l.page && !links && (
              <>
                <span className={own.leader} data-leader={leader} />
                <span>{l.page}</span>
              </>
            )}
          </span>
        ))}
      </span>
    </div>
  );
}

function LeaderField({
  value,
  onChange,
  disabled,
  testId,
}: {
  value: Leader;
  onChange: (l: Leader) => void;
  disabled?: boolean;
  testId: string;
}) {
  const { t } = useTranslation();
  return (
    <DialogField text={t('toc.leader')} width={72}>
      <select
        data-testid={testId}
        value={value}
        disabled={disabled}
        onChange={(e) => onChange(e.target.value as Leader)}
      >
        {LEADERS.map((l) => (
          <option key={l} value={l}>
            {t(`toc.leaders.${l}`)}
          </option>
        ))}
      </select>
    </DialogField>
  );
}

function FormatField({
  value,
  onChange,
  testId,
}: {
  value: TocFormat;
  onChange: (f: TocFormat) => void;
  testId: string;
}) {
  const { t } = useTranslation();
  return (
    <DialogField text={t('toc.formats')} width={72}>
      <select
        data-testid={testId}
        value={value}
        onChange={(e) => onChange(e.target.value as TocFormat)}
      >
        {TOC_FORMATS.map((f) => (
          <option key={f} value={f}>
            {t(`toc.formatNames.${f}`)}
          </option>
        ))}
      </select>
    </DialogField>
  );
}

/** Modify…: the styles of a table. */
function ModifyButton({
  page,
  id,
  title,
  list,
}: {
  page: PageProps;
  id: ReferenceTable;
  title: string;
  list: TableStyle[];
}) {
  const { t } = useTranslation();
  return (
    <DialogButton
      text={t('toc.modify')}
      testId={`${id}-modify`}
      onClick={() =>
        page.open(
          <TableStyles run={page.run} title={title} list={list} onClose={() => page.open(null)} />,
        )
      }
    />
  );
}

const look = (format: TocFormat) => (format === 'template' ? undefined : format);

const indexLines = (t: T, runIn: boolean, headings: boolean): Line[] => {
  const w = (k: string) => t(`refDialogs.sampleIndex.${k}`);
  const subs: [string, string][] = [
    [w('sub1'), '3'],
    [w('sub2'), '5'],
  ];
  const first = { style: 'Index1', look: 2 };
  return [
    ...(headings ? [{ text: w('letter'), style: 'IndexHeading', look: 1, bold: true }] : []),
    { text: w('first'), page: '2', ...first },
    ...(runIn
      ? [{ text: `${w('second')}: ${subs.map(([s, p]) => `${s}, ${p}`).join('; ')}`, ...first }]
      : [
          { text: w('second'), page: '4', ...first },
          ...subs.map(([text, page]) => ({ text, page, style: 'Index2', look: 3 })),
        ]),
    { text: w('third'), page: '7', ...first },
  ];
};

/** Index: the marked entries. */
function IndexPage({
  language,
  onMark,
  pickFile,
  ...page
}: PageProps & {
  language: string;
  onMark?: () => void;
  pickFile?: () => Promise<{ name: string; base64: string } | null>;
}) {
  const { t } = useTranslation();
  const { run, onClose } = page;
  const [o, setO] = useState<IndexOptions>({
    columns: 2,
    runIn: false,
    rightAlign: true,
    headings: false,
    language: language.startsWith('vi') ? 'vi' : 'en',
  });
  const [leader, setLeader] = useState<Leader>('dot');
  const [format, setFormat] = useState<TocFormat>('template');
  const looks = useStyleLooks(run, ['Index1', 'Index2', 'IndexHeading'], page.version);
  const set = (p: Partial<IndexOptions>) => setO((x) => ({ ...x, ...p }));
  const right = o.rightAlign && !o.runIn;
  useOk(page, 'index', () => {
    page.onClose();
    void run({
      cmd: 'insertReferenceTable',
      instr: indexInstr(o),
      leader: right ? leader : undefined,
      columns: Math.max(1, Math.min(4, Math.round(o.columns))),
      format: look(format),
    });
  });
  const type = (runIn: boolean, text: string, testId: string) => (
    <DialogField text={text} reverse>
      <input
        type="radio"
        name="index-type"
        data-testid={testId}
        checked={o.runIn === runIn}
        onChange={() => set({ runIn })}
      />
    </DialogField>
  );
  return (
    <>
      <div className={own.columns}>
        <div className={own.rows}>
          <TablePicture
            title={t('toc.printPreview')}
            lines={indexLines(t, o.runIn, o.headings)}
            looks={looks}
            format={format}
            leader={right ? leader : null}
          />
          <DialogCheck
            text={t('toc.rightAlign')}
            testId="index-right"
            checked={o.rightAlign}
            disabled={o.runIn}
            onChange={(rightAlign) => set({ rightAlign })}
          />
          <LeaderField
            value={leader}
            onChange={setLeader}
            disabled={!right}
            testId="index-leader"
          />
          <FormatField value={format} onChange={setFormat} testId="index-format" />
          <DialogCheck
            text={t('refDialogs.headings')}
            testId="index-headings"
            checked={o.headings}
            onChange={(headings) => set({ headings })}
          />
        </div>
        <div className={`${own.rows} ${own.beside}`}>
          <div className={own.types} role="radiogroup" aria-label={t('refDialogs.layout')}>
            <span aria-hidden="true">{t('refDialogs.type')}</span>
            {type(false, t('refDialogs.indented'), 'index-indented')}
            {type(true, t('refDialogs.runIn'), 'index-run-in')}
          </div>
          <DialogField text={t('refDialogs.columns')} width={64}>
            <Spin
              value={o.columns}
              unit={COUNT}
              min={1}
              max={4}
              testId="index-columns"
              onChange={(columns) => set({ columns })}
            />
          </DialogField>
          <DialogField text={t('refDialogs.language')} width={64}>
            <select
              data-testid="index-language"
              value={o.language}
              onChange={(e) => set({ language: e.target.value === 'vi' ? 'vi' : 'en' })}
            >
              <option value="vi">{t('refDialogs.vietnamese')}</option>
              <option value="en">{t('refDialogs.english')}</option>
            </select>
          </DialogField>
        </div>
      </div>
      <div className={own.corner}>
        {onMark && (
          <DialogButton
            text={t('refDialogs.markEntryButton')}
            testId="index-mark"
            onClick={onMark}
          />
        )}
        {pickFile && (
          <DialogButton
            text={t('refDialogs.autoMark')}
            testId="index-automark"
            onClick={() =>
              void pickFile().then((f) => {
                if (!f) return;
                onClose();
                void run({ cmd: 'autoMarkIndex', ...f });
              })
            }
          />
        )}
        <ModifyButton
          page={page}
          id="index"
          title={t('refDialogs.indexStyles')}
          list={[
            ...Array.from({ length: 9 }, (_, i) => ({
              id: `Index${i + 1}`,
              name: t('refDialogs.indexLevel', { n: i + 1 }),
            })),
            { id: 'IndexHeading', name: t('refDialogs.indexHeading') },
          ]}
        />
      </div>
    </>
  );
}

/** There is a table of contents already: in its place, or one more? */
function ReplaceToc({
  onAnswer,
  onClose,
}: {
  onAnswer: (replace: boolean) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  return (
    <Dialog
      open
      dense
      width={360}
      title={t('toc.title')}
      testId="toc-replace"
      onOpenChange={(o) => !o && onClose()}
      footer={
        <DialogButtons
          testId="toc-replace-yes"
          ok={t('toc.yes')}
          onOk={() => onAnswer(true)}
          onCancel={onClose}
        >
          <DialogButton
            text={t('toc.no')}
            testId="toc-replace-no"
            onClick={() => onAnswer(false)}
          />
        </DialogButtons>
      }
    >
      {t('toc.replaceQuestion')}
    </Dialog>
  );
}

/** Table of contents: all the choices, for a new table or for the one there is. */
function ContentsPage(page: PageProps) {
  const { t } = useTranslation();
  const { run, open } = page;
  const [state, setState] = useState<TocState | null>(null);
  const [spec, setSpec] = useState<TocSpec>(DEFAULT);
  const [format, setFormat] = useState<TocFormat>('template');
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
    page.onClose();
    void run({ cmd: 'insertToc', spec: { ...spec, format }, replace });
  };
  useOk(page, 'toc', () => {
    if (!state?.exists) return insert(false);
    open(<ReplaceToc onAnswer={insert} onClose={() => open(null)} />);
  });
  const levels = Math.max(spec.headings ? spec.levels : 1, ...spec.styles.map((s) => s.level));
  const all = Array.from({ length: levels }, (_, i) => i + 1);
  const looks = useStyleLooks(
    run,
    all.map((n) => `TOC${n}`),
    page.version,
  );
  const right = spec.pageNumbers && spec.rightAlign;
  const picture = {
    lines: all.map((n): Line => ({
      text: t('toc.sample', { n }),
      page: spec.pageNumbers ? String(2 * n - 1) : undefined,
      style: `TOC${n}`,
      look: n,
    })),
    looks,
    format,
    leader: right ? spec.leader : null,
    sep: ' ',
  };
  return (
    <>
      <div className={own.columns} data-rule>
        <div className={own.rows}>
          <TablePicture title={t('toc.printPreview')} {...picture} />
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
          <LeaderField
            value={spec.leader}
            onChange={(leader: TocLeader) => set({ leader })}
            disabled={!right}
            testId="toc-leader"
          />
        </div>
        <div className={own.rows}>
          <TablePicture title={t('toc.webPreview')} {...picture} links={spec.links} />
          <DialogCheck
            text={t('toc.links')}
            testId="toc-links"
            checked={spec.links}
            onChange={(links) => set({ links })}
          />
        </div>
      </div>
      <DialogGroup title={t('toc.general')} className={own.general}>
        <FormatField value={format} onChange={setFormat} testId="toc-format" />
        <DialogField text={t('toc.showLevels')} width={72}>
          <Spin
            value={spec.levels}
            unit={COUNT}
            min={1}
            max={9}
            testId="toc-levels"
            onChange={(n) => set({ levels: n, headings: true })}
          />
        </DialogField>
      </DialogGroup>
      <div className={own.corner}>
        <DialogButton
          text={t('toc.options')}
          testId="toc-options-open"
          disabled={!state}
          onClick={() =>
            state &&
            open(
              <TocOptions
                spec={spec}
                state={state}
                onClose={() => open(null)}
                onOk={(s) => {
                  setSpec(s);
                  open(null);
                }}
              />,
            )
          }
        />
        <ModifyButton
          page={page}
          id="toc"
          title={t('toc.stylesTitle')}
          list={Array.from({ length: 9 }, (_, i) => ({
            id: `TOC${i + 1}`,
            name: t('toc.styleN', { n: i + 1 }),
          }))}
        />
      </div>
    </>
  );
}

/** Options… of a table of figures: built from a style, from marked entries, or both. */
function FiguresOptionsDialog({
  run,
  style,
  entries,
  onOk,
  onClose,
}: {
  run: Run;
  style?: string;
  entries?: string;
  onOk: (o: Pick<FiguresOptions, 'style' | 'entries'>) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [styles, setStyles] = useState<string[]>(style ? [style] : []);
  const [on, setOn] = useState({ style: !!style, entries: !!entries });
  const [name, setName] = useState(style ?? '');
  const [letter, setLetter] = useState(entries ?? 'F');
  useEffect(() => {
    let live = true;
    void run({ cmd: 'styleList' }).then((r) => {
      // The field lists names between commas: one with a comma cannot be named.
      const all = (r?.styles ?? [])
        .filter((s) => s.kind === 'paragraph' && !/[,"\\]/.test(s.name))
        .map((s) => s.name);
      if (!live) return;
      setStyles(all);
      setName((n) => n || (all.find((s) => s.toLowerCase() === 'caption') ?? all[0] ?? ''));
    });
    return () => {
      live = false;
    };
  }, [run]);
  return (
    <Dialog
      open
      dense
      width={340}
      title={t('refDialogs.figuresOptions')}
      testId="figures-options"
      onOpenChange={(o) => !o && onClose()}
      footer={
        <DialogButtons
          testId="figures-options-ok"
          onCancel={onClose}
          onOk={() =>
            onOk({
              style: on.style && name ? name : undefined,
              entries: on.entries ? letter : undefined,
            })
          }
        />
      }
    >
      <div className={own.rows}>
        <span>{t('refDialogs.figuresFrom')}</span>
        <div className={own.choice}>
          <DialogCheck
            text={t('refDialogs.fromStyle')}
            testId="figures-from-style"
            checked={on.style}
            onChange={(v) => setOn({ ...on, style: v })}
          />
          <select
            aria-label={t('refDialogs.styleName')}
            data-testid="figures-style"
            disabled={!on.style}
            value={name}
            onChange={(e) => setName(e.target.value)}
          >
            {styles.map((s) => (
              <option key={s} value={s}>
                {s}
              </option>
            ))}
          </select>
        </div>
        <DialogCheck
          text={t('toc.fromEntries')}
          testId="figures-from-entries"
          checked={on.entries}
          onChange={(v) => setOn({ ...on, entries: v })}
        />
        <DialogField text={t('toc.identifier')} width={110}>
          <TableLetter
            value={letter}
            onChange={setLetter}
            disabled={!on.entries}
            testId="figures-letter"
          />
        </DialogField>
      </div>
    </Dialog>
  );
}

/** Table of figures: the captions of one label. */
function FiguresPage(page: PageProps) {
  const { t } = useTranslation();
  const { run, open } = page;
  const [labels, setLabels] = useState(() => [
    t('references.figure'),
    t('references.table'),
    t('references.equation'),
  ]);
  const [o, setO] = useState<FiguresOptions>({
    label: labels[0]!,
    includeLabel: true,
    pageNumbers: true,
    rightAlign: true,
    hyperlinks: true,
  });
  const [leader, setLeader] = useState<Leader>('dot');
  const [format, setFormat] = useState<TocFormat>('template');
  const looks = useStyleLooks(run, ['TableofFigures'], page.version);
  // The labels the document uses, besides the usual ones.
  useEffect(() => {
    let live = true;
    void run({ cmd: 'captionState' }).then((r) => {
      const used = (r?.captions ?? []).map((c) => c.seq);
      if (live) setLabels((l) => [...new Set([...l, ...used])]);
    });
    return () => {
      live = false;
    };
  }, [run]);
  const set = (p: Partial<FiguresOptions>) => setO((x) => ({ ...x, ...p }));
  const right = o.pageNumbers && o.rightAlign;
  const other = !!o.style || !!o.entries;
  useOk(page, 'figures', () => {
    page.onClose();
    void run({
      cmd: 'insertReferenceTable',
      instr: figuresInstr(o),
      leader: right ? leader : undefined,
      format: look(format),
    });
  });
  const picture = {
    lines: [1, 2, 3, 4, 5].map((n): Line => {
      const text = t('refDialogs.sampleCaption');
      return {
        text: o.includeLabel || other ? `${o.label} ${n}: ${text}` : text,
        page: o.pageNumbers ? String(2 * n - 1) : undefined,
        style: 'TableofFigures',
        look: 2,
      };
    }),
    looks,
    format,
    leader: right ? leader : null,
    sep: ' ',
  };
  return (
    <>
      <div className={own.columns} data-rule>
        <div className={own.rows}>
          <TablePicture title={t('toc.printPreview')} {...picture} />
          <DialogCheck
            text={t('toc.pageNumbers')}
            testId="figures-pages"
            checked={o.pageNumbers}
            onChange={(pageNumbers) => set({ pageNumbers })}
          />
          <DialogCheck
            text={t('toc.rightAlign')}
            testId="figures-right"
            checked={o.rightAlign}
            disabled={!o.pageNumbers}
            onChange={(rightAlign) => set({ rightAlign })}
          />
          <LeaderField
            value={leader}
            onChange={setLeader}
            disabled={!right}
            testId="figures-leader"
          />
        </div>
        <div className={own.rows}>
          <TablePicture title={t('toc.webPreview')} {...picture} links={o.hyperlinks} />
          <DialogCheck
            text={t('toc.links')}
            testId="figures-links"
            checked={o.hyperlinks}
            onChange={(hyperlinks) => set({ hyperlinks })}
          />
        </div>
      </div>
      <DialogGroup title={t('toc.general')} className={own.general}>
        <FormatField value={format} onChange={setFormat} testId="figures-format" />
        <DialogField text={t('refDialogs.captionLabel')} width={92}>
          <select
            data-testid="figures-label"
            value={o.label}
            disabled={other}
            onChange={(e) => set({ label: e.target.value })}
          >
            {labels.map((l) => (
              <option key={l} value={l}>
                {l}
              </option>
            ))}
          </select>
        </DialogField>
        <DialogCheck
          text={t('refDialogs.includeLabel')}
          testId="figures-include-label"
          checked={o.includeLabel}
          disabled={other}
          onChange={(includeLabel) => set({ includeLabel })}
        />
      </DialogGroup>
      <div className={own.corner}>
        <DialogButton
          text={t('toc.options')}
          testId="figures-options-open"
          onClick={() =>
            open(
              <FiguresOptionsDialog
                run={run}
                style={o.style}
                entries={o.entries}
                onClose={() => open(null)}
                onOk={(from) => {
                  set(from);
                  open(null);
                }}
              />,
            )
          }
        />
        <ModifyButton
          page={page}
          id="figures"
          title={t('refDialogs.figuresStyles')}
          list={[{ id: 'TableofFigures', name: t('refDialogs.figuresTitle') }]}
        />
      </div>
    </>
  );
}

/** Table of authorities: the marked citations. */
function AuthoritiesPage({ onMark, ...page }: PageProps & { onMark?: () => void }) {
  const { t } = useTranslation();
  const { run } = page;
  const [o, setO] = useState<ToaOptions>({
    category: 0,
    passim: true,
    headings: true,
    rightAlign: true,
    keepFormat: true,
  });
  const [leader, setLeader] = useState<Leader>('dot');
  const [format, setFormat] = useState<TocFormat>('template');
  const looks = useStyleLooks(run, ['TOAHeading', 'TableofAuthorities'], page.version);
  const set = (p: Partial<ToaOptions>) => setO((x) => ({ ...x, ...p }));
  useOk(page, 'toa', () => {
    page.onClose();
    void run({
      cmd: 'insertReferenceTable',
      instr: toaInstr(o),
      leader: o.rightAlign ? leader : undefined,
      format: look(format),
    });
  });
  const entry = { style: 'TableofAuthorities', look: 2 };
  const lines: Line[] = [
    ...(o.headings
      ? [{ text: categoryName(t, o.category || 1), style: 'TOAHeading', look: 1, bold: true }]
      : []),
    { text: t('refDialogs.sampleCase', { n: 1 }), page: '2', ...entry },
    {
      text: t('refDialogs.sampleCase', { n: 2 }),
      page: o.passim ? 'passim' : '1, 3, 4, 6, 9',
      ...entry,
    },
    { text: t('refDialogs.sampleCase', { n: 3 }), page: '5, 8', ...entry },
  ];
  return (
    <>
      <div className={own.columns}>
        <div className={own.rows}>
          <TablePicture
            title={t('toc.printPreview')}
            lines={lines}
            looks={looks}
            format={format}
            leader={o.rightAlign ? leader : null}
          />
          <DialogCheck
            text={t('refDialogs.passim')}
            testId="toa-passim"
            checked={o.passim}
            onChange={(passim) => set({ passim })}
          />
          <DialogCheck
            text={t('refDialogs.keepFormat')}
            testId="toa-keep"
            checked={o.keepFormat}
            onChange={(keepFormat) => set({ keepFormat })}
          />
          <LeaderField
            value={leader}
            onChange={setLeader}
            disabled={!o.rightAlign}
            testId="toa-leader"
          />
          <FormatField value={format} onChange={setFormat} testId="toa-format" />
        </div>
        <div className={own.rows}>
          <DialogField text={t('refDialogs.category')} above>
            <select
              size={8}
              className={own.categories}
              data-testid="toa-category"
              value={o.category}
              onChange={(e) => set({ category: Number(e.target.value) })}
            >
              <option value={0}>{t('refDialogs.allCategories')}</option>
              {Array.from({ length: 16 }, (_, i) => (
                <option key={i} value={i + 1}>
                  {categoryName(t, i + 1)}
                </option>
              ))}
            </select>
          </DialogField>
          <DialogCheck
            text={t('refDialogs.categoryHeadings')}
            testId="toa-headings"
            checked={o.headings}
            onChange={(headings) => set({ headings })}
          />
          <DialogCheck
            text={t('toc.rightAlign')}
            testId="toa-right"
            checked={o.rightAlign}
            onChange={(rightAlign) => set({ rightAlign })}
          />
        </div>
      </div>
      <div className={own.corner}>
        {onMark && (
          <DialogButton
            text={t('refDialogs.markCitationButton')}
            testId="toa-mark"
            onClick={onMark}
          />
        )}
        <ModifyButton
          page={page}
          id="toa"
          title={t('refDialogs.toaStyles')}
          list={[
            { id: 'TableofAuthorities', name: t('refDialogs.toaTitle') },
            { id: 'TOAHeading', name: t('refDialogs.toaHeading') },
          ]}
        />
      </div>
    </>
  );
}

const TITLES: Record<ReferenceTable, string> = {
  index: 'refDialogs.indexTitle',
  toc: 'toc.title',
  figures: 'refDialogs.figuresTitle',
  toa: 'refDialogs.toaTitle',
};

/** The dialog, opened on the page of the command. */
export function ReferenceTablesDialog({
  first,
  run,
  language,
  onClose,
  onMarkEntry,
  onMarkCitation,
  pickFile,
}: {
  first: ReferenceTable;
  run: Run;
  language: string;
  onClose: () => void;
  /** Mark Entry…. */
  onMarkEntry?: () => void;
  /** Mark Citation…. */
  onMarkCitation?: () => void;
  /** Choose the list of AutoMark…: a document, in base64. */
  pickFile?: () => Promise<{ name: string; base64: string } | null>;
}) {
  const { t } = useTranslation();
  const [tab, setTab] = useState(first);
  // A page keeps its choices while another is shown.
  const [seen, setSeen] = useState<readonly ReferenceTable[]>([first]);
  const [over, setOver] = useState<ReactNode>(null);
  const [version, setVersion] = useState(0);
  const ok = useRef<Partial<Record<ReferenceTable, () => void>>>({});
  const page: PageProps = {
    run,
    onOk: (id, f) => {
      ok.current[id] = f;
    },
    onClose,
    version,
    open: (dialog) => {
      setOver(dialog);
      if (!dialog) setVersion((v) => v + 1);
    },
  };
  return (
    <>
      <Dialog
        open
        dense
        width={620}
        title={t(TITLES[tab]).replace('&', '')}
        testId={`${tab}-dialog`}
        onOpenChange={(o) => !o && !over && onClose()}
        footer={
          <DialogButtons testId={`${tab}-ok`} onCancel={onClose} onOk={() => ok.current[tab]?.()} />
        }
      >
        <DialogTabs
          tabs={PAGES.map((id) => ({ id, label: t(`refDialogs.tabs.${id}`) }))}
          value={tab}
          onChange={(id) => {
            setTab(id);
            setSeen((s) => (s.includes(id) ? s : [...s, id]));
          }}
          testId="tables-tab"
          label={t('refDialogs.tables')}
        />
        {PAGES.filter((id) => seen.includes(id)).map((id) => (
          <div
            key={id}
            role="tabpanel"
            aria-label={t(TITLES[id]).replace('&', '')}
            hidden={id !== tab}
            className={own.panel}
          >
            {id === 'index' && (
              <IndexPage {...page} language={language} onMark={onMarkEntry} pickFile={pickFile} />
            )}
            {id === 'toc' && <ContentsPage {...page} />}
            {id === 'figures' && <FiguresPage {...page} />}
            {id === 'toa' && <AuthoritiesPage {...page} onMark={onMarkCitation} />}
          </div>
        ))}
      </Dialog>
      {over}
    </>
  );
}
