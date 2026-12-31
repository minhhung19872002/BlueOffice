/**
 * Table of figures (`TOC \c` / `\a`, ECMA-376 Part 1, §17.16.5.68), index (§17.16.5.29 INDEX) and
 * table of authorities (§17.16.5.67 TOA): a picture of the table, its choices, one of our looks
 * for its styles, and the styles themselves (Modify…).
 */
import { useTranslation } from '@blueoffice/i18n';
import type { EditCommand, EditResult } from '@blueoffice/platform';
import {
  Dialog,
  DialogButton,
  DialogButtons,
  DialogCheck,
  DialogField,
  DialogGroup,
  Spin,
  type SpinUnit,
} from '@blueoffice/ui';
import { useEffect, useState, type CSSProperties, type ReactNode } from 'react';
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
import {
  TOC_FORMATS,
  TableStyles,
  levelCss,
  useTocAccent,
  type TableStyle,
  type TocFormat,
} from './TocDialogs';
import own from './TocDialogs.module.css';

type Run = (cmd: EditCommand) => Promise<EditResult | null>;
type T = ReturnType<typeof useTranslation>['t'];

const COUNT: SpinUnit = { suffix: '', per: 1, step: 1 };
const LEADERS: readonly Leader[] = ['none', 'dot', 'hyphen', 'underscore'];

interface Line {
  text: string;
  page?: string;
  /** Heading of a group. */
  heading?: boolean;
  /** Level of an index entry (1 or 2). */
  level?: number;
}

/** The look of a line (`bo_edit::toc::with_table_format`, in small). */
function lineCss(format: TocFormat, line: Line, accent: string): CSSProperties {
  const css = levelCss(format, line.heading ? 1 : 2, accent);
  const indent = { paddingInlineStart: 12 * ((line.level ?? 1) - 1) };
  if (line.heading) return format === 'template' ? { ...indent, fontWeight: 700 } : css;
  return { ...css, ...indent, fontWeight: 400, fontStyle: 'normal' };
}

