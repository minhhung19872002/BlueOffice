/**
 * Layout tab dialogs of BlueDoc: text columns (ECMA-376 Part 1, §17.6.4 cols),
 * line numbering (§17.6.8 lnNumType), automatic hyphenation (§17.15.1.10), the
 * page text direction of a section (§17.6.20 textDirection) and large initial
 * letters (drop caps, §17.3.1.11 framePr). Each dialog reads the current state with
 * `{ cmd: 'pageLayout' }` and sends one engine command (one undo step).
 */
import { useTranslation } from '@blueoffice/i18n';
import type {
  ColumnsSpec,
  DropCapSpec,
  EditCommand,
  EditResult,
  HyphenCandidate,
  HyphenationSettings,
  LineNumbering,
  PageLayoutState,
  PageNumberFormat,
} from '@blueoffice/platform';
import {
  Dialog,
  DialogButton,
  DialogButtons,
  DialogCheck,
  DialogField,
  DialogGroup,
  DialogPicks,
  lengthUnit,
  Spin,
  type SpinUnit,
} from '@blueoffice/ui';
import { Fragment, useCallback, useEffect, useState, type ReactNode } from 'react';
import own from './dialogControls.module.css';
import { Length } from './DocDialogs';
import styles from './Editor.module.css';
import { ColumnsPicture } from './LayoutPictures';
import { noteNumber } from './noteFormats';

type Run = (cmd: EditCommand) => Promise<EditResult | null>;

const COUNT: SpinUnit = { suffix: '', per: 1, step: 1 };

/** Column layout presets. */
export const COLUMN_PRESETS = ['one', 'two', 'three', 'left', 'right'] as const;
export type ColumnPreset = (typeof COLUMN_PRESETS)[number];

/** Equal columns filling `textWidth` (twips), `space` apart. */
export function equalColumns(
  count: number,
  space: number,
  textWidth: number,
  separator = false,
): ColumnsSpec {
  const n = Math.max(1, Math.min(45, Math.round(count)));
  const w = Math.max(144, Math.floor((textWidth - space * (n - 1)) / n));
  return {
    count: n,
    space,
    separator: separator && n > 1,
    widths: Array.from({ length: n }, (_, i) => ({ width: w, space: i + 1 < n ? space : 0 })),
  };
}

/** A preset layout: one to three equal columns, or two columns with the narrow one
 * (a third of the text) on the left or the right. */
export function columnsPreset(
  preset: ColumnPreset,
  textWidth: number,
  space = 720,
  separator = false,
): ColumnsSpec {
  switch (preset) {
    case 'one':
      return equalColumns(1, space, textWidth);
    case 'two':
      return equalColumns(2, space, textWidth, separator);
    case 'three':
      return equalColumns(3, space, textWidth, separator);
    case 'left':
    case 'right': {
      const narrow = Math.round((textWidth - space) / 3);
      const wide = textWidth - space - narrow;
      const [a, b] = preset === 'left' ? [narrow, wide] : [wide, narrow];
      return {
        count: 2,
        space,
        separator,
        widths: [
          { width: a, space },
          { width: b, space: 0 },
        ],
      };
    }
  }
}

/** The preset `spec` matches, if any. */
export function presetOf(spec: ColumnsSpec, textWidth: number): ColumnPreset | null {
  return (
    COLUMN_PRESETS.find((p) => {
      const q = columnsPreset(p, textWidth, spec.space, spec.separator);
      return (
        q.count === spec.count &&
        q.widths.every(
          (w, i) =>
            Math.abs(w.width - (spec.widths[i]?.width ?? 0)) < 30 &&
            Math.abs(w.space - (spec.widths[i]?.space ?? 0)) < 30,
        )
      );
    }) ?? null
  );
}

/** The columns are all the same width with the same gaps. */
export function isEqual(spec: ColumnsSpec): boolean {
  const w = spec.widths;
  return (
    w.length !== spec.count ||
    w.every(
      (c, i) =>
        Math.abs(c.width - w[0]!.width) < 2 && (i + 1 === w.length || c.space === w[0]!.space),
    )
  );
}

