import { useTranslation } from '@blueoffice/i18n';
import type {
  DrawingAxis,
  DrawingLayout,
  EditCommand,
  EditResult,
  PictureWrap,
} from '@blueoffice/platform';
import { Dialog, DialogTabs } from '@blueoffice/ui';
import { useEffect, useState } from 'react';
import { Length } from '../DocDialogs';
import editor from '../Editor.module.css';
import styles from './shapeFormat.module.css';

export type LayoutTab = 'position' | 'wrap' | 'size';

/** Position references offered (§20.4.3.4 ST_RelFromH, §20.4.3.5 ST_RelFromV). */
const FROM = {
  horizontal: ['margin', 'page', 'column', 'leftMargin', 'rightMargin'],
  vertical: ['margin', 'page', 'paragraph', 'topMargin', 'bottomMargin'],
} as const;
const ALIGN = {
  horizontal: ['left', 'center', 'right', 'inside', 'outside'],
  vertical: ['top', 'center', 'bottom', 'inside', 'outside'],
} as const;
const WRAPS: PictureWrap[] = [
  'inline',
  'square',
  'tight',
  'through',
  'topAndBottom',
  'behind',
  'inFront',
];
const SIDES = ['bothSides', 'left', 'right', 'largest'] as const;
type AxisName = keyof typeof FROM;

/** Tile of a wrapping: text lines with the object among, over or under them. */
function WrapPicture({ wrap }: { wrap: PictureWrap }) {
  const around = wrap === 'square' || wrap === 'tight' || wrap === 'through';
  const gap = wrap === 'topAndBottom';
  const object =
    wrap === 'tight' || wrap === 'through' ? (
      <path d="M20 6l7 6-7 6-7-6z" />
    ) : (
      <rect x={wrap === 'inline' ? 5 : 14} y={wrap === 'inline' ? 4 : 7} width="12" height="10" />
    );
  const lines = [4, 8, 12, 16, 20].map((y) => {
    const inside = y >= 7 && y <= 17;
    if (gap && inside) return null;
    if (wrap === 'inline')
      return <path key={y} d={y < 14 ? (y === 12 ? 'M20 12h15' : '') : `M5 ${y}h30`} />;
    return <path key={y} d={around && inside ? `M5 ${y}h6M29 ${y}h6` : `M5 ${y}h30`} />;
  });
  const text = (
    <g stroke="currentColor" strokeWidth="1.2" fill="none">
      {lines}
    </g>
  );
  const shape = <g fill={wrap === 'behind' ? '#9dbce6' : '#2f6db5'}>{object}</g>;
  return (
    <svg width="40" height="24" viewBox="0 0 40 24" aria-hidden="true">
      {wrap === 'behind' ? (
        <>
          {shape}
          {text}
        </>
      ) : (
        <>
          {text}
          {shape}
        </>
      )}
    </svg>
  );
}

/** Only what differs from `old`: the change of the dialog. */
export function layoutChange(old: DrawingLayout, now: DrawingLayout): Partial<DrawingLayout> {
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(now)) {
    if (k === 'original') continue;
    if (JSON.stringify(v) !== JSON.stringify(old[k as keyof DrawingLayout])) out[k] = v;
  }
  // A place set by hand says itself what it is counted from.
  if ('vertical' in out) delete out.moveWithText;
  // The first floating position is the default one unless it was edited.
  if (now.wrap === 'inline')
    for (const k of ['horizontal', 'vertical', 'moveWithText', 'dist', 'wrapText']) delete out[k];
  return out as Partial<DrawingLayout>;
}

/** Where an object in line with the text goes when it starts to float. */
const START: Record<AxisName, DrawingAxis> = {
  horizontal: { relative: 'column', offset: 0 },
  vertical: { relative: 'paragraph', offset: 0 },
};

/**
 * Layout of the picture, shape, text box or group at the selection: position, text wrapping and
 * size, one undo step (`setDrawingLayout`).
 */
