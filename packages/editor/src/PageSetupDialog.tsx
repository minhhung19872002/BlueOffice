/** Layout › Page Setup launcher: margins, paper and layout of the section (§17.6 sectPr). */
import { useTranslation } from '@blueoffice/i18n';
import type { FormatState, PageLayoutState, PageSetupSpec } from '@blueoffice/platform';
import {
  Dialog,
  DialogButton,
  DialogButtons,
  DialogCheck,
  DialogField,
  DialogGroup,
  DialogPicks,
  DialogTabs,
  lengthUnit,
  Spin,
} from '@blueoffice/ui';
import { useEffect, useState } from 'react';
import type { Run } from './dialogControls';
import own from './dialogControls.module.css';
import { marginsOf, PAPER, paperOf } from './DocDialogs';
import { saveLastMargins } from './pageDefaults';
import { setupOf } from './Ruler';

type Scope = 'section' | 'document' | 'forward';
type Setup = NonNullable<PageLayoutState['setup']>;
type Multiple = 'normal' | 'mirror' | 'two' | 'book';
const MULTIPLE: Multiple[] = ['normal', 'mirror', 'two', 'book'];
const STARTS = ['continuous', 'nextColumn', 'nextPage', 'evenPage', 'oddPage'] as const;
const V_ALIGNS = ['top', 'center', 'both', 'bottom'] as const;

const DEFAULTS: Setup = {
  gutter: 0,
  vAlign: 'top',
  start: 'nextPage',
  titlePage: false,
  evenAndOdd: false,
  mirrorMargins: false,
  gutterTop: false,
  twoOnOne: false,
  bookFold: false,
};

/** What Set As Default keeps besides the sizes; how the section starts means nothing there. */
const defaultsOf = (x: Setup): Partial<PageSetupSpec> => ({ ...x, start: undefined });

/** The pages with their margins and lines of text. */
function PagePreview({ s, x }: { s: PageSetupSpec; x: Setup }) {
  const k = 92 / Math.max(s.width, s.height);
  const w = s.width * k;
  const h = s.height * k;
  const two = x.mirrorMargins || x.bookFold || x.twoOnOne;
  const page = (i: number) => {
    // Facing pages: the inside margin is on the right of the left page.
    const swap = two && !x.twoOnOne && i === 0;
    const g = x.gutter * k;
    const l = (swap ? s.marginRight : s.marginLeft) * k + (x.gutterTop || swap ? 0 : g);
    const r = (swap ? s.marginLeft : s.marginRight) * k + (!x.gutterTop && swap ? g : 0);
    const top = Math.abs(s.marginTop) * k + (x.gutterTop ? g : 0);
    const bottom = h - Math.abs(s.marginBottom) * k;
    const lines = [];
    for (let y = top; y < bottom - 1; y += 4) lines.push(y);
    return (
      <g key={i} transform={`translate(${8 + i * (w + 6)} 8)`}>
        <rect x="2" y="2" width={w} height={h} fill="#c8c8c8" />
        <rect width={w} height={h} fill="#fff" stroke="#444" />
        {lines.map((y) => (
          <rect key={y} x={l} y={y} width={Math.max(2, w - l - r)} height="1.6" fill="#8a8a8a" />
        ))}
      </g>
    );
  };
  return (
    <div
      className={own.preview}
      style={{ height: 118, padding: '3px 26px' }}
      data-testid="page-preview"
      aria-hidden="true"
    >
      <svg width={two ? 2 * w + 24 : w + 18} height={h + 18}>
        {page(0)}
        {two && page(1)}
      </svg>
    </div>
  );
}

const Sheet = ({ wide }: { wide?: boolean }) => (
  <svg viewBox="0 0 32 32" width="32" height="32">
    <g transform={wide ? 'rotate(90 16 16)' : undefined}>
      <path d="M8 4h11l5 5v19H8z" fill="#fff" stroke="#444" />
      <path d="M19 4v5h5" fill="none" stroke="#444" />
    </g>
    <text x="16" y="21" textAnchor="middle" fontSize="11" fill="#1A5FCC">
      A
    </text>
  </svg>
);