/** Ask the engine for the Layout tab state. */
function useLayout(run: Run, onState?: (s: PageLayoutState) => void): PageLayoutState | null {
  const [state, setState] = useState<PageLayoutState | null>(null);
  useEffect(() => {
    let alive = true;
    void run({ cmd: 'pageLayout' }).then((r) => {
      if (!alive || !r?.pageLayout) return;
      setState(r.pageLayout);
      onState?.(r.pageLayout);
    });
    return () => {
      alive = false;
    };
    // `onState` only seeds the form once.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [run]);
  return state;
}

function Footer({
  onClose,
  onApply,
  testId,
}: {
  onClose: () => void;
  onApply: () => void;
  testId: string;
}) {
  const { t } = useTranslation();
  return (
    <>
      <button type="button" className={styles.dialogButton} onClick={onClose}>
        {t('layout.cancel')}
      </button>
      <button
        type="button"
        className={styles.dialogPrimary}
        data-testid={`${testId}-ok`}
        onClick={onApply}
      >
        {t('layout.ok')}
      </button>
    </>
  );
}

const clampInt = (v: string, min: number, max: number) => {
  const n = Math.round(Number(v));
  return Number.isFinite(n) ? Math.min(max, Math.max(min, n)) : min;
};

/** Miniature page showing the columns of `spec` (for `textWidth` twips of text). */
export function ColumnsPreview({ spec, textWidth }: { spec: ColumnsSpec; textWidth: number }) {
  const { t } = useTranslation();
  const W = 100;
  const H = 130;
  const k = (W - 20) / Math.max(1, textWidth);
  const cols =
    spec.widths.length === spec.count
      ? spec.widths
      : equalColumns(spec.count, spec.space, textWidth).widths;
  const items: ReactNode[] = [];
  let x = 10;
  cols.forEach((c, i) => {
    const w = c.width * k;
    for (let r = 0; r < 8; r++) {
      items.push(
        <rect key={`${i}-${r}`} x={x} y={14 + r * 13} width={w} height={4} fill="#c8c8c8" />,
      );
    }
    if (spec.separator && i + 1 < cols.length) {
      const sx = x + w + (c.space * k) / 2;
      items.push(
        <line key={`s${i}`} x1={sx} y1={12} x2={sx} y2={H - 14} stroke="#555" strokeWidth={0.6} />,
      );
    }
    x += w + c.space * k;
  });
  return (
    <svg
      width={W}
      height={H}
      viewBox={`0 0 ${W} ${H}`}
      role="img"
      aria-label={t('dlg.preview')}
      data-testid="columns-preview"
    >
      <rect x={0} y={0} width={W} height={H} fill="#ffffff" stroke="#c8c8c8" />
      {items}
    </svg>
  );
}

/** The columns of the Width and spacing table and their picture; more than three scroll. */
export function ColumnsDialog({
  run,
  language,
  onClose,
}: {
  run: Run;
  language: string;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [spec, setSpec] = useState<ColumnsSpec | null>(null);
  const [equal, setEqual] = useState(true);
  const [scope, setScope] = useState<'section' | 'document' | 'forward'>('section');
  const state = useLayout(run, (s) => {
    const same = isEqual(s.columns);
    // Equal columns come without a list of widths.
    setSpec(
      same
        ? equalColumns(s.columns.count, s.columns.space, s.textWidth, s.columns.separator)
        : s.columns,
    );
    setEqual(same);
  });
  if (!state || !spec) return null;
  const tw = state.textWidth;
  const unit = lengthUnit(language);
  const n = spec.count;
  const setSpace = (space: number) => setSpec(equalColumns(n, space, tw, spec.separator));
  const setWidth = (i: number, patch: { width?: number; space?: number }) => {
    if (!equal)
      return setSpec({
        ...spec,
        widths: spec.widths.map((w, j) => (j === i ? { ...w, ...patch } : w)),
      });
    if (patch.space !== undefined) return setSpace(patch.space);
    // Equal columns fill the text: a width leaves the rest to the gaps.
    if (patch.width !== undefined && n > 1)
      setSpace(Math.max(0, Math.round((tw - patch.width * n) / (n - 1))));
  };
  const apply = () => {
    onClose();
    const columns = equal ? { ...spec, widths: [] } : spec;
    void run({ cmd: 'setColumns', columns, scope });
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('dlg.columns.title')}
      width={455}
      dense
      testId="columns-dialog"
      footer={
        <DialogButtons
          testId="columns-ok"
          ok={t('dlg.ok')}
          cancel={t('dlg.cancel')}
          onCancel={onClose}
          onOk={apply}
        />
      }
    >
      <DialogGroup title={t('dlg.columns.presets')}>
        <DialogPicks
          label={t('dlg.columns.presets')}
          testId="columns-preset"
          value={presetOf(spec, tw)}
          onChange={(p) => {
            setSpec(columnsPreset(p, tw, spec.space, spec.separator));
            setEqual(p !== 'left' && p !== 'right');
          }}
          options={COLUMN_PRESETS.map((p) => ({
            id: p,
            label: t(`dlg.columns.${p}`),
            picture: <ColumnsPicture columns={columnsPreset(p, 9360).widths} />,
          }))}
        />
      </DialogGroup>
      <div className={own.columns}>
        <DialogField text={t('dlg.columns.count')}>
          <span className={own.shortSpin}>
            <Spin
              value={n}
              unit={COUNT}
              min={1}
              max={45}
              testId="columns-count"
              onChange={(v) => {
                setSpec(equalColumns(v, spec.space, tw, spec.separator));
                setEqual(true);
              }}
            />
          </span>
        </DialogField>
        <span className={own.right}>
          <DialogCheck
            text={t('dlg.columns.separator')}
            testId="columns-separator"
            checked={spec.separator}
            disabled={n < 2}
            onChange={(separator) => setSpec({ ...spec, separator })}
          />
        </span>
      </div>
      <div className={own.columns}>
        <div className={own.grow}>
          <DialogGroup title={t('dlg.columns.widths')}>
            <div className={own.columnTable} tabIndex={n > 3 ? 0 : undefined}>
              <span>{t('dlg.columns.number')}</span>
              <span>{t('dlg.columns.width')}</span>
              <span>{t('dlg.columns.spacing')}</span>
              {Array.from({ length: Math.max(3, n) }, (_, i) => {
                const w = spec.widths[i];
                const off = !w || (equal && i > 0);
                return (
                  <Fragment key={i}>
                    <span data-testid={w && `columns-col-${i}`}>{w ? `${i + 1}:` : ''}</span>
                    <Spin
                      value={w ? w.width : null}
                      unit={unit}
                      min={144}
                      label={t('dlg.columns.widthOf', { n: i + 1 })}
                      testId={`columns-width-${i}`}
                      disabled={off || (equal && n < 2)}
                      onChange={(width) => setWidth(i, { width })}
                    />
                    <Spin
                      value={w && i + 1 < n ? w.space : null}
                      unit={unit}
                      label={t('dlg.columns.spacingOf', { n: i + 1 })}
                      testId={`columns-space-${i}`}
                      disabled={off || i + 1 >= n}
                      onChange={(space) => setWidth(i, { space })}
                    />
                  </Fragment>
                );
              })}
            </div>
            <DialogCheck
              text={t('dlg.columns.equal')}
              testId="columns-equal"
              checked={equal}
              onChange={(on) => {
                setEqual(on);
                if (on) setSpace(spec.space);
              }}
            />
          </DialogGroup>
        </div>
        <DialogGroup title={t('dlg.preview')}>
          <ColumnsPreview spec={spec} textWidth={tw} />
        </DialogGroup>
      </div>
      <DialogField text={t('dlg.applyTo')}>
        <select
          data-testid="columns-scope"
          value={scope}
          onChange={(e) => setScope(e.target.value as typeof scope)}
        >
          <option value="section">{t('layout.thisSection')}</option>
          <option value="forward">{t('layout.forward')}</option>
          <option value="document">{t('layout.wholeDocument')}</option>
        </select>
      </DialogField>
    </Dialog>
  );
}

type NumberMode = 'none' | LineNumbering['restart'];

/** The `setLineNumbering` command for a mode and options. */
export function lineNumberingCommand(
  mode: NumberMode,
  first: number,
  countBy: number,
  distance: number | null,
  scope: 'section' | 'document',
): EditCommand {
  return {
    cmd: 'setLineNumbering',
    scope,
    numbering:
      mode === 'none'
        ? null
        : {
            countBy: Math.max(1, Math.min(100, Math.round(countBy))),
            // Stored less one (§17.6.8 start as written by common word processors).
            start: Math.max(0, Math.round(first) - 1),
            distance,
            restart: mode,
          },
  };
}

/** Line numbering: off / continuous / per page / per section, first number, step, gap. */
export function LineNumbersDialog({
  run,
  language,
  onClose,
}: {
  run: Run;
  language: string;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [mode, setMode] = useState<NumberMode>('none');
  const [first, setFirst] = useState(1);
  const [countBy, setCountBy] = useState(1);
  const [distance, setDistance] = useState<number | null>(null);
  const [scope, setScope] = useState<'section' | 'document'>('section');
  const state = useLayout(run, (s) => {
    const ln = s.lineNumbers;
    if (!ln) return;
    setMode(ln.restart);
    setFirst(ln.start + 1);
    setCountBy(ln.countBy);
    setDistance(ln.distance);
  });
  if (!state) return null;
  const apply = () => {
    onClose();
    void run(lineNumberingCommand(mode, first, countBy, distance, scope));
  };
  const off = mode === 'none';
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('dlg.lineNumbers.title')}
      width={300}
      dense
      testId="line-numbers-dialog"
      footer={
        <DialogButtons
          testId="line-numbers-ok"
          ok={t('dlg.ok')}
          cancel={t('dlg.cancel')}
          onCancel={onClose}
          onOk={apply}
        />
      }
    >
      <DialogCheck
        text={t('dlg.lineNumbers.add')}
        testId="line-numbers-on"
        checked={!off}
        onChange={(on) => setMode(on ? 'newPage' : 'none')}
      />
      <DialogField text={t('dlg.lineNumbers.start')} width={90}>
        <Spin
          value={first}
          unit={COUNT}
          min={1}
          max={32_767}
          disabled={off}
          testId="line-numbers-start"
          onChange={setFirst}
        />
      </DialogField>
      <DialogField text={t('dlg.lineNumbers.fromText')} width={90}>
        <Spin
          value={distance}
          unit={lengthUnit(language)}
          placeholder={t('dlg.lineNumbers.auto')}
          disabled={off}
          testId="line-numbers-distance"
          // No distance is the automatic one.
          onChange={(v) => setDistance(v || null)}
        />
      </DialogField>
      <DialogField text={t('dlg.lineNumbers.countBy')} width={90}>
        <Spin
          value={countBy}
          unit={COUNT}
          min={1}
          max={100}
          disabled={off}
          testId="line-numbers-count-by"
          onChange={setCountBy}
        />
      </DialogField>
      <DialogGroup title={t('dlg.lineNumbers.numbering')}>
        <div className={own.stack} role="radiogroup" aria-label={t('dlg.lineNumbers.numbering')}>
          {(['newPage', 'newSection', 'continuous'] as const).map((m) => (
            <DialogField key={m} text={t(`dlg.lineNumbers.${m}`)} reverse>
              <input
                type="radio"
                name="line-numbers-mode"
                data-testid={`line-numbers-${m}`}
                checked={mode === m}
                disabled={off}
                onChange={() => setMode(m)}
              />
            </DialogField>
          ))}
        </div>
      </DialogGroup>
      <DialogField text={t('dlg.applyTo')}>
        <select
          data-testid="line-numbers-scope"
          value={scope}
          onChange={(e) => setScope(e.target.value as typeof scope)}
        >
          <option value="section">{t('layout.thisSection')}</option>
          <option value="document">{t('layout.wholeDocument')}</option>
        </select>
      </DialogField>
    </Dialog>
  );
}

/** Manual hyphenation: asks about every word that could be broken at the end of its line, from the
 * start of the document, and puts an optional hyphen (§17.3.3.29) where the user says. */
export function ManualHyphenDialog({
  run,
  query,
  onClose,
}: {
  run: Run;
  query: Run;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [word, setWord] = useState<HyphenCandidate | null>(null);
  const [point, setPoint] = useState(0);
  const [done, setDone] = useState(false);
  const next = useCallback(
    (from: HyphenCandidate['start']) =>
      query({ cmd: 'hyphenCandidate', from }).then(async (r) => {
        const found = r?.hyphenCandidate ?? null;
        // Shown in the document while the question stands.
        if (found) {
          const { p, o } = found.start;
          const selection = { anchor: found.start, focus: { p, o: o + found.word.length } };
          await run({ cmd: 'setSelection', selection });
        }
        return found;
      }),
    [query, run],
  );
  const show = (found: HyphenCandidate | null) => {
    setWord(found);
    if (found) setPoint(found.point);
    else setDone(true);
  };
  useEffect(() => {
    let live = true;
    void next({ p: 0, o: 0 }).then((found) => {
      if (live) show(found);
    });
    return () => {
      live = false;
    };
  }, [next]);
  const answer = async (yes: boolean) => {
    if (!word) return;
    const { p, o } = word.start;
    let end = o + word.word.length;
    if (yes) {
      const at = { p, o: o + point };
      await run({ cmd: 'setSelection', selection: { anchor: at, focus: at } });
      await run({ cmd: 'insertText', text: '\u00AD' });
      end += 2;
    }
    show(await next({ p, o: end }));
  };
  if (!word && !done) return null;
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('layout.hyphenation.manualTitle')}
      width={420}
      testId="manual-hyphen-dialog"
      footer={
        <>
          {word && (
            <>
              <button
                type="button"
                className={styles.dialogPrimary}
                data-testid="manual-hyphen-yes"
                onClick={() => void answer(true)}
              >
                {t('layout.hyphenation.yes')}
              </button>
              <button
                type="button"
                className={styles.dialogButton}
                data-testid="manual-hyphen-no"
                onClick={() => void answer(false)}
              >
                {t('layout.hyphenation.no')}
              </button>
            </>
          )}
          <button
            type="button"
            className={word ? styles.dialogButton : styles.dialogPrimary}
            data-testid="manual-hyphen-close"
            onClick={onClose}
          >
            {t(word ? 'layout.cancel' : 'common.ok')}
          </button>
        </>
      }
    >
      {word ? (
        <>
          <div>{t('layout.hyphenation.at')}</div>
          <div
            className={styles.hyphenWord}
            role="group"
            aria-label={word.word}
            data-testid="manual-hyphen-word"
          >
            {[0, ...word.points].map((from, i) => {
              const part = word.word.slice(from, word.points[i] ?? word.word.length);
              const to = word.points[i];
              return (
                <Fragment key={from}>
                  <span>{part}</span>
                  {to !== undefined && (
                    <button
                      type="button"
                      aria-pressed={to === point}
                      aria-label={t('layout.hyphenation.after', { part: word.word.slice(0, to) })}
                      onClick={() => setPoint(to)}
                    >
                      -
                    </button>
                  )}
                </Fragment>
              );
            })}
          </div>
        </>
      ) : (
        <div role="status">{t('layout.hyphenation.done')}</div>
      )}
    </Dialog>
  );
}

