/**
 * The Print page of BlueDoc, BlueSlide and BlueSheet (CORE-PRINT-001): the button with the
 * number of copies, the printer and the settings on the left, the preview on the right. The preview draws sheet `i` of the very
 * PDF that is printed (`printPreview` of the engine's print pipeline, same options), so
 * what is shown is what comes out. Every string is a key of the `print` namespace.
 */
import { GlyphStore, ImageStore, renderPage } from '@blueoffice/canvas-host';
import { useTranslation } from '@blueoffice/i18n';
import type {
  EngineHost,
  PageDisplayList,
  PrintColor,
  PrintHost,
  PrintOptions,
  PrintPageChoice,
  PrintPaper,
  PrintPerSheet,
  PrintPreview,
  PrintService,
  PrintSubset,
  SheetPrintScope,
  SlidePrintLayout,
} from '@blueoffice/platform';
import { Icon } from '@blueoffice/ui';
import { ChevronLeft, ChevronRight, Maximize } from 'lucide-react';
import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import styles from '../Editor.module.css';
import own from './PrintPanel.module.css';
import { PrintMargins, type PageMargins } from './PrintMargins';
import { PrintPicture, PrintTile, type PrintChoice } from './PrintTile';
import { SYSTEM_DIALOG, usePrinters } from './usePrinters';

export type PrintApp = 'doc' | 'slide' | 'sheet';

export const PER_SHEET: PrintPerSheet[] = [1, 2, 4, 6, 8, 16];
export const PAPERS: PrintPaper[] = ['a4', 'a3', 'a5', 'b5', 'letter', 'legal'];
const COLORS: PrintColor[] = ['color', 'grayscale', 'blackWhite'];
export const HANDOUT_PER_PAGE = [1, 2, 3, 4, 6, 9] as const;

/** Next preview job number: the engine rebuilds the sheets for a new number. */
let jobCounter = 0;

/** Options the panel sends: copies clamped, the range only when it is used. */
export function jobOptions(o: PrintOptions, app: PrintApp, job: number): PrintOptions {
  const copies = Math.min(999, Math.max(1, Math.floor(Number(o.copies) || 1)));
  const out: PrintOptions = { ...o, copies, job };
  if (out.pages !== 'range') delete out.range;
  if (app !== 'doc') delete out.doc;
  if (app !== 'slide') delete out.slide;
  if (app !== 'sheet') delete out.sheet;
  return out;
}

/** Tri-state of a sheet override: as the page setup says, on, off. */
type Tri = 'setup' | 'on' | 'off';
const tri = (v: boolean | undefined): Tri => (v === undefined ? 'setup' : v ? 'on' : 'off');
const fromTri = (v: Tri): boolean | undefined => (v === 'setup' ? undefined : v === 'on');

export interface PrintPanelProps {
  app: PrintApp;
  /** The engine of the document (print pipeline + glyph outlines, pictures). */
  host: PrintHost & Pick<EngineHost, 'getGlyphOutlines'> & Partial<Pick<EngineHost, 'getMedia'>>;
  /** Starting options (current page, selection, active sheet …). */
  initial: PrintOptions;
  /** The selection choice is offered (slides selected, cells selected). */
  allowSelection?: boolean;
  /** The platform's printing. */
  service: PrintService;
  /** Name of the job: the document's. */
  title: string;
  onClose: () => void;
  /** The job was handed over. */
  onPrinted?: () => void;
  /** The margins of the page shown, for the lines over it (absent: no such button). */
  margins?: PageMargins;
  fail: (e: unknown) => void;
  /** Changes with every edit of the document: the preview is made anew. */
  revision?: number | string;
  /** The app's page settings (orientation, paper…) among the settings. */
  layout?: ReactNode;
  /** The document's own setup dialog, linked under the settings. */
  setup?: { label: string; onOpen: () => void };
}

/** Room of the preview before the page is measured, CSS pixels. */
const FIRST_ROOM = { w: 420, h: 520 };

