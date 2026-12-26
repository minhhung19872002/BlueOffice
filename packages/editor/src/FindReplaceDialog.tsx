/**
 * Find and Replace (Ctrl+H, Advanced Find, Go To Ctrl+G): a window beside the text, which can
 * be edited while it is open. Find what, Replace with and Go To are its three pages.
 */
import { useTranslation } from '@blueoffice/i18n';
import type {
  DocStyleEntry,
  EditCommand,
  EditResult,
  FindFormat,
  FindMatch,
  FindOptions,
  Pos,
} from '@blueoffice/platform';
import {
  accelText,
  Dialog,
  DialogButton,
  DialogButtons,
  DialogCheck,
  DialogField,
  DialogGroup,
  dialogKeyDown,
  DialogTabs,
} from '@blueoffice/ui';
import { useEffect, useRef, useState } from 'react';
import { colorTextName } from './DocColorPalette';
import { ColorDrop } from './dialogControls';
import own from './dialogControls.module.css';
import { FONT_SIZES } from './FontControls';
import { GO_TO_KINDS, goToTarget, type GoToKind, type GoToSources } from './goTo';

/** Special characters of the Special list (`replaceOnly`: only in "Replace with", `findOnly`: only in "Find what"). */
export const FIND_SPECIALS: { code: string; key: string; replaceOnly?: true; findOnly?: true }[] = [
  { code: '^p', key: 'paragraph' },
  { code: '^t', key: 'tab' },
  { code: '^l', key: 'lineBreak' },
  { code: '^m', key: 'pageBreak' },
  { code: '^n', key: 'columnBreak' },
  { code: '^#', key: 'digit', findOnly: true },
  { code: '^$', key: 'letter', findOnly: true },
  { code: '^?', key: 'anyChar', findOnly: true },
  { code: '^w', key: 'whiteSpace', findOnly: true },
  { code: '^s', key: 'nbsp' },
  { code: '^~', key: 'nbHyphen' },
  { code: '^-', key: 'softHyphen' },
  { code: '^+', key: 'emDash' },
  { code: '^=', key: 'enDash' },
  { code: '^%', key: 'sectionSign' },
  { code: '^v', key: 'paragraphSign' },
  { code: '^f', key: 'footnote', findOnly: true },
  { code: '^e', key: 'endnote', findOnly: true },
  { code: '^d', key: 'field', findOnly: true },
  { code: '^g', key: 'graphic', findOnly: true },
  { code: '^^', key: 'caret' },
  { code: '^&', key: 'found', replaceOnly: true },
];

export type FindTab = 'find' | 'replace' | 'goTo';
type Direction = 'down' | 'up' | 'all';

/** Options by column of the More part. */
const LEFT_OPTIONS = ['matchCase', 'wholeWord', 'wildcards', 'soundsLike', 'wordForms'] as const;
const RIGHT_OPTIONS = [
  'matchPrefix',
  'matchSuffix',
  'ignorePunctuation',
  'ignoreSpace',
  'regex',
] as const;
/** Ways of reading the query: one at a time. */
const EXCLUSIVE = ['wildcards', 'soundsLike', 'wordForms', 'regex'] as const;

/** The options after a press on `k`. */
export function toggleFindOption(opts: FindOptions, k: keyof FindOptions): FindOptions {
  const next = { ...opts, [k]: !opts[k] };
  if (next[k] && (EXCLUSIVE as readonly string[]).includes(k)) {
    for (const other of EXCLUSIVE) if (other !== k && next[other]) next[other] = false;
  }
  return next;
}