/** Automatic hyphenation: on/off, words in capitals, zone, consecutive limit; Manual asks. */
export function HyphenationDialog({
  run,
  language,
  onManual,
  onClose,
}: {
  run: Run;
  language: string;
  /** Goes on to {@link ManualHyphenDialog}. */
  onManual: () => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [h, setH] = useState<HyphenationSettings>({
    auto: false,
    zone: null,
    consecutiveLimit: null,
    noCaps: false,
  });
  const state = useLayout(run, (s) => setH(s.hyphenation));
  if (!state) return null;
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('dlg.hyphenation.title')}
      width={345}
      dense
      testId="hyphenation-dialog"
      footer={
        <DialogButtons
          testId="hyphenation-ok"
          ok={t('dlg.ok')}
          cancel={t('dlg.cancel')}
          onCancel={onClose}
          onOk={() => {
            onClose();
            void run({ cmd: 'setHyphenation', hyphenation: h });
          }}
        >
          <DialogButton
            text={t('dlg.hyphenation.manual')}
            testId="hyphenation-manual"
            onClick={onManual}
          />
        </DialogButtons>
      }
    >
      <DialogCheck
        text={t('dlg.hyphenation.auto')}
        testId="hyphenation-auto"
        checked={h.auto}
        onChange={(auto) => setH({ ...h, auto })}
      />
      <DialogCheck
        text={t('dlg.hyphenation.caps')}
        testId="hyphenation-caps"
        checked={!h.noCaps}
        onChange={(caps) => setH({ ...h, noCaps: !caps })}
      />
      <DialogField text={t('dlg.hyphenation.zone')} width={200}>
        <Spin
          // §17.15.1.53 hyphenationZone: a quarter of an inch when absent.
          value={h.zone ?? 360}
          unit={lengthUnit(language)}
          min={1}
          testId="hyphenation-zone"
          onChange={(zone) => setH({ ...h, zone })}
        />
      </DialogField>
      <DialogField text={t('dlg.hyphenation.limit')} width={200}>
        <Spin
          value={h.consecutiveLimit}
          unit={COUNT}
          max={32_767}
          placeholder={t('dlg.hyphenation.noLimit')}
          testId="hyphenation-limit"
          onChange={(v) => setH({ ...h, consecutiveLimit: v || null })}
        />
      </DialogField>
    </Dialog>
  );
}

