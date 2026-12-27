/**
 * Borders and Shading (Home › Borders ▾, Table Design, Design › Page Borders): the borders of
 * the paragraphs, the text, the table or its cells (§17.3.1.24 pBdr, §17.3.2.4 bdr, §17.4.38
 * tblBorders), the page borders (§17.6.10 pgBorders) and the fill (§17.3.1.31 shd). Each page
 * that was changed is sent; together they are one undo step.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { BorderPen, DesignState, EditCommand, PageBordersSpec } from '@blueoffice/platform';
import {
  Accel,
  accelText,
  Dialog,
  DialogButton,
  DialogButtons,
  DialogCheck,
  DialogField,
  DialogGroup,
  DialogPicks,
  DialogTabs,
  Spin,
  type SpinUnit,
} from '@blueoffice/ui';
import { useEffect, useState, type CSSProperties, type ReactNode, type MouseEvent } from 'react';
import { cssColor } from './DocColorPalette';
import { ColorDrop, LineList, sendSteps, type Run, type RunSteps } from './dialogControls';
import own from './dialogControls.module.css';
import {
  ART_STYLES,
  BorderPreview,
  bordersCommand,
  type PageBorderApply,
} from './PageBackgroundDialogs';

export type BorderSetting = 'none' | 'box' | 'shadow' | 'threeD' | 'all' | 'grid' | 'custom';
export type BorderEdge = 'top' | 'bottom' | 'left' | 'right' | 'between' | 'insideV';
export type BorderLines = Record<BorderEdge, BorderPen | null>;

/** Line widths in eighths of a point (§17.3.4 sz): ¼ … 6 pt. */
const WIDTHS = [2, 4, 6, 8, 12, 18, 24, 36, 48];
const OUTER: BorderEdge[] = ['top', 'bottom', 'left', 'right'];
const NO_LINES: BorderLines = {
  top: null,
  bottom: null,
  left: null,
  right: null,
  between: null,
  insideV: null,
};
const PARA_SETTINGS: BorderSetting[] = ['none', 'box', 'shadow', 'threeD', 'custom'];
const TABLE_SETTINGS: BorderSetting[] = ['none', 'box', 'all', 'grid', 'custom'];
const POINTS: SpinUnit = { suffix: ' pt', per: 1, step: 1 };

/** Shading patterns (§17.18.78 ST_Shd) in the order of the list. */
const PATTERNS = [
  'clear',
  'solid',
  ...[
    5, 10, 12, 15, 20, 25, 30, 35, 37, 40, 45, 50, 55, 60, 62, 65, 70, 75, 80, 85, 87, 90, 95,
  ].map((n) => `pct${n}`),
  'horzStripe',
  'vertStripe',
  'reverseDiagStripe',
  'diagStripe',
  'horzCross',
  'diagCross',
  'thinHorzStripe',
  'thinVertStripe',
  'thinReverseDiagStripe',
  'thinDiagStripe',
  'thinHorzCross',
  'thinDiagCross',
];

/** The lines a setting draws with `pen`; Custom keeps the lines there are. */
export function settingLines(
  setting: BorderSetting,
  pen: BorderPen,
  now: BorderLines = NO_LINES,
): BorderLines {
  if (setting === 'none') return NO_LINES;
  if (setting === 'custom') return now;
  const p: BorderPen =
    setting === 'shadow'
      ? { ...pen, shadow: true }
      : setting === 'threeD'
        ? { ...pen, frame: true }
        : pen;
  // Grid: the pen around, plain thin lines inside.
  const inside =
    setting === 'all' ? p : setting === 'grid' ? { style: 'single', size: 4, color: null } : null;
  return { top: p, bottom: p, left: p, right: p, between: inside, insideV: inside };
}

const css = (p: BorderPen | null): string => {
  if (!p) return '1px dashed transparent';
  const kind = /^(double|triple|thin|thick.)/.test(p.style)
    ? 'double'
    : p.style === 'dotted'
      ? 'dotted'
      : /dash/i.test(p.style)
        ? 'dashed'
        : 'solid';
  const px = Math.max(
    kind === 'double' ? 3 : 1,
    Math.round(p.size / (p.style === 'thick' ? 3 : 6)),
  );
  return `${px}px ${kind} ${cssColor(p.color, '#000000')}`;
};