/** The match a search goes to: after (or before) the caret, or null at the end without `wrap`. */
export function nextMatch(
  matches: readonly FindMatch[],
  index: number,
  caret: Pos | null,
  direction: Direction,
): number | null {
  if (matches.length === 0) return null;
  const up = direction === 'up';
  let i: number;
  if (index >= 0 && index < matches.length) i = up ? index - 1 : index + 1;
  else if (!caret) i = up ? matches.length - 1 : 0;
  else if (up) {
    i = -1;
    matches.forEach((m, k) => {
      if (m.p < caret.p || (m.p === caret.p && m.end <= caret.o)) i = k;
    });
  } else {
    i = matches.findIndex((m) => m.p > caret.p || (m.p === caret.p && m.start >= caret.o));
    if (i < 0) i = matches.length;
  }
  if (i >= 0 && i < matches.length) return i;
  // Past the end: from the other end of the document.
  return up ? matches.length - 1 : 0;
}

export function FindReplaceDialog({
  run,
  tab,
  onTab,
  onClose,
  onClearHighlights,
  caret,
  fonts = [],
  loadStyles,
  goTo,
}: {
  run: (cmd: EditCommand) => Promise<EditResult | null>;
  tab: FindTab;
  onTab?: (tab: FindTab) => void;
  onClose: () => void;
  /** Remove the "highlight all" boxes from the document view. */
  onClearHighlights?: () => void;
  /** Where a new search starts. */
  caret?: () => Pos | null;
  /** Fonts and styles offered by Format…. */
  fonts?: string[];
  loadStyles?: () => Promise<DocStyleEntry[] | null>;
  goTo?: { sources: (kind: GoToKind) => Promise<GoToSources>; onGo: (pos: Pos) => void };
}) {
  const { t } = useTranslation();
  const replace = tab === 'replace';
  const [query, setQuery] = useState('');
  const [with_, setWith] = useState('');
  const [opts, setOpts] = useState<FindOptions>({});
  const [direction, setDirection] = useState<Direction>('all');
  const [formats, setFormats] = useState<{ query: FindFormat; with: FindFormat }>({
    query: {},
    with: {},
  });
  const [matches, setMatches] = useState<FindMatch[]>([]);
  const [index, setIndex] = useState(-1);
  const [message, setMessage] = useState('');
  const [highlight, setHighlight] = useState(false);
  const [more, setMore] = useState(false);
  const [picking, setPicking] = useState(false);
  const [field, setField] = useState<'query' | 'with'>('query');
  const box = useRef<HTMLDivElement>(null);
  /** The box Format… and Special act on. */
  const target = replace ? field : 'query';

  // Highlights go away with the window (the latest callback, whatever the parent passed).
  const clearRef = useRef(onClearHighlights);
  useEffect(() => {
    clearRef.current = onClearHighlights;
  }, [onClearHighlights]);
  useEffect(() => () => clearRef.current?.(), []);
  const [styles, setStyles] = useState<DocStyleEntry[]>([]);
  useEffect(() => {
    if (!picking || styles.length > 0) return;
    void loadStyles?.().then((s) => s && setStyles(s));
  }, [picking, styles.length, loadStyles]);
  // The first box of the page has the keyboard.
  useEffect(() => {
    const el = box.current?.querySelector<HTMLInputElement>('[data-autofocus]');
    el?.focus();
    el?.select?.();
  }, [tab]);

  const some = (f: FindFormat) => (Object.keys(f).length > 0 ? f : undefined);
  const search = async (hl = highlight): Promise<FindMatch[]> => {
    const format = some(formats.query);
    const r = await run({
      cmd: 'find',
      query,
      options: opts,
      ...(format ? { format } : {}),
      ...(hl ? { highlight: true } : {}),
    });
    if (r?.error) setMessage(t('find.invalid'));
    const m = r?.matches ?? [];
    setMatches(m);
    if (!r?.error) setMessage(m.length ? t('find.count', { count: m.length }) : t('find.none'));
    return m;
  };

  const toggleHighlight = async () => {
    if (highlight) {
      setHighlight(false);
      onClearHighlights?.();
      return;
    }
    setHighlight(true);
    const m = await search(true);
    if (m.length) setMessage(t('find.highlighted', { count: m.length }));
  };

  const restart = () => setIndex(-1);
  const insertSpecial = (code: string) => {
    if (target === 'with') setWith(with_ + code);
    else {
      setQuery(query + code);
      restart();
    }
  };

  const next = async (from = index) => {
    const m = await search();
    const i = nextMatch(m, from, caret?.() ?? null, direction);
    if (i === null) return;
    setIndex(i);
    await run({ cmd: 'selectMatch', match: m[i]! });
  };

  const replaceOne = async () => {
    const m = matches[index];
    if (!m) return next();
    const replaceFormat = some(formats.with);
    await run({
      cmd: 'replace',
      match: m,
      with: with_,
      query,
      options: opts,
      ...(replaceFormat ? { replaceFormat } : {}),
    });
    // The match is gone from the list: the one after it has its number now.
    await next(direction === 'up' ? index : index - 1);
  };

  const replaceAll = async () => {
    const format = some(formats.query);
    const replaceFormat = some(formats.with);
    const r = await run({
      cmd: 'replaceAll',
      query,
      options: opts,
      with: with_,
      ...(format ? { format } : {}),
      ...(replaceFormat ? { replaceFormat } : {}),
    });
    if (highlight) await search(true);
    setMessage(t('find.replaced', { count: r?.count ?? 0 }));
    setMatches([]);
    restart();
  };

  const describe = (f: FindFormat) => describeFormat(f, t, styles);
  const optionLine = [
    ...(direction === 'all' ? [] : [t(`dlg.find.directions.${direction}`)]),
    ...[...LEFT_OPTIONS, ...RIGHT_OPTIONS]
      .filter((k) => opts[k])
      .map((k) => accelText(t(`dlg.find.${k}`))),
  ].join(', ');

  const text = (
    which: 'query' | 'with',
    label: string,
    value: string,
    set: (v: string) => void,
    testId: string,
  ) => (
    <>
      <DialogField text={t(label)} width={92}>
        <input
          type="text"
          style={{ flex: 1 }}
          autoComplete="off"
          data-testid={testId}
          data-autofocus={which === 'query' || undefined}
          value={value}
          onFocus={() => setField(which)}
          onChange={(e) => set(e.target.value)}
        />
      </DialogField>
      {some(formats[which]) && (
        <div className={own.note} style={{ paddingLeft: 100 }} data-testid={`${testId}-format`}>
          {t('dlg.find.formatLine')} {describe(formats[which])}
        </div>
      )}
    </>
  );
  const option = (k: keyof FindOptions) => (
    <DialogCheck
      key={k}
      text={t(`dlg.find.${k}`)}
      testId={`find-${k}`}
      checked={!!opts[k]}
      // Wildcard search is always case-sensitive and never whole-word.
      disabled={
        !!opts.wildcards && k !== 'wildcards' && !(EXCLUSIVE as readonly string[]).includes(k)
      }
      onChange={() => {
        setOpts((o) => toggleFindOption(o, k));
        restart();
      }}
    />
  );

  return (
    <div
      ref={box}
      className={own.window}
      role="dialog"
      aria-label={t(tab === 'goTo' ? 'goTo.title' : replace ? 'find.replaceTitle' : 'find.title')}
      data-testid={tab === 'goTo' ? 'go-to-dialog' : 'find-dialog'}
      onKeyDown={(e) => {
        // Not the keys of the Format dialog, which come through the React tree.
        if (!e.currentTarget.contains(e.target as Node)) return;
        if (e.key === 'Escape' && !e.defaultPrevented) {
          e.preventDefault();
          e.stopPropagation();
          onClose();
          return;
        }
        dialogKeyDown(e);
        // Shortcuts of the document stay out of the window's boxes.
        if (e.key === 'Enter') e.stopPropagation();
      }}
    >
      <div className={own.windowTitle} onPointerDown={(e) => moveWindow(e, box.current)}>
        <span>{t('dlg.find.title')}</span>
        <button type="button" aria-label={t('host.close')} onClick={onClose}>
          <svg viewBox="0 0 10 10" width="10" height="10" aria-hidden="true">
            <path d="m.5.5 9 9m0-9-9 9" stroke="currentColor" fill="none" />
          </svg>
        </button>
      </div>
      <DialogTabs
        label={t('dlg.find.title')}
        testId="find-tab"
        value={tab}
        onChange={(k) => onTab?.(k)}
        tabs={(goTo ? (['find', 'replace', 'goTo'] as const) : (['find', 'replace'] as const)).map(
          (id) => ({ id, label: t(`dlg.find.tabs.${id}`) }),
        )}
      />
      {tab === 'goTo' && goTo ? (
        <GoToPage {...goTo} onClose={onClose} />
      ) : (
        <div role="tabpanel" className={own.page}>
          {text(
            'query',
            'dlg.find.what',
            query,
            (v) => {
              setQuery(v);
              restart();
            },
            'find-query',
          )}
          {optionLine && (
            <div className={own.note} style={{ paddingLeft: 100 }} data-testid="find-options">
              {t('dlg.find.optionsLine')} {optionLine}
            </div>
          )}
          {replace && text('with', 'dlg.find.with', with_, setWith, 'find-replace')}
          <span className={own.note} role="status" data-testid="find-message">
            {message}
          </span>
          <DialogButtons
            testId="find-next"
            ok={t('dlg.find.next')}
            cancel={t('dlg.cancel')}
            onOk={() => void next()}
            onCancel={onClose}
          >
            <DialogButton
              text={t(more ? 'dlg.find.less' : 'dlg.find.more')}
              testId="find-more"
              onClick={() => setMore((m) => !m)}
            />
            <span style={{ flex: 1000 }} />
            {replace ? (
              <>
                <DialogButton
                  text={t('dlg.find.replace')}
                  testId="find-replace-one"
                  onClick={() => void replaceOne()}
                />
                <DialogButton
                  text={t('dlg.find.replaceAll')}
                  testId="find-replace-all"
                  onClick={() => void replaceAll()}
                />
              </>
            ) : (
              <button
                type="button"
                className={own.toggle}
                data-testid="find-highlight-all"
                aria-pressed={highlight}
                onClick={() => void toggleHighlight()}
              >
                {t('find.highlightAll')}
              </button>
            )}
          </DialogButtons>
          {more && (
            <>
              <DialogGroup title={t('dlg.find.searchOptions')}>
                <DialogField text={t('dlg.find.search')}>
                  <select
                    data-testid="find-direction"
                    style={{ flex: 'none', width: 90 }}
                    value={direction}
                    onChange={(e) => setDirection(e.target.value as Direction)}
                  >
                    {(['down', 'up', 'all'] as const).map((d) => (
                      <option key={d} value={d}>
                        {t(`dlg.find.directions.${d}`)}
                      </option>
                    ))}
                  </select>
                </DialogField>
                <div className={own.columns}>
                  <div className={own.stack} style={{ gap: 0, width: 300 }}>
                    {LEFT_OPTIONS.map(option)}
                  </div>
                  <div className={own.stack} style={{ gap: 0 }}>
                    {RIGHT_OPTIONS.map(option)}
                  </div>
                </div>
              </DialogGroup>
              <DialogGroup
                title={t(target === 'with' ? 'dlg.find.replacePart' : 'dlg.find.findPart')}
              >
                <div className={own.columns} style={{ gap: 8 }}>
                  <DialogButton
                    text={t('dlg.find.format')}
                    testId="find-format"
                    onClick={() => setPicking(true)}
                  />
                  <DialogField text={t('dlg.find.special')}>
                    <select
                      data-testid="find-special"
                      value=""
                      onChange={(e) => {
                        if (e.target.value) insertSpecial(e.target.value);
                      }}
                    >
                      <option value="" />
                      {FIND_SPECIALS.filter(
                        (s) => !(target === 'with' ? s.findOnly : s.replaceOnly),
                      ).map((s) => (
                        <option key={s.code} value={s.code}>
                          {t(`find.sp.${s.key}`)}
                        </option>
                      ))}
                    </select>
                  </DialogField>
                  {some(formats[target]) && (
                    <DialogButton
                      text={t('dlg.find.noFormat')}
                      testId="find-no-format"
                      onClick={() => {
                        setFormats((f) => ({ ...f, [target]: {} }));
                        restart();
                      }}
                    />
                  )}
                </div>
              </DialogGroup>
            </>
          )}
        </div>
      )}
      {picking && (
        <FormatPick
          value={formats[target]}
          fonts={fonts}
          styles={styles}
          onOk={(f) => {
            setFormats((s) => ({ ...s, [target]: f }));
            restart();
          }}
          onClose={() => setPicking(false)}
        />
      )}
    </div>
  );
}