const PAGE_FORMATS: PageNumberFormat[] = [
  'decimal',
  'numberInDash',
  'lowerLetter',
  'upperLetter',
  'lowerRoman',
  'upperRoman',
];

const pageNumber = (n: number, f: PageNumberFormat) =>
  f === 'numberInDash' ? `- ${n} -` : noteNumber(n, f);

/** Page Number › Format Page Numbers: the numbers of the caret's section (§17.6.12). */
export function PageNumberDialog({ run, onClose }: { run: Run; onClose: () => void }) {
  const { t } = useTranslation();
  const [format, setFormat] = useState<PageNumberFormat>('decimal');
  const [start, setStart] = useState<number | null>(null);
  const state = useLayout(run, (s) => {
    setFormat(s.pageNumberFormat ?? 'decimal');
    setStart(s.pageNumberStart ?? null);
  });
  if (!state) return null;
  return (
    <Dialog
      open
      dense
      onOpenChange={(o) => !o && onClose()}
      title={t('pageNumbers.title')}
      width={320}
      testId="page-number-dialog"
      footer={
        <DialogButtons
          onOk={() => {
            onClose();
            void run({ cmd: 'setPageNumbers', format, start });
          }}
          onCancel={onClose}
          testId="page-number-ok"
        />
      }
    >
      <DialogField text={t('pageNumbers.format')} width={110}>
        <select
          data-testid="page-number-format"
          data-autofocus
          value={format}
          onChange={(e) => setFormat(e.target.value as PageNumberFormat)}
        >
          {PAGE_FORMATS.map((f) => (
            <option key={f} value={f}>
              {`${[1, 2, 3].map((n) => pageNumber(n, f)).join(', ')}, …`}
            </option>
          ))}
        </select>
      </DialogField>
      <DialogGroup title={t('pageNumbers.numbering')}>
        <label>
          <input
            type="radio"
            name="page-number-start"
            data-testid="page-number-continue"
            checked={start === null}
            onChange={() => setStart(null)}
          />{' '}
          {t('pageNumbers.continue')}
        </label>
        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <label>
            <input
              type="radio"
              name="page-number-start"
              data-testid="page-number-start"
              checked={start !== null}
              onChange={() => setStart(1)}
            />{' '}
            {t('pageNumbers.startAt')}
          </label>
          <input
            type="number"
            min={0}
            max={32767}
            style={{ inlineSize: 72 }}
            aria-label={t('pageNumbers.startAt')}
            data-testid="page-number-first"
            value={start ?? ''}
            onChange={(e) =>
              setStart(
                e.target.value === ''
                  ? null
                  : Math.max(0, Math.min(32767, Math.round(Number(e.target.value)))),
              )
            }
          />
        </div>
      </DialogGroup>
    </Dialog>
  );
}