/** Pictures of the settings. */
function SettingPicture({ id }: { id: BorderSetting }) {
  const box = id === 'none' ? { stroke: '#b0b0b0', strokeDasharray: '1 2' } : { stroke: '#000' };
  return (
    <svg viewBox="0 0 30 30" width="30" height="30">
      {id === 'shadow' && <path d="M7 27h20V7" fill="none" stroke="#555" strokeWidth="3" />}
      {id === 'threeD' && <path d="M4 26h22V4" fill="none" stroke="#888" strokeWidth="2" />}
      <rect
        x="4"
        y="4"
        width="21"
        height="21"
        fill="none"
        strokeWidth={id === 'grid' ? 2.5 : 1.2}
        {...box}
      />
      {(id === 'all' || id === 'grid') && <path d="M14.5 4v21M4 14.5h21" stroke="#000" />}
      {id === 'custom' ? (
        <path d="M9 10h11M9 14.5h11M9 19h6" stroke="#1A5FCC" strokeDasharray="4 1.5" />
      ) : (
        id !== 'all' && id !== 'grid' && <path d="M8 10h13M8 14.5h13M8 19h13" stroke="#999" />
      )}
    </svg>
  );
}

/** The picture of one side (a square with that line drawn). */
function EdgeIcon({ edge }: { edge: BorderEdge }) {
  const line = {
    top: 'M3 3h14',
    bottom: 'M3 17h14',
    left: 'M3 3v14',
    right: 'M17 3v14',
    between: 'M3 10h14',
    insideV: 'M10 3v14',
  }[edge];
  return (
    <svg viewBox="0 0 20 20" width="20" height="20" aria-hidden="true">
      <path d="M3 3h14v14H3zM10 3v14M3 10h14" fill="none" stroke="#a0a0a0" strokeDasharray="1 2" />
      <path d={line} stroke="currentColor" strokeWidth="2" />
    </svg>
  );
}

/**
 * The picture of the borders with the buttons of its sides: a press on a side of the picture
 * does what its button does.
 */
function EdgeFrame({
  edges,
  pressed,
  onEdge,
  edgeId,
  children,
}: {
  edges: BorderEdge[];
  pressed: (e: BorderEdge) => boolean;
  onEdge: (e: BorderEdge) => void;
  edgeId: (e: BorderEdge) => string;
  children: ReactNode;
}) {
  const { t } = useTranslation();
  const buttons = (which: BorderEdge[]) =>
    which
      .filter((e) => edges.includes(e))
      .map((e) => (
        <button
          key={e}
          type="button"
          className={own.edgeButton}
          aria-label={t(`dlg.borders.edges.${e}`)}
          title={t(`dlg.borders.edges.${e}`)}
          aria-pressed={pressed(e)}
          data-testid={edgeId(e)}
          onClick={() => onEdge(e)}
        >
          <EdgeIcon edge={e} />
        </button>
      ));
  const press = (ev: MouseEvent<HTMLElement>) => {
    const r = ev.currentTarget.getBoundingClientRect();
    const x = ev.clientX - r.left;
    const y = ev.clientY - r.top;
    const away: Record<BorderEdge, number> = {
      top: y,
      bottom: r.height - y,
      left: x,
      right: r.width - x,
      between: Math.abs(y - r.height / 2),
      insideV: Math.abs(x - r.width / 2),
    };
    const e = [...edges].sort((a, b) => away[a] - away[b])[0];
    if (e && away[e] < 28) onEdge(e);
  };
  return (
    <div className={own.edgeGrid} role="group" aria-label={t('dlg.preview')}>
      <span className={own.edgeSide}>{buttons(['top', 'between', 'bottom'])}</span>
      <div
        className={own.edgePicture}
        role="presentation"
        data-testid="edge-picture"
        onClick={press}
      >
        {children}
      </div>
      <span className={own.edgeUnder}>{buttons(['left', 'insideV', 'right'])}</span>
    </div>
  );
}

