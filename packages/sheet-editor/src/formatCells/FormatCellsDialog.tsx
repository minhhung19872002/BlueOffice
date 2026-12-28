/**
 * Format Cells (Ctrl+1): what the selected cells share, on six pages. A property they do not
 * share is shown empty; only what the user changed is sent, in one undo step (ECMA-376 Part 1,
 * §18.8 Styles).
 */
import { useTranslation } from '@blueoffice/i18n';
import type {
  EdgeLine,
  EdgeName,
  NumberSample,
  RangeFormat,
  SheetCommand,
  SheetHost,
  SheetRange,
  StylePatch,
} from '@blueoffice/platform';
import { Dialog, DialogButtons, DialogCheck, DialogTabs } from '@blueoffice/ui';
import { useEffect, useState } from 'react';
import { MessageBox, Notice } from '../messageBox';
import { shownRotation } from '../orientation';
import { AlignmentPage } from './AlignmentPage';
import { BorderPage } from './BorderPage';
import { FillPage, shownFill, type FillDraft } from './FillPage';
import { FontPage } from './FontPage';
import styles from './formatCells.module.css';
import { NumberPage } from './NumberPage';

/** Tabs of Format Cells, in the spreadsheet's order. */
export type FormatCellsTab = 'number' | 'alignment' | 'font' | 'border' | 'fill' | 'protection';
const TABS: readonly FormatCellsTab[] = [
  'number',
  'alignment',
  'font',
  'border',
  'fill',
  'protection',
];

/** The properties the pages set one by one. */
type Plain = Omit<
  RangeFormat,
  'fill' | 'edges' | 'hasRows' | 'hasCols' | 'normalFont' | 'customFormats'
>;
type Values = { [K in keyof Plain]: NonNullable<Plain[K]> };
/** Changed properties; a font name of the theme comes with its place in it. */
type Changes = Partial<Values> & Pick<StylePatch, 'fontScheme'>;

export interface PageProps {
  state: RangeFormat;
  /** The value shown; `null`: the cells differ. */
  get: <K extends keyof Values>(key: K) => Values[K] | null;
  set: (p: Changes) => void;
}

/** Fill changes as a patch. */
export function fillPatch(d: FillDraft): StylePatch {
  if (d.gradient) return { gradient: d.gradient };
  const out: StylePatch = {};
  if (d.color !== undefined) out.fillColor = d.color;
  if (d.patternColor !== undefined) out.patternColor = d.patternColor;
  // `none` with no colour is no fill; without a pattern chosen each cell keeps its own.
  if (d.pattern !== undefined && d.pattern !== 'none') out.fillPattern = d.pattern;
  else if (d.pattern === undefined && Object.keys(out).length) out.fillPattern = 'keep';
  return out;
}