/** Page text direction of the caret's section or every section. */
export function TextDirectionDialog({ run, onClose }: { run: Run; onClose: () => void }) {
  const { t } = useTranslation();
  const [dir, setDir] = useState<'horizontal' | 'tbRl' | 'btLr'>('horizontal');
  const [scope, setScope] = useState<'section' | 'document'>('section');
  const state = useLayout(run, (s) => setDir(s.textDirection ?? 'horizontal'));
  if (!state) return null;
  const apply = () => {
    onClose();
    void run({
      cmd: 'setSectionTextDirection',
      dir: dir === 'horizontal' ? null : dir,
      scope,
    });
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('layout.textDirection.title')}
      width={440}
      testId="text-direction-dialog"
      footer={<Footer onClose={onClose} onApply={apply} testId="text-direction" />}
    >
      <div className={styles.formGrid}>
        <fieldset className={styles.fieldset}>
          <legend>{t('layout.textDirection.title')}</legend>
          {(['horizontal', 'tbRl', 'btLr'] as const).map((d) => (
            <label key={d}>
              <input
                type="radio"
                name="page-text-direction"
                data-testid={`text-direction-${d}`}
                checked={dir === d}
                onChange={() => setDir(d)}
              />{' '}
              {t(`layout.textDirection.${d}`)}
            </label>
          ))}
        </fieldset>
        <label className={styles.field}>
          <span>{t('layout.applyTo')}</span>
          <select
            data-testid="text-direction-scope"
            value={scope}
            onChange={(e) => setScope(e.target.value as typeof scope)}
          >
            <option value="section">{t('layout.thisSection')}</option>
            <option value="document">{t('layout.wholeDocument')}</option>
          </select>
        </label>
      </div>
    </Dialog>
  );
}