/** Text with its lines at their distances (points) from it, or from the edges of the page. */
function SpacePicture({
  space,
  line,
  fromPage = false,
}: {
  space: [number, number, number, number];
  line: CSSProperties;
  fromPage?: boolean;
}) {
  const [top, left, bottom, right] = space.map(
    (n) => `${Math.min(31, n) * (fromPage ? 0.6 : 0.5)}px`,
  );
  const lines = <span className={own.lines} />;
  return (
    <div
      className={own.edges}
      style={{ alignSelf: 'center', padding: 0, outline: fromPage ? '1px solid #a8a8a8' : 'none' }}
      data-testid="border-space-preview"
      aria-hidden="true"
    >
      {fromPage ? (
        <>
          <span style={{ ...line, position: 'absolute', top, left, bottom, right }} />
          <span style={{ position: 'absolute', inset: 24, display: 'flex' }}>{lines}</span>
        </>
      ) : (
        <span
          style={{
            ...line,
            position: 'absolute',
            top: `calc(24px - ${top})`,
            left: `calc(24px - ${left})`,
            bottom: `calc(24px - ${bottom})`,
            right: `calc(24px - ${right})`,
            display: 'flex',
            padding: `${top} ${right} ${bottom} ${left}`,
          }}
        >
          {lines}
        </span>
      )}
    </div>
  );
}

type Tab = 'borders' | 'page' | 'shading';
type Apply = 'table' | 'cells' | 'paragraph' | 'text';