/** A picture of the table; `leader` null: the page numbers follow the text. */
function TablePicture({
  lines,
  format,
  leader,
  sep = ', ',
}: {
  lines: Line[];
  format: TocFormat;
  leader: Leader | null;
  /** Between a text and its page numbers when they follow it. */
  sep?: string;
}) {
  const accent = useTocAccent();
  return (
    <span className={`${own.paper} ${own.preview}`} aria-hidden="true" data-look={format}>
      {lines.map((l, i) => (
        <span key={i} className={own.line} style={lineCss(format, l, accent)}>
          <span>{leader === null && l.page ? `${l.text}${sep}${l.page}` : l.text}</span>
          {leader !== null && l.page && (
            <>
              <span className={own.leader} data-leader={leader} />
              <span>{l.page}</span>
            </>
          )}
        </span>
      ))}
    </span>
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
    <DialogField text={t('toc.leader')} width={84}>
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
    <DialogField text={t('toc.formats')} width={84}>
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

/** The frame of the three dialogs: `id` starts the test ids; Modify… lists `list`. */
function TableDialog({
  id,
  title,
  run,
  list,
  onClose,
  onOk,
  buttons,
  children,
}: {
  id: string;
  title: string;
  run: Run;
  list: { title: string; styles: TableStyle[] };
  onClose: () => void;
  onOk: () => void;
  /** Buttons before Modify…. */
  buttons?: ReactNode;
  children: ReactNode;
}) {
  const { t } = useTranslation();
  const [styles, setStyles] = useState(false);
  if (styles)
    return (
      <TableStyles
        run={run}
        title={list.title}
        list={list.styles}
        onClose={() => setStyles(false)}
      />
    );
  return (
    <Dialog
      open
      dense
      width={520}
      title={title}
      testId={`${id}-dialog`}
      onOpenChange={(o) => !o && onClose()}
      footer={<DialogButtons testId={`${id}-ok`} onCancel={onClose} onOk={onOk} />}
    >
      {children}
      <div className={own.actions}>
        {buttons}
        <DialogButton
          text={t('toc.modify')}
          testId={`${id}-modify`}
          onClick={() => setStyles(true)}
        />
      </div>
    </Dialog>
  );
}

const look = (format: TocFormat) => (format === 'template' ? undefined : format);

/** Insert Table of Figures: the captions of one label. */
export function TableOfFiguresDialog({ run, onClose }: { run: Run; onClose: () => void }) {
  const { t } = useTranslation();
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
  const lines = [1, 2, 3, 4, 5].map((n): Line => {
    const text = t('refDialogs.sampleCaption');
    return {
      text: o.includeLabel ? `${o.label} ${n}: ${text}` : text,
      page: o.pageNumbers ? String(2 * n - 1) : undefined,
    };
  });
  return (
    <TableDialog
      id="figures"
      title={t('refDialogs.figuresTitle')}
      run={run}
      list={{
        title: t('refDialogs.figuresStyles'),
        styles: [{ id: 'TableofFigures', name: t('refDialogs.figuresTitle') }],
      }}
      onClose={onClose}
      onOk={() => {
        onClose();
        void run({
          cmd: 'insertReferenceTable',
          instr: figuresInstr(o),
          leader: right ? leader : undefined,
          format: look(format),
        });
      }}
    >
      <div className={own.columns}>
        <DialogGroup title={t('toc.printPreview')}>
          <TablePicture lines={lines} format={format} leader={right ? leader : null} sep=" " />
        </DialogGroup>
        <DialogGroup title={t('toc.webPreview')}>
          <TablePicture
            lines={o.hyperlinks ? lines.map((l) => ({ ...l, page: undefined })) : lines}
            format={format}
            leader={right ? leader : null}
            sep=" "
          />
        </DialogGroup>
        <div className={own.rows}>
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
          <DialogCheck
            text={t('toc.links')}
            testId="figures-links"
            checked={o.hyperlinks}
            onChange={(hyperlinks) => set({ hyperlinks })}
          />
        </div>
      </div>
      <DialogGroup title={t('toc.general')} className={`${own.rows} ${own.apart}`}>
        <FormatField value={format} onChange={setFormat} testId="figures-format" />
        <DialogField text={t('refDialogs.captionLabel')} width={84}>
          <select
            data-testid="figures-label"
            value={o.label}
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
          onChange={(includeLabel) => set({ includeLabel })}
        />
      </DialogGroup>
    </TableDialog>
  );
}

const indexLines = (t: T, runIn: boolean, headings: boolean): Line[] => {
  const w = (k: string) => t(`refDialogs.sampleIndex.${k}`);
  const subs: [string, string][] = [
    [w('sub1'), '3'],
    [w('sub2'), '5'],
  ];
  return [
    ...(headings ? [{ text: w('letter'), heading: true }] : []),
    { text: w('first'), page: '2' },
    ...(runIn
      ? [{ text: `${w('second')}: ${subs.map(([s, p]) => `${s}, ${p}`).join('; ')}` }]
      : [
          { text: w('second'), page: '4' },
          ...subs.map(([text, page]) => ({ text, page, level: 2 })),
        ]),
    { text: w('third'), page: '7' },
  ];
};

/** Insert Index: the marked entries. */
export function IndexDialog({
  run,
  language,
  onClose,
  onMark,
  pickFile,
}: {
  run: Run;
  language: string;
  onClose: () => void;
  /** Mark Entry…. */
  onMark?: () => void;
  /** Choose the list of AutoMark…: a document, in base64. */
  pickFile?: () => Promise<{ name: string; base64: string } | null>;
}) {
  const { t } = useTranslation();
  const [o, setO] = useState<IndexOptions>({
    columns: 2,
    runIn: false,
    rightAlign: false,
    headings: true,
    language: language.startsWith('vi') ? 'vi' : 'en',
  });
  const [leader, setLeader] = useState<Leader>('dot');
  const [format, setFormat] = useState<TocFormat>('template');
  const set = (p: Partial<IndexOptions>) => setO((x) => ({ ...x, ...p }));
  const right = o.rightAlign && !o.runIn;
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
    <TableDialog
      id="index"
      title={t('refDialogs.indexTitle')}
      run={run}
      list={{
        title: t('refDialogs.indexStyles'),
        styles: [
          ...Array.from({ length: 9 }, (_, i) => ({
            id: `Index${i + 1}`,
            name: t('refDialogs.indexLevel', { n: i + 1 }),
          })),
          { id: 'IndexHeading', name: t('refDialogs.indexHeading') },
        ],
      }}
      onClose={onClose}
      onOk={() => {
        onClose();
        void run({
          cmd: 'insertReferenceTable',
          instr: indexInstr(o),
          leader: right ? leader : undefined,
          columns: Math.max(1, Math.min(4, Math.round(o.columns))),
          format: look(format),
        });
      }}
      buttons={
        <>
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
        </>
      }
    >
      <div className={own.columns}>
        <DialogGroup title={t('toc.printPreview')}>
          <TablePicture
            lines={indexLines(t, o.runIn, o.headings)}
            format={format}
            leader={right ? leader : null}
          />
        </DialogGroup>
        <div className={own.rows} role="radiogroup" aria-label={t('refDialogs.layout')}>
          {type(false, t('refDialogs.indented'), 'index-indented')}
          {type(true, t('refDialogs.runIn'), 'index-run-in')}
          <DialogField text={t('refDialogs.columns')} width={84}>
            <Spin
              value={o.columns}
              unit={COUNT}
              min={1}
              max={4}
              testId="index-columns"
              onChange={(columns) => set({ columns })}
            />
          </DialogField>
          <DialogField text={t('refDialogs.language')} width={84}>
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
        <div className={own.rows}>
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
        </div>
        <div className={own.rows}>
          <DialogCheck
            text={t('refDialogs.headings')}
            testId="index-headings"
            checked={o.headings}
            onChange={(headings) => set({ headings })}
          />
          <FormatField value={format} onChange={setFormat} testId="index-format" />
        </div>
      </div>
    </TableDialog>
  );
}

/** Insert Table of Authorities: the marked citations. */
export function AuthoritiesDialog({
  run,
  onClose,
  onMark,
}: {
  run: Run;
  onClose: () => void;
  /** Mark Citation…. */
  onMark?: () => void;
}) {
  const { t } = useTranslation();
  const [o, setO] = useState<ToaOptions>({
    category: 0,
    passim: true,
    headings: true,
    rightAlign: true,
  });
  const [leader, setLeader] = useState<Leader>('dot');
  const [format, setFormat] = useState<TocFormat>('template');
  const set = (p: Partial<ToaOptions>) => setO((x) => ({ ...x, ...p }));
  const lines: Line[] = [
    ...(o.headings ? [{ text: categoryName(t, o.category || 1), heading: true }] : []),
    { text: t('refDialogs.sampleCase', { n: 1 }), page: '2' },
    { text: t('refDialogs.sampleCase', { n: 2 }), page: o.passim ? 'passim' : '1, 3, 4, 6, 9' },
    { text: t('refDialogs.sampleCase', { n: 3 }), page: '5, 8' },
  ];
  return (
    <TableDialog
      id="toa"
      title={t('refDialogs.toaTitle')}
      run={run}
      list={{
        title: t('refDialogs.toaStyles'),
        styles: [
          { id: 'TableofAuthorities', name: t('refDialogs.toaTitle') },
          { id: 'TOAHeading', name: t('refDialogs.toaHeading') },
        ],
      }}
      onClose={onClose}
      onOk={() => {
        onClose();
        void run({
          cmd: 'insertReferenceTable',
          instr: toaInstr(o),
          leader: o.rightAlign ? leader : undefined,
          format: look(format),
        });
      }}
      buttons={
        onMark && (
          <DialogButton
            text={t('refDialogs.markCitationButton')}
            testId="toa-mark"
            onClick={onMark}
          />
        )
      }
    >
      <div className={own.columns}>
        <DialogGroup title={t('toc.printPreview')}>
          <TablePicture lines={lines} format={format} leader={o.rightAlign ? leader : null} />
        </DialogGroup>
        <DialogField text={t('refDialogs.category')} above>
          <select
            size={7}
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
        <div className={own.rows}>
          <DialogCheck
            text={t('toc.rightAlign')}
            testId="toa-right"
            checked={o.rightAlign}
            onChange={(rightAlign) => set({ rightAlign })}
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
          <DialogCheck
            text={t('refDialogs.passim')}
            testId="toa-passim"
            checked={o.passim}
            onChange={(passim) => set({ passim })}
          />
          <DialogCheck
            text={t('refDialogs.categoryHeadings')}
            testId="toa-headings"
            checked={o.headings}
            onChange={(headings) => set({ headings })}
          />
        </div>
      </div>
    </TableDialog>
  );
}