export function DrawingLayoutDialog({
  tab: first,
  run,
  query,
  onError,
  language,
  onClose,
}: {
  tab: LayoutTab;
  run: (cmd: EditCommand) => Promise<EditResult | null>;
  query: (cmd: EditCommand) => Promise<EditResult | null>;
  onError: (code: string) => void;
  language: string;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [tab, setTab] = useState<LayoutTab>(first);
  const [old, setOld] = useState<DrawingLayout | null>(null);
  const [now, setNow] = useState<DrawingLayout | null>(null);
  const [lock, setLock] = useState(true);
  useEffect(() => {
    let live = true;
    void query({ cmd: 'drawingLayout' }).then((r) => {
      if (!live) return;
      const l = r?.drawingLayout ?? null;
      if (!l) onClose();
      setOld(l);
      setNow(l);
    });
    return () => {
      live = false;
    };
    // Read once, when the dialog opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  if (!old || !now) return null;
  const set = (v: Partial<DrawingLayout>) => setNow({ ...now, ...v });
  const inline = now.wrap === 'inline';
  const sides = now.wrap === 'square' || now.wrap === 'tight' || now.wrap === 'through';
  const apply = async () => {
    const change = layoutChange(old, now);
    if (Object.keys(change).length > 0) {
      const r = await run({ cmd: 'setDrawingLayout', ...change });
      if (r?.error) onError(r.error);
    }
    onClose();
  };
  const length = (
    testId: string,
    label: string,
    pt: number,
    onChange: (pt: number) => void,
    signed = false,
  ) => (
    <Length
      label={label}
      twips={Math.round(pt * 20)}
      language={language}
      signed={signed}
      onChange={(tw) => onChange(tw / 20)}
      testId={testId}
    />
  );
  const axis = (name: AxisName) => {
    const a = now[name] ?? START[name];
    const put = (v: Partial<DrawingAxis>) =>
      set({
        [name]: { ...a, ...v },
        ...(name === 'vertical' && v.relative ? { moveWithText: v.relative === 'paragraph' } : {}),
      });
    const known: readonly string[] = FROM[name];
    const from = (testId: string) => (
      <label>
        {t('drawingLayout.relativeTo')}
        <select
          data-testid={testId}
          value={a.relative}
          onChange={(e) => put({ relative: e.target.value })}
        >
          {/* A reference only a file can have stays as it is. */}
          {[...known, ...(known.includes(a.relative) ? [] : [a.relative])].map((r) => (
            <option key={r} value={r}>
              {t(`drawingLayout.from.${r}`)}
            </option>
          ))}
        </select>
      </label>
    );
    const aligned = a.align !== undefined;
    const id = name === 'horizontal' ? 'x' : 'y';
    return (
      <fieldset disabled={inline}>
        <legend>{t(`picture.${name}`)}</legend>
        <div className={styles.line}>
          <label className={styles.lead}>
            <input
              type="radio"
              name={`layout-${id}`}
              data-testid={`layout-${id}-aligned`}
              checked={aligned}
              onChange={() => put({ align: ALIGN[name][0] })}
            />
            {t('drawingLayout.alignment')}
          </label>
          <select
            aria-label={`${t(`picture.${name}`)}: ${t('drawingLayout.alignment')}`}
            data-testid={`layout-${id}-align`}
            disabled={!aligned}
            value={a.align ?? ALIGN[name][0]}
            onChange={(e) => put({ align: e.target.value })}
          >
            {ALIGN[name].map((v) => (
              <option key={v} value={v}>
                {t(`drawingLayout.align.${v}`)}
              </option>
            ))}
          </select>
        </div>
        <div className={styles.line}>
          <label className={styles.lead}>
            <input
              type="radio"
              name={`layout-${id}`}
              data-testid={`layout-${id}-absolute`}
              checked={!aligned}
              onChange={() => put({ align: undefined })}
            />
            {t('drawingLayout.absolute')}
          </label>
          {length(
            `picture-${id}`,
            t('drawingLayout.distance'),
            a.offset,
            (offset) => put({ offset, align: undefined }),
            true,
          )}
          {from(`layout-${id}-from`)}
        </div>
      </fieldset>
    );
  };
  const check = (key: 'moveWithText' | 'locked' | 'overlap' | 'inCell') => (
    <label>
      <input
        type="checkbox"
        data-testid={`layout-${key}`}
        disabled={inline}
        checked={now[key]}
        onChange={(e) => set({ [key]: e.target.checked })}
      />
      {t(`drawingLayout.${key}`)}
    </label>
  );
  const side = (key: 'width' | 'height') => (pt: number) => {
    const other = key === 'width' ? 'height' : 'width';
    const k = old[key] > 0 ? pt / old[key] : 1;
    set({ [key]: pt, ...(lock && pt > 0 ? { [other]: old[other] * k } : {}) });
  };
  const dist = (i: 0 | 1 | 2 | 3) => (pt: number) => {
    const d: DrawingLayout['dist'] = [...now.dist];
    d[i] = pt;
    set({ dist: d });
  };
  const id = first === 'size' ? 'drawing-size' : 'picture-position';
  const { original } = now;
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('drawingLayout.title')}
      testId={id}
      width={560}
      footer={
        <>
          <button type="button" className={editor.dialogButton} onClick={onClose}>
            {t('security.cancel')}
          </button>
          <button
            type="button"
            className={editor.dialogPrimary}
            data-testid={`${id}-ok`}
            onClick={() => void apply()}
          >
            {t('pageSetup.ok')}
          </button>
        </>
      }
    >
      <DialogTabs
        label={t('drawingLayout.title')}
        testId="layout-tab"
        tabs={(['position', 'wrap', 'size'] as const).map((v) => ({
          id: v,
          label: t(`drawingLayout.tab.${v}`),
        }))}
        value={tab}
        onChange={setTab}
      />
      {tab === 'position' && (
        <div className={styles.page}>
          {inline && <p className={styles.note}>{t('drawingLayout.inlineNote')}</p>}
          {axis('horizontal')}
          {axis('vertical')}
          <div className={styles.checks}>
            {check('moveWithText')}
            {check('overlap')}
            {check('locked')}
            {check('inCell')}
          </div>
        </div>
      )}
      {tab === 'wrap' && (
        <div className={styles.page}>
          <div className={styles.wraps} role="radiogroup" aria-label={t('drawingLayout.wrapping')}>
            {WRAPS.map((w) => (
              <button
                key={w}
                type="button"
                role="radio"
                aria-checked={now.wrap === w}
                data-testid={`layout-wrap-${w}`}
                onClick={() => set({ wrap: w })}
              >
                <WrapPicture wrap={w} />
                {t(w === 'through' ? 'commands.picture.through' : `docChart.wrap.${w}`)}
              </button>
            ))}
          </div>
          <fieldset disabled={!sides}>
            <legend>{t('drawingLayout.wrapSide')}</legend>
            <div className={styles.line}>
              {SIDES.map((v) => (
                <label key={v}>
                  <input
                    type="radio"
                    name="layout-sides"
                    data-testid={`layout-side-${v}`}
                    checked={now.wrapText === v}
                    onChange={() => set({ wrapText: v })}
                  />
                  {t(`drawingLayout.side.${v}`)}
                </label>
              ))}
            </div>
          </fieldset>
          <fieldset disabled={!sides && now.wrap !== 'topAndBottom'}>
            <legend>{t('drawingLayout.distanceText')}</legend>
            <div className={styles.sizes}>
              {(
                [
                  ['top', 0],
                  ['left', 2],
                  ['bottom', 1],
                  ['right', 3],
                ] as const
              ).map(([name, i]) => (
                <div key={name}>
                  {length(
                    `layout-dist-${name}`,
                    t(`drawingLayout.align.${name}`),
                    now.dist[i],
                    dist(i),
                  )}
                </div>
              ))}
            </div>
          </fieldset>
        </div>
      )}
      {tab === 'size' && (
        <div className={styles.page}>
          <div className={styles.sizes}>
            {length('drawing-height', t('docRibbon.height'), now.height, side('height'))}
            {length('drawing-width', t('docRibbon.width'), now.width, side('width'))}
            {now.rotation !== undefined && (
              <label className={editor.field}>
                <span>{t('docRibbon.size.rotation')}</span>
                <input
                  type="number"
                  min={-360}
                  max={360}
                  data-testid="drawing-rotation"
                  value={Math.round(now.rotation)}
                  onChange={(e) => set({ rotation: Math.round(Number(e.target.value)) || 0 })}
                />
                <span className={editor.unit}>°</span>
              </label>
            )}
          </div>
          <div className={styles.checks}>
            <label>
              <input
                type="checkbox"
                data-testid="drawing-lock"
                checked={lock}
                onChange={(e) => setLock(e.target.checked)}
              />
              {t('docRibbon.size.lock')}
            </label>
          </div>
          {original && (
            <div className={styles.line}>
              <span>{t('drawingLayout.original')}</span>
              <button
                type="button"
                className={editor.dialogButton}
                data-testid="drawing-size-reset"
                onClick={() => set({ width: original[0], height: original[1], rotation: 0 })}
              >
                {t('docRibbon.size.reset')}
              </button>
            </div>
          )}
        </div>
      )}
    </Dialog>
  );
}