export function PageSetupDialog({
  format,
  run,
  query,
  language,
  onLineNumbers,
  onBorders,
  onSetDefault,
  onClose,
}: {
  format: FormatState | null | undefined;
  run: Run;
  /** Read-only queries: the values the format state does not hold. */
  query?: Run;
  language: string;
  /** Line Numbers… and Borders…: the values are applied and that dialog opens. */
  onLineNumbers?: () => void;
  onBorders?: () => void;
  /** Set As Default: the values are applied and kept for new documents. */
  onSetDefault?: (setup: PageSetupSpec) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [tab, setTab] = useState<'margins' | 'paper' | 'layout'>('margins');
  const [s, setS] = useState<PageSetupSpec | null>(() => setupOf(format));
  const [current, setCurrent] = useState<Setup>({
    ...DEFAULTS,
    titlePage: !!format?.section?.titlePage,
    evenAndOdd: !!format?.section?.evenAndOdd,
  });
  const [changed, setChanged] = useState<Partial<Setup>>({});
  const [scope, setScope] = useState<Scope>(
    (format?.section?.count ?? 1) > 1 ? 'section' : 'document',
  );
  useEffect(() => {
    if (!query) return;
    let live = true;
    void query({ cmd: 'pageLayout' }).then((r) => {
      if (live && r?.pageLayout?.setup) setCurrent(r.pageLayout.setup);
    });
    return () => {
      live = false;
    };
  }, [query]);
  if (!s) return null;
  const x: Setup = { ...current, ...changed };
  const landscape = s.width > s.height;
  const unit = lengthUnit(language);
  const set = (patch: Partial<PageSetupSpec>) => setS({ ...s, ...patch });
  const setX = (patch: Partial<Setup>) => setChanged((c) => ({ ...c, ...patch }));
  const multiple: Multiple = x.bookFold
    ? 'book'
    : x.twoOnOne
      ? 'two'
      : x.mirrorMargins
        ? 'mirror'
        : 'normal';
  // Facing pages: inside and outside instead of left and right.
  const facing = multiple === 'mirror' || multiple === 'book';
  const send = () => {
    const before = setupOf(format);
    const typed = (['marginTop', 'marginBottom', 'marginLeft', 'marginRight'] as const).some(
      (k) => before?.[k] !== s[k],
    );
    if (typed && marginsOf(s) === 'custom') {
      saveLastMargins({ ...s, mirrorMargins: x.mirrorMargins });
    }
    return run({ cmd: 'setPageSetup', setup: { ...s, ...changed }, scope });
  };
  const length = (
    id: 'marginTop' | 'marginBottom' | 'marginLeft' | 'marginRight' | 'header' | 'footer',
    label: string,
    testId: string,
    first = false,
  ) => (
    <DialogField text={t(label)} width={64}>
      <Spin
        testId={testId}
        unit={unit}
        autoFocus={first}
        value={s[id]}
        // Negative top and bottom margins hold even when the header needs the room.
        min={id === 'marginTop' || id === 'marginBottom' ? -31680 : 0}
        onChange={(v) => set({ [id]: v })}
      />
    </DialogField>
  );
  const preview = (
    <div data-last="">
      <DialogGroup title={t('dlg.preview')}>
        <PagePreview s={s} x={x} />
      </DialogGroup>
    </div>
  );
  const paper = paperOf(s.width, s.height);

  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('dlg.page.title')}
      width={425}
      dense
      testId="page-setup"
      footer={
        <DialogButtons
          testId="page-setup-ok"
          ok={t('dlg.ok')}
          cancel={t('dlg.cancel')}
          onCancel={onClose}
          onOk={() => void send().then(onClose)}
        >
          {onSetDefault && (
            <DialogButton
              text={t('dlg.setDefault')}
              testId="page-set-default"
              onClick={() => {
                void send().then(() => {
                  onSetDefault({ ...s, ...defaultsOf(x) });
                  onClose();
                });
              }}
            />
          )}
        </DialogButtons>
      }
    >
      <DialogTabs
        label={t('dlg.page.title')}
        testId="page-tab"
        value={tab}
        onChange={setTab}
        tabs={(['margins', 'paper', 'layout'] as const).map((id) => ({
          id,
          label: t(`dlg.page.tabs.${id}`),
        }))}
      />
      <div role="tabpanel" className={own.page} style={{ minHeight: 444 }}>
        {tab === 'margins' && (
          <>
            <DialogGroup title={t('dlg.page.margins')}>
              <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: '2px 6px' }}>
                {length('marginTop', 'dlg.page.top', 'margin-top', true)}
                {length('marginBottom', 'dlg.page.bottom', 'margin-bottom')}
                {length('marginLeft', facing ? 'dlg.page.inside' : 'dlg.page.left', 'margin-left')}
                {length(
                  'marginRight',
                  facing ? 'dlg.page.outside' : 'dlg.page.right',
                  'margin-right',
                )}
                <DialogField text={t('dlg.page.gutter')} width={64}>
                  <Spin
                    testId="page-gutter"
                    unit={unit}
                    value={x.gutter}
                    onChange={(gutter) => setX({ gutter })}
                  />
                </DialogField>
                {/* Facing pages and two pages per sheet place the gutter themselves. */}
                {multiple === 'normal' && (
                  <DialogField text={t('dlg.page.gutterPos')}>
                    <select
                      data-testid="page-gutter-pos"
                      value={x.gutterTop ? 'top' : 'left'}
                      onChange={(e) => setX({ gutterTop: e.target.value === 'top' })}
                    >
                      <option value="left">{t('dlg.page.gutterLeft')}</option>
                      <option value="top">{t('dlg.page.gutterTop')}</option>
                    </select>
                  </DialogField>
                )}
              </div>
            </DialogGroup>
            <DialogGroup title={t('dlg.page.orientation')}>
              <DialogPicks
                label={t('dlg.page.orientation')}
                testId="page"
                value={landscape ? 'landscape' : 'portrait'}
                onChange={(o) => {
                  if ((o === 'landscape') !== landscape) set({ width: s.height, height: s.width });
                }}
                options={[
                  { id: 'portrait', label: t('dlg.page.portrait'), picture: <Sheet /> },
                  { id: 'landscape', label: t('dlg.page.landscape'), picture: <Sheet wide /> },
                ]}
              />
            </DialogGroup>
            <DialogGroup title={t('dlg.page.pages')}>
              <DialogField text={t('dlg.page.multiple')}>
                <select
                  data-testid="page-multiple"
                  style={{ flex: 'none', width: 150 }}
                  value={multiple}
                  onChange={(e) => {
                    const m = e.target.value as Multiple;
                    setX({
                      mirrorMargins: m === 'mirror',
                      twoOnOne: m === 'two',
                      bookFold: m === 'book',
                      ...(m === 'normal' ? {} : { gutterTop: false }),
                    });
                    // A booklet is printed on landscape sheets.
                    if (m === 'book' && !landscape) set({ width: s.height, height: s.width });
                  }}
                >
                  {MULTIPLE.map((m) => (
                    <option key={m} value={m}>
                      {t(`dlg.page.multiples.${m}`)}
                    </option>
                  ))}
                </select>
              </DialogField>
            </DialogGroup>
          </>
        )}
        {tab === 'paper' && (
          <DialogGroup title={t('dlg.page.paperSize')}>
            <select
              data-testid="page-paper"
              data-autofocus
              aria-label={t('dlg.page.tabs.paper').replace('&', '')}
              style={{ width: 220, minHeight: 24, font: 'inherit' }}
              value={paper}
              onChange={(e) => {
                const p = PAPER[e.target.value];
                if (p) set({ width: p[landscape ? 1 : 0], height: p[landscape ? 0 : 1] });
              }}
            >
              {Object.keys(PAPER).map((k) => (
                <option key={k} value={k}>
                  {t(`pageSetup.papers.${k}`)}
                </option>
              ))}
              <option value="custom">{t('pageSetup.papers.custom')}</option>
            </select>
            <DialogField text={t('dlg.page.width')} width={64}>
              <Spin
                testId="page-width"
                unit={unit}
                min={144}
                value={s.width}
                onChange={(width) => set({ width })}
              />
            </DialogField>
            <DialogField text={t('dlg.page.height')} width={64}>
              <Spin
                testId="page-height"
                unit={unit}
                min={144}
                value={s.height}
                onChange={(height) => set({ height })}
              />
            </DialogField>
          </DialogGroup>
        )}
        {tab === 'layout' && (
          <>
            <DialogGroup title={t('dlg.page.section')}>
              <DialogField text={t('dlg.page.start')} width={110}>
                <select
                  data-testid="page-start"
                  style={{ flex: 'none', width: 140 }}
                  value={x.start}
                  onChange={(e) => setX({ start: e.target.value as Setup['start'] })}
                >
                  {STARTS.map((o) => (
                    <option key={o} value={o}>
                      {t(`dlg.page.starts.${o}`)}
                    </option>
                  ))}
                </select>
              </DialogField>
              <DialogCheck
                text={t('dlg.page.noEndnote')}
                testId="page-no-endnote"
                disabled={current.noEndnote === undefined}
                checked={!!x.noEndnote}
                onChange={(noEndnote) => setX({ noEndnote })}
              />
            </DialogGroup>
            <DialogGroup title={t('dlg.page.headers')}>
              <DialogCheck
                text={t('dlg.page.evenAndOdd')}
                testId="page-even-odd"
                checked={x.evenAndOdd}
                onChange={(evenAndOdd) => setX({ evenAndOdd })}
              />
              <DialogCheck
                text={t('dlg.page.firstPage')}
                testId="page-first"
                checked={x.titlePage}
                onChange={(titlePage) => setX({ titlePage })}
              />
              <div className={own.columns}>
                <span style={{ paddingTop: 5 }}>{t('dlg.page.fromEdge')}</span>
                <div className={own.stack}>
                  {length('header', 'dlg.page.header', 'page-header')}
                  {length('footer', 'dlg.page.footer', 'page-footer')}
                </div>
              </div>
            </DialogGroup>
            <DialogGroup title={t('dlg.page.page')}>
              <DialogField text={t('dlg.page.vAlign')} width={110}>
                <select
                  data-testid="page-v-align"
                  style={{ flex: 'none', width: 140 }}
                  value={x.vAlign}
                  onChange={(e) => setX({ vAlign: e.target.value as Setup['vAlign'] })}
                >
                  {V_ALIGNS.map((o) => (
                    <option key={o} value={o}>
                      {t(`dlg.page.vAligns.${o}`)}
                    </option>
                  ))}
                </select>
              </DialogField>
            </DialogGroup>
          </>
        )}
        {preview}
        <div className={own.columns} style={{ gap: 6, alignItems: 'center' }}>
          <div style={{ flex: 1, minWidth: 0, maxWidth: 190 }}>
            <DialogField text={t('dlg.applyTo')}>
              <select
                data-testid="page-scope"
                style={{ paddingInline: 2 }}
                value={scope}
                onChange={(e) => setScope(e.target.value as Scope)}
              >
                {(['section', 'forward', 'document'] as const).map((k) => (
                  <option key={k} value={k}>
                    {t(`dlg.page.scopes.${k}`)}
                  </option>
                ))}
              </select>
            </DialogField>
          </div>
          {tab === 'layout' && (
            <>
              {onLineNumbers && (
                <DialogButton
                  text={t('dlg.page.lineNumbers')}
                  testId="page-line-numbers"
                  onClick={() => void send().then(onLineNumbers)}
                />
              )}
              {onBorders && (
                <DialogButton
                  text={t('dlg.page.borders')}
                  testId="page-borders"
                  onClick={() => void send().then(onBorders)}
                />
              )}
            </>
          )}
        </div>
      </div>
    </Dialog>
  );
}