export function ParagraphBordersDialog({
  run,
  steps,
  query,
  shading = null,
  table = false,
  initialTab = 'borders',
  onClose,
}: {
  run: Run;
  /** Sends several commands as one undo step. */
  steps?: RunSteps;
  /** Read-only engine queries: the border the paragraph has now (Reveal Formatting). */
  query?: Run;
  /** The paragraph's fill now (`RRGGBB`), null when none. */
  shading?: string | null;
  /** The borders and fill of the table at the caret, or of its selected cells. */
  table?: boolean;
  /** Design › Page Borders opens the Page Border page. */
  initialTab?: Tab;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [tab, setTab] = useState<Tab>(initialTab);
  const [options, setOptions] = useState(false);
  const [touched, setTouched] = useState({ borders: false, page: false, shading: false });
  const touch = (k: Tab) => setTouched((s) => (s[k] ? s : { ...s, [k]: true }));

  // Borders.
  const start: BorderSetting = query || initialTab !== 'borders' ? 'none' : table ? 'all' : 'box';
  const [pen, setPen] = useState<BorderPen>({ style: 'single', size: 4, color: null });
  const [setting, setSetting] = useState<BorderSetting>(start);
  const [lines, setLines] = useState<BorderLines>(() => settingLines(start, pen));
  /** Distance from the text in points: top, left, bottom, right (absent: unchanged). */
  const [space, setSpace] = useState<[number, number, number, number] | null>(null);
  const [apply, setApply] = useState<Apply>(table ? 'table' : 'paragraph');

  // Shading.
  const [fill, setFill] = useState<string | null>(shading);
  const [pattern, setPattern] = useState('clear');
  const [patternColor, setPatternColor] = useState<string | null>(null);

  // Page border.
  const [design, setDesign] = useState<DesignState | null>(null);
  const [pageSetting, setPageSetting] = useState<'none' | 'box' | 'shadow' | 'custom'>(
    initialTab === 'page' ? 'box' : 'none',
  );
  const [spec, setSpec] = useState<PageBordersSpec>({
    style: 'single',
    size: 4,
    color: null,
    space: 24,
    sides: [true, true, true, true],
    offsetFromPage: false,
    behind: false,
  });
  const [pageApply, setPageApply] = useState<PageBorderApply>('document');

  // The paragraph's border now: its line style, shown as a box.
  useEffect(() => {
    if (!query) return;
    let live = true;
    void query({ cmd: 'revealFormatting' }).then((r) => {
      if (!live) return;
      const b = r?.styleMgr?.reveal?.find((i) => i.group === 'paragraph' && i.key === 'borders');
      if (!b?.value || b.value === 'none' || b.value === 'nil') return;
      const now = { style: b.value, size: 4, color: null };
      setPen(now);
      setSetting('box');
      setLines(settingLines('box', now));
    });
    return () => {
      live = false;
    };
  }, [query]);

  // The page borders of the caret's section.
  useEffect(() => {
    if (table) return;
    let live = true;
    void run({ cmd: 'design' }).then((r) => {
      const d = r?.design;
      if (!live || !d) return;
      setDesign(d);
      const b = d.borders;
      if (!b) return;
      setSpec({ ...b });
      setPageSetting(b.sides.every(Boolean) ? (b.shadow ? 'shadow' : 'box') : 'custom');
      setPageApply(
        b.display === 'firstPage'
          ? 'sectionFirst'
          : b.display === 'notFirstPage'
            ? 'sectionNotFirst'
            : 'document',
      );
    });
    return () => {
      live = false;
    };
  }, [run, table]);

  const pick = (s: BorderSetting, p = pen) => {
    setSetting(s);
    setLines((now) => settingLines(s, p, now));
    touch('borders');
  };
  /** A new pen redraws a preset; in Custom it is for the sides pressed next. */
  const changePen = (p: Partial<BorderPen>) => {
    const next = { ...pen, ...p };
    setPen(next);
    pick(setting === 'none' ? 'box' : setting, next);
  };
  const same = (a: BorderPen | null, b: BorderPen) =>
    !!a && a.style === b.style && a.size === b.size && (a.color ?? null) === (b.color ?? null);
  const toggleEdge = (e: BorderEdge) => {
    setLines((now) => ({ ...now, [e]: same(now[e], pen) ? null : pen }));
    setSetting('custom');
    touch('borders');
  };
  const patchPage = (p: Partial<PageBordersSpec>) => {
    setSpec((s) => ({ ...s, ...p }));
    setPageSetting((s) => (s === 'none' ? 'box' : s));
    touch('page');
  };
  const sides = spec.sides ?? [true, true, true, true];
  const art = ART_STYLES.includes(spec.style);

  const commands = (): EditCommand[] => {
    const out: EditCommand[] = [];
    if (touched.borders) {
      const { top, bottom, left, right, between, insideV } = lines;
      if (table && apply !== 'paragraph') {
        out.push({
          cmd: 'tableEdit',
          edit: {
            kind: 'setBorders',
            cells: apply === 'cells',
            top,
            bottom,
            left,
            right,
            insideH: between,
            insideV,
          },
        });
      } else if (apply === 'text') {
        const p = top ?? bottom ?? left ?? right;
        out.push({
          cmd: 'formatText',
          format: {
            kind: 'advanced',
            patch: {
              border: p ? { style: p.style, size: p.size, color: p.color ?? null } : null,
            },
          },
        });
      } else {
        out.push({
          cmd: 'formatParagraph',
          format: {
            kind: 'setBorders',
            top,
            bottom,
            left,
            right,
            between,
            ...(space ? { space } : {}),
          },
        });
      }
    }
    if (touched.shading) {
      const p = pattern === 'clear' ? null : { val: pattern, color: patternColor };
      if (table && apply !== 'paragraph') {
        out.push({
          cmd: 'tableEdit',
          edit: {
            kind: 'shading',
            hex: fill,
            whole: apply === 'table',
            ...(p ? { pattern: p } : {}),
          },
        });
      } else if (apply === 'text') {
        out.push({
          cmd: 'formatText',
          format: { kind: 'advanced', patch: { shading: fill } },
        });
      } else {
        out.push({
          cmd: 'formatParagraph',
          format: { kind: 'shading', hex: fill, ...(p ? { pattern: p } : {}) },
        });
      }
    }
    if (touched.page || (initialTab === 'page' && tab === 'page'))
      out.push(bordersCommand(pageSetting, spec, pageApply));
    return out;
  };

  const ok = () => {
    onClose();
    void sendSteps(run, steps, commands());
  };

  if (options && tab === 'page') {
    return <PageOptions spec={spec} onChange={patchPage} onClose={() => setOptions(false)} />;
  }
  if (options) {
    return (
      <BorderOptions
        value={space ?? [1, 4, 1, 4]}
        line={{
          borderTop: css(lines.top),
          borderBottom: css(lines.bottom),
          borderLeft: css(lines.left),
          borderRight: css(lines.right),
        }}
        onOk={(v) => {
          setSpace(v);
          touch('borders');
        }}
        onClose={() => setOptions(false)}
      />
    );
  }

  /** The three columns of the Borders and Page Border pages. */
  const page = (p: {
    id: 'pb' | 'borders';
    settings: BorderSetting[];
    setting: BorderSetting;
    pick: (s: BorderSetting) => void;
    style: string;
    color: string | null;
    width: number;
    onStyle: (s: string) => void;
    onColor: (c: string | null) => void;
    onWidth: (w: number) => void;
    extra?: ReactNode;
    picture: ReactNode;
    edges: BorderEdge[];
    pressed: (e: BorderEdge) => boolean;
    onEdge: (e: BorderEdge) => void;
    edgeId: (e: BorderEdge) => string;
    applyTo: ReactNode;
    optionsId: string | null;
  }) => (
    <div role="tabpanel" className={own.page} style={{ minHeight: 305 }}>
      <div className={own.columns}>
        <DialogGroup title={t('dlg.borders.setting')}>
          <DialogPicks
            vertical
            label={t('dlg.borders.setting')}
            testId={`${p.id}-setting`}
            value={p.setting}
            onChange={p.pick}
            options={p.settings.map((id) => ({
              id,
              label: t(`dlg.borders.settings.${id}`),
              picture: <SettingPicture id={id} />,
            }))}
          />
        </DialogGroup>
        <div className={own.stack} style={{ width: 150 }}>
          <div data-accel-group>
            <Accel text={t('dlg.borders.style')} />
            <LineList
              testId={`${p.id}-style`}
              label={accelText(t('dlg.borders.style'))}
              value={p.style}
              color={p.color ? cssColor(p.color) : undefined}
              onChange={p.onStyle}
            />
          </div>
          <DialogField text={t('dlg.borders.color')} above>
            <ColorDrop
              testId={`${p.id}-color`}
              label={accelText(t('dlg.borders.color'))}
              value={p.color}
              onChange={p.onColor}
            />
          </DialogField>
          <DialogField text={t('dlg.borders.width')} above>
            {p.id === 'borders' && art ? (
              <Spin
                testId="borders-width"
                unit={POINTS}
                min={1}
                max={31}
                value={p.width}
                onChange={p.onWidth}
              />
            ) : (
              <select
                data-testid={`${p.id}-width`}
                value={p.width}
                onChange={(e) => p.onWidth(Number(e.target.value))}
              >
                {(WIDTHS.includes(p.width) ? WIDTHS : [p.width, ...WIDTHS]).map((w) => (
                  <option key={w} value={w}>
                    {({ 2: '¼', 4: '½', 6: '¾', 12: '1 ½', 18: '2 ¼', 36: '4 ½' }[w] ?? w / 8) +
                      ' pt'}
                  </option>
                ))}
              </select>
            )}
          </DialogField>
          {p.extra}
        </div>
        <div className={`${own.stack} ${own.grow}`}>
          <DialogGroup title={t('dlg.preview')}>
            <span className={own.note}>{t('dlg.borders.previewHint')}</span>
            <EdgeFrame edges={p.edges} pressed={p.pressed} onEdge={p.onEdge} edgeId={p.edgeId}>
              {p.picture}
            </EdgeFrame>
          </DialogGroup>
          {p.applyTo}
          {p.optionsId && (
            <span className={own.right}>
              <DialogButton
                text={t('dlg.borders.options')}
                testId={p.optionsId}
                onClick={() => setOptions(true)}
              />
            </span>
          )}
        </div>
      </div>
    </div>
  );

  const applyTo = (
    <DialogField text={t('dlg.applyTo')} above>
      <select
        data-testid="pb-apply-to"
        value={apply}
        onChange={(e) => {
          setApply(e.target.value as Apply);
          if (tab === 'borders' && setting !== 'none') touch('borders');
        }}
      >
        {(table
          ? (['table', 'cells', 'paragraph'] as const)
          : (['paragraph', 'text'] as const)
        ).map((a) => (
          <option key={a} value={a}>
            {t(`dlg.borders.apply.${a}`)}
          </option>
        ))}
      </select>
    </DialogField>
  );

  const box: CSSProperties = {
    borderTop: css(lines.top),
    borderBottom: css(lines.bottom),
    borderLeft: css(lines.left),
    borderRight: css(lines.right),
    boxShadow: lines.top?.shadow ? '3px 3px 0 #888' : undefined,
  };
  const inTable = table && apply !== 'paragraph';

  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('dlg.borders.title')}
      testId={tab === 'page' ? 'page-borders-dialog' : 'paragraph-borders-dialog'}
      width={617}
      dense
      footer={
        <DialogButtons
          testId={tab === 'page' ? 'page-borders-ok' : 'paragraph-borders-ok'}
          onOk={ok}
          onCancel={onClose}
          ok={t('dlg.ok')}
          cancel={t('dlg.cancel')}
        />
      }
    >
      <DialogTabs
        label={t('dlg.borders.title')}
        testId="pb-tab"
        value={tab}
        onChange={setTab}
        tabs={(table
          ? (['borders', 'shading'] as const)
          : (['borders', 'page', 'shading'] as const)
        ).map((id) => ({ id, label: t(`dlg.borders.tabs.${id}`) }))}
      />
      {tab === 'borders' &&
        page({
          id: 'pb',
          settings: table ? TABLE_SETTINGS : PARA_SETTINGS,
          setting,
          pick,
          style: pen.style,
          color: pen.color ?? null,
          width: pen.size,
          onStyle: (style) => changePen({ style }),
          onColor: (color) => changePen({ color }),
          onWidth: (size) => changePen({ size }),
          picture: (
            <div className={own.edges}>
              <div
                data-testid="pb-preview"
                style={{
                  ...box,
                  boxSizing: 'border-box',
                  display: 'grid',
                  gridTemplateColumns: inTable ? '1fr 1fr' : '1fr',
                  width: '100%',
                  height: '100%',
                }}
              >
                {(inTable ? [0, 1, 2, 3] : [0, 1]).map((i) => (
                  <span
                    key={i}
                    style={{
                      margin: 0,
                      borderTop: i >= (inTable ? 2 : 1) ? css(lines.between) : undefined,
                      borderLeft: inTable && i % 2 ? css(lines.insideV) : undefined,
                      display: 'flex',
                      padding: 4,
                    }}
                  >
                    <span className={own.lines} />
                  </span>
                ))}
              </div>
            </div>
          ),
          edges: inTable ? [...OUTER, 'between', 'insideV'] : [...OUTER, 'between'],
          pressed: (e) => !!lines[e],
          onEdge: toggleEdge,
          edgeId: (e) => `pb-edge-${e}`,
          applyTo,
          optionsId: !table && apply === 'paragraph' ? 'pb-options' : null,
        })}
      {tab === 'page' &&
        page({
          id: 'borders',
          settings: ['none', 'box', 'shadow', 'custom'],
          setting: pageSetting,
          pick: (s) => {
            setPageSetting(s as typeof pageSetting);
            touch('page');
          },
          style: art ? 'single' : spec.style,
          color: spec.color ?? null,
          width: spec.size,
          onStyle: (style) => patchPage({ style, ...(art ? { size: 4 } : {}) }),
          onColor: (color) => patchPage({ color }),
          onWidth: (size) => patchPage({ size }),
          extra: (
            <DialogField text={t('dlg.borders.art')} above>
              <select
                data-testid="borders-art"
                value={art ? spec.style : ''}
                onChange={(e) =>
                  patchPage(
                    e.target.value
                      ? { style: e.target.value, size: art ? spec.size : 12 }
                      : { style: 'single', size: 4 },
                  )
                }
              >
                <option value="">{t('dlg.none')}</option>
                {(design?.artStyles ?? ART_STYLES).map((s) => (
                  <option key={s} value={s}>
                    {t(`design.art.${s}`)}
                  </option>
                ))}
              </select>
            </DialogField>
          ),
          picture: (
            <BorderPreview
              spec={
                pageSetting === 'none'
                  ? null
                  : {
                      ...spec,
                      sides: pageSetting === 'custom' ? sides : [true, true, true, true],
                      shadow: pageSetting === 'shadow',
                    }
              }
            />
          ),
          edges: OUTER,
          pressed: (e) =>
            pageSetting !== 'none' &&
            (pageSetting !== 'custom' || !!sides[['top', 'left', 'bottom', 'right'].indexOf(e)]),
          onEdge: (e) => {
            const from =
              pageSetting === 'none'
                ? [false, false, false, false]
                : pageSetting === 'custom'
                  ? sides
                  : [true, true, true, true];
            const next = [...from] as [boolean, boolean, boolean, boolean];
            const i = ['top', 'left', 'bottom', 'right'].indexOf(e);
            next[i] = !next[i];
            patchPage({ sides: next });
            setPageSetting('custom');
          },
          edgeId: (e) => `borders-side-${e}`,
          applyTo: (
            <DialogField text={t('dlg.applyTo')} above>
              <select
                data-testid="borders-apply-to"
                value={pageApply}
                onChange={(e) => {
                  setPageApply(e.target.value as PageBorderApply);
                  touch('page');
                }}
              >
                {(['document', 'section', 'sectionFirst', 'sectionNotFirst'] as const).map((a) => (
                  <option key={a} value={a}>
                    {t(`design.borders.${a}`)}
                  </option>
                ))}
              </select>
            </DialogField>
          ),
          optionsId: 'borders-options',
        })}
      {tab === 'shading' && (
        <div role="tabpanel" className={own.page} style={{ minHeight: 305 }}>
          <div className={own.columns}>
            <div className={own.stack} style={{ width: 270 }}>
              <DialogGroup title={t('dlg.borders.fill')}>
                <ColorDrop
                  kind="shading"
                  testId="pb-fill"
                  label={t('dlg.borders.fill')}
                  value={fill}
                  onChange={(c) => {
                    setFill(c);
                    touch('shading');
                  }}
                />
              </DialogGroup>
              {apply !== 'text' && (
                <DialogGroup title={t('dlg.borders.patterns')}>
                  <DialogField text={t('dlg.borders.patternStyle')} width={48}>
                    <select
                      data-testid="pb-pattern"
                      value={pattern}
                      onChange={(e) => {
                        setPattern(e.target.value);
                        touch('shading');
                      }}
                    >
                      {PATTERNS.map((p) => (
                        <option key={p} value={p}>
                          {p.startsWith('pct')
                            ? `${{ 12: '12.5', 37: '37.5', 62: '62.5', 87: '87.5' }[Number(p.slice(3))] ?? p.slice(3)}%`
                            : t(`dlg.borders.pattern.${p}`)}
                        </option>
                      ))}
                    </select>
                  </DialogField>
                  <DialogField text={t('dlg.borders.color')} width={48}>
                    <ColorDrop
                      testId="pb-pattern-color"
                      disabled={pattern === 'clear'}
                      label={accelText(t('dlg.borders.color'))}
                      value={patternColor}
                      onChange={(c) => {
                        setPatternColor(c);
                        touch('shading');
                      }}
                    />
                  </DialogField>
                </DialogGroup>
              )}
            </div>
            <div className={`${own.stack} ${own.grow}`}>
              <DialogGroup title={t('dlg.preview')}>
                <div className={own.edges} style={{ alignSelf: 'center' }}>
                  <div
                    data-testid="pb-fill-preview"
                    style={{
                      ...box,
                      boxSizing: 'border-box',
                      display: 'flex',
                      height: '100%',
                      padding: 4,
                      background: shadeCss(fill, pattern, patternColor),
                    }}
                  >
                    <span className={own.lines} />
                  </div>
                </div>
              </DialogGroup>
              {applyTo}
            </div>
          </div>
        </div>
      )}
    </Dialog>
  );
}