/** Print settings and preview. */
export function PrintPanel({
  app,
  host,
  initial,
  allowSelection,
  service,
  title,
  onClose,
  onPrinted,
  margins,
  fail,
  revision,
  layout,
  setup,
}: PrintPanelProps) {
  const { t } = useTranslation();
  const printers = usePrinters(service);
  const [sides, setSides] = useState<'one' | 'longEdge' | 'shortEdge'>('one');
  const [o, setO] = useState<PrintOptions>(() => ({
    pages: 'all',
    copies: 1,
    collate: true,
    perSheet: 1,
    order: 'across',
    color: 'color',
    ...initial,
  }));
  const set = (patch: Partial<PrintOptions>) => setO((v) => ({ ...v, ...patch }));
  // The engine keeps the pages of a job: an edited document needs a new one.
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const job = useMemo(() => ++jobCounter, [revision]);
  const [index, setIndex] = useState(0);
  const [info, setInfo] = useState<PrintPreview | null>(null);
  const [error, setError] = useState(false);
  const [busy, setBusy] = useState(false);
  const canvas = useRef<HTMLCanvasElement>(null);
  // The preview takes what the window leaves.
  const paper = useRef<HTMLDivElement>(null);
  const [room, setRoom] = useState(FIRST_ROOM);
  /** Whole page, or its real size to scroll in. */
  const [whole, setWhole] = useState(true);
  const [lines, setLines] = useState(false);
  useEffect(() => {
    const el = paper.current;
    if (!el || typeof ResizeObserver === 'undefined') return undefined;
    const seen = new ResizeObserver(() => {
      const w = Math.max(200, el.clientWidth - 24);
      const h = Math.max(260, el.clientHeight - 24);
      setRoom((r) => (r.w === w && r.h === h ? r : { w, h }));
    });
    seen.observe(el);
    return () => seen.disconnect();
  }, []);
  // The host object may be rebuilt on every render of the editor: read it through a ref.
  const hostRef = useRef(host);
  useEffect(() => {
    hostRef.current = host;
  });
  const glyphs = useMemo(
    () => new GlyphStore({ getGlyphOutlines: (f, g) => hostRef.current.getGlyphOutlines(f, g) }),
    [],
  );
  const hasMedia = !!host.getMedia;
  const images = useMemo(
    () =>
      hasMedia
        ? new ImageStore({
            getMedia: (m) => hostRef.current.getMedia?.(m) ?? Promise.resolve(new Uint8Array()),
          })
        : undefined,
    [hasMedia],
  );
  const opts = useMemo(() => {
    const out = jobOptions(o, app, job);
    if (app !== 'doc' || out.doc?.markup === false) return out;
    // Headings of the balloons of deleted and moved text.
    const deleted = t('print.doc.balloon.deleted');
    const moved = t('print.doc.balloon.moved');
    return { ...out, doc: { ...out.doc, labels: { ...out.doc?.labels, deleted, moved } } };
  }, [o, app, job, t]);
  const key = JSON.stringify(opts);

  useEffect(() => {
    let live = true;
    const timer = setTimeout(() => {
      void (async () => {
        try {
          const r = await hostRef.current.printPreview(opts, index);
          if (!live) return;
          setError(false);
          setInfo(r);
          if (r.page) await draw(r.page);
        } catch {
          // A range that cannot be read: shown in the panel, nothing printed.
          if (live) {
            setError(true);
            setInfo(null);
          }
        }
      })();
    }, 150);
    const draw = async (page: PageDisplayList) => {
      const el = canvas.current;
      const ctx = el?.getContext('2d');
      if (!el || !ctx) return;
      await glyphs.ensure(page);
      await images?.ensure(page);
      if (!live) return;
      const scale = whole ? Math.min(room.w / page.width, room.h / page.height) : 96 / 72;
      const dpr = window.devicePixelRatio || 1;
      el.width = Math.round(page.width * scale * dpr);
      el.height = Math.round(page.height * scale * dpr);
      el.style.width = `${Math.round(page.width * scale)}px`;
      el.style.height = `${Math.round(page.height * scale)}px`;
      renderPage(ctx, page, glyphs, scale * dpr, images);
    };
    return () => {
      live = false;
      clearTimeout(timer);
    };
    // `key` stands for `opts`.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, index, glyphs, images, room, whole]);

  const sheets = info?.sheets ?? 0;
  const last = Math.max(0, sheets - 1);
  const shown = Math.min(index, last);

  const printer = printers.list?.find((p) => p.name === printers.chosen);
  const print = async () => {
    setBusy(true);
    try {
      if (printer && service.printTo)
        await service.printTo(app, opts, {
          printer: printer.name,
          title,
          sides: printer.bothSides ? sides : undefined,
        });
      else await service.printPdf(await hostRef.current.printPdf(opts), title);
      onPrinted?.();
      onClose();
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };

  const select = <T extends string | number>(
    id: string,
    label: string,
    value: T,
    values: readonly T[],
    text: (v: T) => string,
    onChange: (v: T) => void,
  ): ReactNode => (
    <label className={styles.field}>
      <span>{label}</span>
      <select
        data-testid={`print-${id}`}
        value={String(value)}
        onChange={(e) => {
          const v = values.find((x) => String(x) === e.target.value);
          if (v !== undefined) onChange(v);
        }}
      >
        {values.map((v) => (
          <option key={String(v)} value={String(v)}>
            {text(v)}
          </option>
        ))}
      </select>
    </label>
  );
  const check = (id: string, label: string, value: boolean, onChange: (v: boolean) => void) => (
    <label className={own.check}>
      <input
        type="checkbox"
        data-testid={`print-${id}`}
        checked={value}
        onChange={(e) => onChange(e.target.checked)}
      />
      {label}
    </label>
  );

  const doc = o.doc ?? {};
  const slide = o.slide ?? {};
  const sheet = o.sheet ?? {};
  const triValues: readonly Tri[] = ['setup', 'on', 'off'];
  const rangeInput = useRef<HTMLInputElement>(null);

  const picture = (of: Parameters<typeof PrintPicture>[0]['of']) => <PrintPicture of={of} />;
  const tile = (
    id: string,
    label: string,
    value: string,
    choices: readonly PrintChoice[],
    onChange: (v: string) => void,
  ) => <PrintTile id={id} label={label} value={value} choices={choices} onChange={onChange} />;
  const pageChoice = (value: PrintPageChoice, icon: ReactNode): PrintChoice => ({
    value,
    label: t(`print.${app}.pages.${value}`),
    detail: t(`print.${app}.pagesDetail.${value}`),
    icon,
  });
  /** Pages typed in; none left: all of them. */
  const setRange = (range: string) =>
    set(range.trim() ? { pages: 'range', range } : { pages: 'all', range: undefined });
  const bounds = o.pages === 'range' ? /^\s*(\d*)\s*-\s*(\d*)\s*$/.exec(o.range ?? '') : null;
  const setBounds = (from: string, to: string) =>
    setRange(from || to ? `${from || (to ? '1' : '')}-${to}` : '');
  const rangeHint = app === 'doc' ? 'print.rangeHintDoc' : 'print.rangeHint';
  const layoutTile = (id: SlidePrintLayout, icon: ReactNode): PrintChoice => ({
    value: id,
    label: t(`print.slide.layouts.${id}`),
    detail: t(`print.slide.layoutsDetail.${id}`),
    icon,
  });

  const printerTile = (
    <PrintTile
      id="printer"
      label={t('print.printer.title')}
      value={printers.chosen}
      choices={[
        ...(printers.list ?? []).map((p) => ({
          value: p.name,
          label: p.name,
          detail: p.offline
            ? t('print.printer.offline')
            : p.default
              ? t('print.printer.default')
              : undefined,
          icon: picture('printer'),
        })),
        {
          value: SYSTEM_DIALOG,
          label: t('print.printer.system'),
          detail: t('print.printer.systemDetail'),
          icon: picture('window'),
        },
      ]}
      onChange={printers.choose}
    />
  );

  return (
    <div className={own.page} data-testid="print-panel">
      <div className={own.settings}>
        <div className={own.start}>
          <button
            type="button"
            className={own.go}
            data-testid="print-go"
            disabled={busy || error || sheets === 0}
            onClick={() => void print()}
          >
            <Icon name="info.print" size={32} />
            {t('print.print')}
          </button>
          <label className={own.copies}>
            <span>{t('print.copiesLabel')}</span>
            <input
              type="number"
              min={1}
              max={999}
              data-testid="print-copies"
              value={o.copies ?? 1}
              onChange={(e) => set({ copies: Number(e.target.value) })}
            />
          </label>
        </div>

        <h2 className={own.heading}>{t('print.printer.title')}</h2>
        {printers.list?.length === 0 ? (
          // Nothing to choose here: the system asks.
          <p className={own.note} data-testid="print-printer-note">
            {t('print.printer.asked')}
          </p>
        ) : (
          printers.list && printerTile
        )}
        {printer && service.printerProperties && (
          <button
            type="button"
            className={own.setup}
            data-testid="print-printer-properties"
            onClick={() => void service.printerProperties?.(printer.name).catch(fail)}
          >
            {t('print.printer.properties')}
          </button>
        )}

        <h2 className={own.heading}>{t('print.settings')}</h2>
        {app === 'sheet' &&
          tile(
            'sheet-scope',
            t('print.sheet.scope'),
            sheet.scope ?? 'active',
            (
              [
                ['active', 'sheet'],
                ['workbook', 'sheets'],
                ['selection', 'cells'],
              ] as const
            ).map(([value, icon]) => ({
              value,
              label: t(`print.sheet.scopes.${value}`),
              detail: t(`print.sheet.scopesDetail.${value}`),
              icon: picture(icon),
            })),
            (v) => set({ sheet: { ...sheet, scope: v as SheetPrintScope } }),
          )}
        {app !== 'sheet' &&
          tile(
            'pages',
            t('print.pages'),
            o.pages ?? 'all',
            [
              pageChoice('all', picture(app === 'slide' ? 'slide' : 'pages')),
              ...(allowSelection ? [pageChoice('selection', picture('marked'))] : []),
              pageChoice('current', picture(app === 'slide' ? 'slide' : 'page')),
              pageChoice('range', picture('range')),
            ],
            (v) => {
              set({ pages: v as PrintPageChoice });
              if (v === 'range') rangeInput.current?.focus();
            },
          )}
        {app === 'sheet' ? (
          <div className={own.pages}>
            <label>
              <span>{t('print.pagesFrom')}</span>
              <input
                type="number"
                min={1}
                data-testid="print-from"
                value={bounds?.[1] ?? ''}
                onChange={(e) => setBounds(e.target.value, bounds?.[2] ?? '')}
              />
            </label>
            <label>
              <span>{t('print.pagesTo')}</span>
              <input
                type="number"
                min={1}
                data-testid="print-to"
                value={bounds?.[2] ?? ''}
                onChange={(e) => setBounds(bounds?.[1] ?? '', e.target.value)}
              />
            </label>
          </div>
        ) : (
          <div className={own.pages}>
            <label className={own.wide}>
              <span>{t(app === 'slide' ? 'print.slide.range' : 'print.pagesFrom')}</span>
              <input
                ref={rangeInput}
                data-testid="print-range"
                value={o.range ?? ''}
                placeholder={t(rangeHint)}
                title={t(rangeHint)}
                aria-invalid={error}
                onChange={(e) => setRange(e.target.value)}
              />
            </label>
          </div>
        )}
        {error && (
          <div className={own.error} role="alert" data-testid="print-range-error">
            {t('print.rangeError')}
          </div>
        )}
        {app === 'slide' &&
          tile(
            'slide-layout',
            t('print.slide.layout'),
            slide.layout ?? 'slides',
            [
              layoutTile('slides', picture('slide')),
              layoutTile('notes', picture('notes')),
              layoutTile('outline', picture('outline')),
              layoutTile('handouts', picture('handouts')),
            ],
            (v) => set({ slide: { ...slide, layout: v as SlidePrintLayout } }),
          )}
        {app === 'slide' && slide.layout === 'handouts' && (
          <>
            {select(
              'handout-per-page',
              t('print.slide.perPage'),
              slide.handoutPerPage ?? 6,
              HANDOUT_PER_PAGE,
              (v) => String(v),
              (v) => set({ slide: { ...slide, handoutPerPage: v } }),
            )}
            {select(
              'handout-order',
              t('print.order'),
              slide.handoutOrder ?? 'horizontal',
              ['horizontal', 'vertical'] as const,
              (v) => t(`print.orders.${v === 'horizontal' ? 'across' : 'down'}`),
              (v) => set({ slide: { ...slide, handoutOrder: v } }),
            )}
          </>
        )}
        {printer?.bothSides &&
          tile(
            'sides',
            t('print.sides.title'),
            sides,
            (['one', 'longEdge', 'shortEdge'] as const).map((v) => ({
              value: v,
              label: t(`print.sides.${v}`),
              detail: t(`print.sides.${v}Detail`),
              icon: picture(v === 'one' ? 'oneSide' : 'twoSides'),
            })),
            (v) => setSides(v as typeof sides),
          )}
        {tile(
          'collate',
          t('print.collate'),
          o.collate === false ? 'grouped' : 'collated',
          [
            {
              value: 'collated',
              label: t('print.collated'),
              detail: '1,2,3   1,2,3   1,2,3',
              icon: picture('collated'),
            },
            {
              value: 'grouped',
              label: t('print.grouped'),
              detail: '1,1,1   2,2,2   3,3,3',
              icon: picture('grouped'),
            },
          ],
          (v) => set({ collate: v === 'collated' }),
        )}
        {layout}
        {app === 'doc' &&
          tile(
            'per-sheet',
            t('print.perSheet'),
            String(o.perSheet ?? 1),
            PER_SHEET.map((n) => ({
              value: String(n),
              label: t('print.perSheetN', { n }),
              icon: picture(n === 1 ? 'page' : 'handouts'),
            })),
            (v) => set({ perSheet: Number(v) as PrintPerSheet }),
          )}
        {app === 'slide' &&
          tile(
            'color',
            t('print.color'),
            o.color ?? 'color',
            COLORS.map((v) => ({
              value: v,
              label: t(`print.colors.${v}`),
              icon: picture(v === 'color' ? 'ink' : 'half'),
            })),
            (v) => set({ color: v as PrintColor }),
          )}
        {setup && (
          <button
            type="button"
            className={own.setup}
            data-testid="print-setup"
            onClick={setup.onOpen}
          >
            {setup.label}
          </button>
        )}

        <details className={own.moreSettings} data-testid="print-more">
          <summary>{t('print.more')}</summary>
          {app !== 'doc' &&
            select(
              'per-sheet',
              t('print.perSheet'),
              o.perSheet ?? 1,
              PER_SHEET,
              (v) => String(v),
              (v) => set({ perSheet: v }),
            )}
          {(o.perSheet ?? 1) > 1 &&
            select(
              'order',
              t('print.order'),
              o.order ?? 'across',
              ['across', 'down'] as const,
              (v) => t(`print.orders.${v}`),
              (v) => set({ order: v }),
            )}
          {select(
            'paper',
            t('print.paper'),
            o.paper ?? 'none',
            ['none', ...PAPERS] as const,
            (v) => t(`print.papers.${v}`),
            (v) => set({ paper: v === 'none' ? undefined : v }),
          )}
          {app !== 'slide' &&
            select(
              'color',
              t('print.color'),
              o.color ?? 'color',
              COLORS,
              (v) => t(`print.colors.${v}`),
              (v) => set({ color: v }),
            )}
          {select(
            'subset',
            t('print.subset'),
            o.subset ?? 'all',
            ['all', 'odd', 'even'] as PrintSubset[],
            (v) => t(`print.subsets.${v}`),
            (v) => set({ subset: v }),
          )}
          {app === 'sheet' && (
            <>
              {select(
                'gridlines',
                t('print.sheet.gridlines'),
                tri(sheet.gridlines),
                triValues,
                (v) => t(`print.sheet.tri.${v}`),
                (v) => set({ sheet: { ...sheet, gridlines: fromTri(v) } }),
              )}
              {select(
                'headings',
                t('print.sheet.headings'),
                tri(sheet.headings),
                triValues,
                (v) => t(`print.sheet.tri.${v}`),
                (v) => set({ sheet: { ...sheet, headings: fromTri(v) } }),
              )}
              {(
                [
                  ['title-rows', 'titleRows', '1:1'],
                  ['title-cols', 'titleCols', 'A:A'],
                ] as const
              ).map(([id, field, hint]) => (
                <label key={id} className={styles.field}>
                  <span>{t(`print.sheet.${field}`)}</span>
                  <input
                    data-testid={`print-${id}`}
                    value={sheet[field] ?? ''}
                    placeholder={hint}
                    onChange={(e) =>
                      set({
                        sheet: {
                          ...sheet,
                          [field]: e.target.value.trim() ? e.target.value : undefined,
                        },
                      })
                    }
                  />
                </label>
              ))}
            </>
          )}
          <div className={own.checks}>
            {app === 'sheet' &&
              check('ignore-area', t('print.sheet.ignorePrintArea'), !!sheet.ignorePrintArea, (v) =>
                set({ sheet: { ...sheet, ignorePrintArea: v } }),
              )}
            {app === 'doc' &&
              check('markup', t('print.doc.markup'), doc.markup !== false, (v) =>
                set({ doc: { ...doc, markup: v } }),
              )}
            {app === 'doc' &&
              check('properties', t('print.doc.properties'), !!doc.properties, (v) =>
                set({ doc: { ...doc, properties: v, labels: propertyLabels(t) } }),
              )}
            {app === 'doc' &&
              check('background', t('print.doc.background'), !!doc.background, (v) =>
                set({ doc: { ...doc, background: v } }),
              )}
            {app === 'slide' &&
              check('hidden', t('print.slide.hidden'), !!slide.hidden, (v) =>
                set({ slide: { ...slide, hidden: v } }),
              )}
            {check(
              'frame',
              t(app === 'slide' ? 'print.slide.frame' : 'print.frame'),
              !!o.frame,
              (v) => set({ frame: v }),
            )}
            {check('reverse', t('print.reverse'), !!o.reverse, (v) => set({ reverse: v }))}
          </div>
        </details>
      </div>

      <div className={own.preview}>
        <div className={own.paper} ref={paper} data-whole={whole} tabIndex={whole ? -1 : 0}>
          <div className={own.sheet}>
            <canvas
              ref={canvas}
              data-testid="print-preview-canvas"
              data-sheet={sheets ? shown : undefined}
              aria-label={t('print.previewLabel')}
            />
            {lines && margins && info?.page && (o.perSheet ?? 1) === 1 && (
              <PrintMargins page={info.page} margins={margins} />
            )}
          </div>
        </div>
        <div className={own.nav}>
          <button
            type="button"
            data-testid="print-prev"
            aria-label={t('print.prev')}
            title={t('print.prev')}
            disabled={shown <= 0}
            onClick={() => setIndex(Math.max(0, shown - 1))}
          >
            <ChevronLeft size={16} aria-hidden />
          </button>
          {sheets > 0 && (
            <PageNumber key={shown} shown={shown} last={last} go={setIndex} label={t('print.go')} />
          )}
          <span data-testid="print-preview-count" data-sheets={sheets}>
            {sheets === 0 ? t('print.nothing') : t('print.of', { sheets })}
          </span>
          <button
            type="button"
            data-testid="print-next"
            aria-label={t('print.next')}
            title={t('print.next')}
            disabled={shown >= last}
            onClick={() => setIndex(Math.min(last, shown + 1))}
          >
            <ChevronRight size={16} aria-hidden />
          </button>
          {margins && (
            <button
              type="button"
              className={own.zoom}
              data-testid="print-show-margins"
              aria-label={t('print.margins.show')}
              title={t('print.margins.show')}
              aria-pressed={lines}
              onClick={() => setLines(!lines)}
            >
              <PrintPicture of="margins" size={18} />
            </button>
          )}
          <button
            type="button"
            className={margins ? undefined : own.zoom}
            data-testid="print-whole"
            aria-label={t('print.whole')}
            title={t('print.whole')}
            aria-pressed={whole}
            onClick={() => setWhole(!whole)}
          >
            <Maximize size={16} aria-hidden />
          </button>
        </div>
      </div>
    </div>
  );
}

/** The number of the sheet shown; another one typed goes there with Enter or on leaving. */
function PageNumber({
  shown,
  last,
  go,
  label,
}: {
  shown: number;
  last: number;
  go: (index: number) => void;
  label: string;
}) {
  const [text, setText] = useState(String(shown + 1));
  const done = () => {
    const n = Number.parseInt(text, 10);
    if (Number.isFinite(n) && n !== shown + 1) go(Math.min(last, Math.max(0, n - 1)));
    else setText(String(shown + 1));
  };
  return (
    <input
      inputMode="numeric"
      aria-label={label}
      data-testid="print-page-number"
      value={text}
      onChange={(e) => setText(e.target.value.replace(/\D/g, ''))}
      onKeyDown={(e) => e.key === 'Enter' && done()}
      onBlur={done}
    />
  );
}

/** Keys of the document properties page (`bo_engine::print::DocPrint::labels`). */
export const PROPERTY_KEYS = [
  'title',
  'subject',
  'author',
  'keywords',
  'comments',
  'category',
  'template',
  'createdate',
  'savedate',
  'lastsavedby',
  'revnum',
  'filename',
  'pages',
  'words',
] as const;

function propertyLabels(t: (k: string) => string): Record<string, string> {
  return Object.fromEntries(PROPERTY_KEYS.map((k) => [k, t(`print.doc.props.${k}`)]));
}