/** Typefaces offered for the large initial letter. */
const DROP_FONTS = ['Times New Roman', 'Arial', 'Cambria', 'Calibri', 'Georgia'];

/** Large initial letter (drop cap): none / in the paragraph / in the margin. */
export function DropCapDialog({
  run,
  language,
  onClose,
}: {
  run: Run;
  language: string;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [position, setPosition] = useState<'none' | DropCapSpec['position']>('none');
  const [font, setFont] = useState('');
  const [lines, setLines] = useState(3);
  const [distance, setDistance] = useState(0);
  const state = useLayout(run, (s) => {
    const d = s.dropCap;
    if (!d) return;
    setPosition(d.position);
    setFont(d.font ?? '');
    setLines(d.lines);
    setDistance(d.distance);
  });
  if (!state) return null;
  const apply = () => {
    onClose();
    void run({
      cmd: 'setDropCap',
      dropCap: position === 'none' ? null : { position, font: font || null, lines, distance },
    });
  };
  const off = position === 'none';
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('layout.dropCap.title')}
      width={460}
      testId="drop-cap-dialog"
      footer={<Footer onClose={onClose} onApply={apply} testId="drop-cap" />}
    >
      <div className={styles.formGrid}>
        <fieldset className={styles.fieldset}>
          <legend>{t('layout.dropCap.position')}</legend>
          {(['none', 'drop', 'margin'] as const).map((p) => (
            <label key={p}>
              <input
                type="radio"
                name="drop-cap-position"
                data-testid={`drop-cap-${p}`}
                checked={position === p}
                onChange={() => setPosition(p)}
              />{' '}
              {t(`layout.dropCap.${p}`)}
            </label>
          ))}
        </fieldset>
        <label className={styles.field}>
          <span>{t('layout.dropCap.font')}</span>
          <select
            data-testid="drop-cap-font"
            disabled={off}
            value={font}
            onChange={(e) => setFont(e.target.value)}
          >
            <option value="">{t('layout.dropCap.sameFont')}</option>
            {(DROP_FONTS.includes(font) || !font ? DROP_FONTS : [font, ...DROP_FONTS]).map((f) => (
              <option key={f} value={f}>
                {f}
              </option>
            ))}
          </select>
        </label>
        <label className={styles.field}>
          <span>{t('layout.dropCap.lines')}</span>
          <input
            type="number"
            min="1"
            max="10"
            disabled={off}
            data-testid="drop-cap-lines"
            value={lines}
            onChange={(e) => setLines(clampInt(e.target.value, 1, 10))}
          />
        </label>
        <Length
          label={t('layout.dropCap.distance')}
          twips={distance}
          language={language}
          testId="drop-cap-distance"
          onChange={setDistance}
        />
      </div>
    </Dialog>
  );
}