/** A CSS picture of a fill with its pattern. */
function shadeCss(fill: string | null, pattern: string, color: string | null): string {
  const back = cssColor(fill);
  const fore = cssColor(color, '#000000');
  if (pattern === 'clear') return back;
  if (pattern === 'solid') return fore;
  const pct = /^pct(\d+)$/.exec(pattern);
  if (pct) return `color-mix(in srgb, ${fore} ${pct[1]}%, ${fill ? back : '#fff'})`;
  const w = pattern.startsWith('thin') ? 1 : 3;
  const stripe = (deg: number) =>
    `repeating-linear-gradient(${deg}deg, ${fore} 0 ${w}px, transparent ${w}px 6px)`;
  const angles = /horzCross/i.test(pattern)
    ? [0, 90]
    : /diagCross/i.test(pattern)
      ? [45, 135]
      : [
          /horz/i.test(pattern)
            ? 0
            : /vert/i.test(pattern)
              ? 90
              : /reverse/i.test(pattern)
                ? 45
                : 135,
        ];
  const base = fill ? back : '#fff';
  return [...angles.map((a) => stripe(a)), `linear-gradient(${base}, ${base})`].join(', ');
}

/** Options… of the Borders page: the distance of the lines from the text. */
function BorderOptions({
  value,
  line,
  onOk,
  onClose,
}: {
  value: Space;
  /** The lines drawn, for the picture. */
  line: CSSProperties;
  onOk: (v: Space) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [v, setV] = useState(value);
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('dlg.borders.optionsTitle')}
      testId="pb-options-dialog"
      width={285}
      dense
      footer={
        <DialogButtons
          testId="pb-options-ok"
          ok={t('dlg.ok')}
          cancel={t('dlg.cancel')}
          onCancel={onClose}
          onOk={() => {
            onOk(v);
            onClose();
          }}
        />
      }
    >
      <DialogGroup title={t('dlg.borders.fromText')}>
        <SpaceFields id="pb-space" value={v} onChange={setV} />
      </DialogGroup>
      <DialogGroup title={t('dlg.preview')}>
        <SpacePicture space={v} line={line} />
      </DialogGroup>
    </Dialog>
  );
}