/** Drag the window by its title. */
function moveWindow(e: React.PointerEvent, el: HTMLElement | null): void {
  if (!el || e.button !== 0 || (e.target as HTMLElement).closest('button')) return;
  const area = el.offsetParent?.getBoundingClientRect();
  const at = el.getBoundingClientRect();
  if (!area) return;
  const dx = e.clientX - at.left;
  const dy = e.clientY - at.top;
  const move = (m: PointerEvent) => {
    const x = Math.min(area.width - 60, Math.max(60 - at.width, m.clientX - dx - area.left));
    const y = Math.min(area.height - 30, Math.max(0, m.clientY - dy - area.top));
    el.style.left = `${x}px`;
    el.style.top = `${y}px`;
    el.style.right = 'auto';
  };
  const up = () => {
    window.removeEventListener('pointermove', move);
    window.removeEventListener('pointerup', up);
  };
  window.addEventListener('pointermove', move);
  window.addEventListener('pointerup', up);
}

type Translate = (key: string, values?: Record<string, unknown>) => string;

/** `Font: Arial, 14 pt, Bold, Not Italic`, as shown under the box. */
export function describeFormat(
  f: FindFormat,
  t: Translate,
  styles: readonly DocStyleEntry[] = [],
): string {
  const flag = (k: string, v: unknown) =>
    v ? t(`dlg.find.flags.${k}`) : t('dlg.find.not', { what: t(`dlg.find.flags.${k}`) });
  return Object.entries(f)
    .map(([k, v]) => {
      switch (k) {
        case 'font':
          return t('dlg.find.fontIs', { font: v });
        case 'size':
          return `${Number(v) / 2} pt`;
        case 'color':
          return t('dlg.find.colorIs', { color: colorTextName(String(v), t) });
        case 'align':
          return t(`dlg.para.align.${v}`);
        case 'style':
          return t('dlg.find.styleIs', { style: styles.find((s) => s.id === v)?.name ?? v });
        default:
          return flag(k, v);
      }
    })
    .join(', ');
}