export function FormatCellsDialog({
  host,
  sheet,
  ranges,
  active,
  rtl = false,
  tab: firstTab = 'number',
  onClose,
  onDone,
  fail,
}: {
  host: SheetHost;
  sheet: number;
  ranges: SheetRange[];
  active: { row: number; col: number };
  /** The sheet runs right to left: slanted text is stored the other way. */
  rtl?: boolean;
  /** Tab shown first (Font for Ctrl+Shift+F, Border for "More borders"). */
  tab?: FormatCellsTab;
  onClose: () => void;
  onDone: () => void | Promise<void>;
  fail: (e: unknown) => void;
}) {
  const { t } = useTranslation();
  const [state, setState] = useState<RangeFormat | null>(null);
  const [tab, setTab] = useState<FormatCellsTab>(firstTab);
  const [draft, setDraft] = useState<Changes>({});
  const [fill, setFill] = useState<FillDraft>({});
  const [edges, setEdges] = useState<Partial<Record<EdgeName, EdgeLine>>>({});
  /** Own number formats deleted here; they go with OK. */
  const [gone, setGone] = useState<readonly string[]>([]);
  const [ask, setAsk] = useState<'merge' | 'code' | null>(null);

  useEffect(() => {
    let live = true;
    host
      .exec<RangeFormat>({ cmd: 'rangeFormat', sheet, ranges })
      .then((s) => {
        if (!live || !s) return;
        setState(s.rotation === null ? s : { ...s, rotation: shownRotation(s.rotation, rtl) });
      })
      .catch((e: unknown) => {
        if (!live) return;
        fail(e);
        onClose();
      });
    return () => {
      live = false;
    };
    // Once, for the selection it was opened with.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  if (!state) return null;
  const get = <K extends keyof Values>(key: K): Values[K] | null =>
    (draft[key] as Values[K] | undefined) ?? (state[key] as Values[K] | null);
  const set = (p: Changes) => setDraft((d) => ({ ...d, ...p }));
  const props: PageProps = { state, get, set };

  const apply = async (confirmed: boolean) => {
    const changed = Object.fromEntries(
      Object.entries(draft).filter(
        ([k, v]) =>
          v !== state[k as keyof Plain] || (k === 'fontName' && draft.fontScheme !== undefined),
      ),
    ) as Changes;
    const { merged, ...plain } = changed;
    const patch: StylePatch = { ...(plain as StylePatch), ...fillPatch(fill) };
    if (patch.rotation !== undefined) patch.rotation = shownRotation(patch.rotation, rtl);
    const lines = (Object.entries(edges) as [EdgeName, EdgeLine][]).map(([edge, l]) => ({
      edge,
      ...l,
    }));
    try {
      if (patch.numFmt !== undefined) {
        const [s] =
          (await host.exec<NumberSample[]>({
            cmd: 'numberSamples',
            sheet,
            ...active,
            items: [{ code: patch.numFmt }],
          })) ?? [];
        if (s && !s.valid) {
          setAsk('code');
          return;
        }
      }
      if (merged && !confirmed) {
        for (const range of ranges) {
          const c = await host.exec<{ loses: boolean }>({ cmd: 'mergeCheck', sheet, range });
          if (c?.loses) {
            setAsk('merge');
            return;
          }
        }
      }
      const cmds: SheetCommand[] = [];
      if (gone.length) cmds.push({ cmd: 'dropNumberFormats', sheet, codes: [...gone] });
      if (Object.keys(patch).length || lines.length)
        cmds.push({ cmd: 'setRangeFormat', sheet, ranges, patch, edges: lines });
      if (merged !== undefined)
        cmds.push(
          ...ranges.map((range): SheetCommand =>
            merged
              ? { cmd: 'merge', sheet, range, center: false }
              : { cmd: 'unmerge', sheet, range },
          ),
        );
      const [first] = cmds;
      if (first) {
        await host.exec(cmds.length === 1 ? first : { cmd: 'batch', cmds });
        await onDone();
      }
      onClose();
    } catch (e) {
      fail(e);
    }
  };

  const tabs = TABS.map((id) => ({ id, label: t(`sheetEditor.fmt.tab.${id}`) }));
  const title = t('sheetFc.title');
  return (
    <>
      <Dialog
        open
        dense
        width={530}
        title={title}
        testId="format-cells"
        onOpenChange={(o) => !o && onClose()}
        footer={
          <DialogButtons
            testId="format-cells-ok"
            onOk={() => void apply(false)}
            onCancel={onClose}
            ok={t('sheetDlg.ok')}
            cancel={t('sheetDlg.cancel')}
          />
        }
      >
        <DialogTabs
          label={title}
          testId="format-cells-tab"
          value={tab}
          onChange={setTab}
          tabs={tabs}
        />
        <div
          className={styles.page}
          role="tabpanel"
          aria-label={tabs.find((x) => x.id === tab)?.label}
        >
          {tab === 'number' && (
            <NumberPage
              source={{ host, sheet, ...active }}
              code={get('numFmt')}
              customFormats={state.customFormats.filter((c) => !gone.includes(c))}
              onChange={(numFmt) => {
                set({ numFmt });
                // Typed again: it stays.
                setGone((g) => g.filter((c) => c !== numFmt));
              }}
              onDelete={(code) => setGone((g) => [...g, code])}
            />
          )}
          {tab === 'alignment' && <AlignmentPage {...props} />}
          {tab === 'font' && <FontPage {...props} />}
          {tab === 'border' && (
            <BorderPage
              edges={{ ...state.edges, ...edges }}
              hasRows={state.hasRows}
              hasCols={state.hasCols}
              onChange={(e) => setEdges((x) => ({ ...x, ...e }))}
            />
          )}
          {tab === 'fill' && (
            <FillPage
              fill={shownFill(state.fill, fill)}
              onChange={(p) =>
                setFill((f) => (p.gradient || f.gradient ? { ...p } : { ...f, ...p }))
              }
            />
          )}
          {tab === 'protection' && (
            // §18.8.33 protection: takes effect once the sheet is protected.
            <>
              <DialogCheck
                text={t('sheetDlg.fc.locked')}
                testId="format-cells-locked"
                checked={get('locked')}
                onChange={(locked) => set({ locked })}
              />
              <DialogCheck
                text={t('sheetDlg.fc.hidden')}
                testId="format-cells-hidden"
                checked={get('formulaHidden')}
                onChange={(formulaHidden) => set({ formulaHidden })}
              />
              <p className={styles.note}>{t('sheetDlg.fc.protectionNote')}</p>
            </>
          )}
        </div>
      </Dialog>
      {ask === 'code' && (
        <Notice
          title={title}
          testId="format-cells-problem"
          text={t('sheetDlg.fc.badCode')}
          onClose={() => {
            setAsk(null);
            setTab('number');
          }}
        />
      )}
      {ask === 'merge' && (
        <MessageBox
          title={title}
          testId="format-cells-merge-warning"
          text={t('sheetDlg.fc.mergeLoses')}
          choices={[
            {
              id: 'ok',
              label: t('sheetDlg.ok'),
              run: () => {
                setAsk(null);
                void apply(true);
              },
            },
            { id: 'cancel', label: t('sheetDlg.cancel'), run: () => setAsk(null) },
          ]}
        />
      )}
    </>
  );
}