type Space = [number, number, number, number];

/** The four distances: top, left, bottom, right. */
function SpaceFields({
  id,
  value,
  onChange,
}: {
  id: string;
  value: Space;
  onChange: (v: Space) => void;
}) {
  const { t } = useTranslation();
  return (
    <div
      style={{ display: 'grid', gridTemplateColumns: 'repeat(2, minmax(0, 1fr))', gap: '2px 8px' }}
    >
      {(['top', 'left', 'bottom', 'right'] as const).map((side, i) => (
        <DialogField key={side} text={t(`dlg.borders.space.${side}`)} width={42}>
          <Spin
            testId={`${id}-${side}`}
            autoFocus={i === 0}
            unit={POINTS}
            max={31}
            value={value[i]!}
            onChange={(n) => onChange(value.map((x, k) => (k === i ? n : x)) as Space)}
          />
        </DialogField>
      ))}
    </div>
  );
}

/** Options… of the Page Border page (§17.6.10 offsetFrom, zOrder; §17.15.1.18 / .19). */
function PageOptions({
  spec,
  onChange,
  onClose,
}: {
  spec: PageBordersSpec;
  onChange: (p: Partial<PageBordersSpec>) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [v, setV] = useState<Partial<PageBordersSpec>>({});
  const now = { ...spec, ...v };
  const set = (p: Partial<PageBordersSpec>) => setV((s) => ({ ...s, ...p }));
  const same = now.space ?? 0;
  const space: Space = now.spaces ?? [same, same, same, same];
  const line = css({ style: now.style, size: Math.min(now.size, 24), color: now.color ?? null });
  const [top, left, bottom, right] = now.sides ?? [true, true, true, true];
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('dlg.borders.optionsTitle')}
      testId="page-borders-options"
      width={340}
      dense
      footer={
        <DialogButtons
          testId="page-borders-options-ok"
          ok={t('dlg.ok')}
          cancel={t('dlg.cancel')}
          onCancel={onClose}
          onOk={() => {
            if (Object.keys(v).length > 0) onChange(v);
            onClose();
          }}
        />
      }
    >
      <DialogGroup title={t('dlg.borders.margin')}>
        <SpaceFields
          id="borders-space"
          value={space}
          onChange={(s) => set({ space: s[0], spaces: s.every((n) => n === s[0]) ? undefined : s })}
        />
      </DialogGroup>
      <DialogField text={t('dlg.borders.measure')} width={90}>
        <select
          data-testid="borders-measure"
          value={now.offsetFromPage ? 'page' : 'text'}
          onChange={(e) => set({ offsetFromPage: e.target.value === 'page' })}
        >
          <option value="page">{t('design.borders.fromPage')}</option>
          <option value="text">{t('design.borders.fromText')}</option>
        </select>
      </DialogField>
      <DialogGroup title={t('dlg.table.optionsTitle')}>
        {!now.offsetFromPage &&
          (['surroundHeader', 'surroundFooter'] as const).map((k) => (
            <DialogCheck
              key={k}
              text={t(`dlg.borders.${k}`)}
              testId={`borders-${k}`}
              checked={now[k] !== false}
              onChange={(on) => set({ [k]: on })}
            />
          ))}
        <DialogCheck
          text={t('dlg.borders.inFront')}
          testId="borders-in-front"
          checked={!now.behind}
          onChange={(on) => set({ behind: !on })}
        />
      </DialogGroup>
      <DialogGroup title={t('dlg.preview')}>
        <SpacePicture
          space={space}
          fromPage={now.offsetFromPage}
          line={{
            borderTop: css(null),
            borderLeft: css(null),
            borderBottom: css(null),
            borderRight: css(null),
            ...(top && { borderTop: line }),
            ...(left && { borderLeft: line }),
            ...(bottom && { borderBottom: line }),
            ...(right && { borderRight: line }),
          }}
        />
      </DialogGroup>
    </Dialog>
  );
}