const FLAGS = [
  'bold',
  'italic',
  'underline',
  'strike',
  'doubleStrike',
  'superscript',
  'subscript',
  'smallCaps',
  'caps',
  'hidden',
  'highlight',
] as const;

/** Format…: the formatting to look for, or to give to the replacement. */
function FormatPick({
  value,
  fonts,
  styles,
  onOk,
  onClose,
}: {
  value: FindFormat;
  fonts: string[];
  styles: DocStyleEntry[];
  onOk: (f: FindFormat) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [f, setF] = useState<FindFormat>(value);
  /** An empty choice takes the field out. */
  const set = (k: string, v: string | number | boolean | null) =>
    setF((s) => {
      const next = { ...s };
      if (v === null || v === '') delete next[k];
      else next[k] = v;
      return next;
    });
  const select = (
    k: string,
    label: string,
    options: readonly (readonly [string, string])[],
    parse: (v: string) => string | number | boolean = (v) => v,
  ) => (
    <DialogField key={k} text={label} width={104}>
      <select
        data-testid={`find-format-${k}`}
        value={f[k] === undefined ? '' : String(f[k])}
        onChange={(e) => set(k, e.target.value === '' ? null : parse(e.target.value))}
      >
        <option value="">{t('dlg.find.any')}</option>
        {options.map(([v, name]) => (
          <option key={v} value={v}>
            {name}
          </option>
        ))}
      </select>
    </DialogField>
  );
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('dlg.find.formatTitle')}
      testId="find-format-dialog"
      width={520}
      footer={
        <DialogButtons
          testId="find-format-ok"
          ok={t('dlg.ok')}
          cancel={t('dlg.cancel')}
          onCancel={onClose}
          onOk={() => {
            onOk(f);
            onClose();
          }}
        />
      }
    >
      <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: '6px 18px' }}>
        {select(
          'font',
          t('dlg.font.font'),
          fonts.map((n) => [n, n] as const),
        )}
        {select(
          'size',
          t('dlg.font.size'),
          FONT_SIZES.map((n) => [String(n * 2), String(n)] as const),
          Number,
        )}
        {select(
          'style',
          t('dlg.find.style'),
          styles.map((s) => [s.id, s.name] as const),
        )}
        {select(
          'align',
          t('dlg.para.alignment'),
          (['left', 'center', 'right', 'both'] as const).map(
            (a) => [a, t(`dlg.para.align.${a}`)] as const,
          ),
        )}
        <DialogField text={t('dlg.font.color')} width={104}>
          <ColorDrop
            testId="find-format-color"
            label={accelText(t('dlg.font.color'))}
            value={(f.color as string | undefined) ?? null}
            onChange={(c) => set('color', c)}
          />
        </DialogField>
        {FLAGS.map((k) =>
          select(
            k,
            t(`dlg.find.flags.${k}`),
            [
              ['true', t('dlg.find.yes')],
              ['false', t('dlg.find.no')],
            ],
            (v) => v === 'true',
          ),
        )}
      </div>
    </Dialog>
  );
}

/** Go To: an item of the chosen kind by number or step, a bookmark also by name. */
function GoToPage({
  sources,
  onGo,
  onClose,
}: {
  sources: (kind: GoToKind) => Promise<GoToSources>;
  onGo: (pos: Pos) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [kind, setKind] = useState<GoToKind>('page');
  const [input, setInput] = useState('');
  const [missing, setMissing] = useState(false);
  const go = async (step: 1 | -1 | 0) => {
    const pos = goToTarget(kind, input, step, await sources(kind));
    setMissing(pos === null);
    if (pos) onGo(pos);
  };
  const empty = input.trim() === '';
  return (
    <div role="tabpanel" className={own.page}>
      <div className={own.columns}>
        <DialogField text={t('dlg.find.goToWhat')} above>
          <select
            data-testid="go-to-kind"
            size={6}
            style={{ width: 130 }}
            value={kind}
            onChange={(e) => {
              setKind(e.target.value as GoToKind);
              setMissing(false);
            }}
          >
            {GO_TO_KINDS.map((k) => (
              <option key={k} value={k}>
                {t(`goTo.kinds.${k}`)}
              </option>
            ))}
          </select>
        </DialogField>
        <div className={`${own.stack} ${own.grow}`}>
          <DialogField
            text={t('dlg.find.enter', { kind: t(`goTo.kinds.${kind}`).toLocaleLowerCase() })}
            above
          >
            <input
              type="text"
              data-testid="go-to-input"
              data-autofocus
              value={input}
              onChange={(e) => {
                setInput(e.target.value);
                setMissing(false);
              }}
            />
          </DialogField>
          <span className={own.note}>{t('goTo.hint')}</span>
          <span className={own.note} role="status">
            {missing && <span data-testid="go-to-missing">{t('goTo.none')}</span>}
          </span>
        </div>
      </div>
      <DialogButtons
        testId="go-to-next"
        ok={t(empty ? 'dlg.find.goNext' : 'dlg.find.goTo')}
        cancel={t('goTo.close')}
        onOk={() => void go(empty ? 1 : 0)}
        onCancel={onClose}
      >
        <DialogButton
          text={t('dlg.find.goPrevious')}
          testId="go-to-previous"
          disabled={!empty}
          onClick={() => void go(-1)}
        />
      </DialogButtons>
    </div>
  );
}
