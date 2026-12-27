/**
 * Format Shape pane of BlueDoc: fill and line, effects, text box of the shape at the selection
 * (ECMA-376 Part 1, §20.1.2.2.35 spPr, §21.1.2.1.1 bodyPr). It shows what the engine answers to
 * `shapeSettings`; every change is one command.
 */
import { useTranslation } from '@blueoffice/i18n';
import type {
  EditCommand,
  EditResult,
  PatternFills,
  ShapeGradient,
  ShapeSettings,
} from '@blueoffice/platform';
import { DialogTabs } from '@blueoffice/ui';
import { useEffect, useState, type ReactNode } from 'react';
import { Check, Choice, Color, Num } from '../chart/ChartFormatPane';
import styles from '../chart/ChartFormat.module.css';

type Query = (cmd: EditCommand) => Promise<EditResult | null>;
type Run = (cmd: EditCommand) => void;
type Style = ShapeSettings['style'];
type Page = 'paint' | 'effects' | 'text';
type FillKind = 'none' | 'solid' | 'gradient' | 'picture' | 'pattern';

type Focus = ShapeGradient['focus'];

const EMU = 12_700;
const DASHES = [
  'solid',
  'sysDot',
  'sysDash',
  'dash',
  'dashDot',
  'lgDash',
  'lgDashDot',
  'lgDashDotDot',
];
const COMPOUNDS = ['sng', 'dbl', 'thickThin', 'thinThick', 'tri'] as const;
const CAPS = ['sq', 'rnd', 'flat'] as const;
const JOINS = ['round', 'bevel', 'miter'] as const;
const ARROWS = ['none', 'triangle', 'arrow', 'stealth', 'diamond', 'oval'] as const;
const ARROW_SIZES = (['sm', 'med', 'lg'] as const).flatMap((w) =>
  (['sm', 'med', 'lg'] as const).map((len) => ({ w, len })),
);
const INSETS = ['insetLeft', 'insetTop', 'insetRight', 'insetBottom'] as const;

const hex = (n: number) => n.toString(16).padStart(6, '0').toUpperCase();
const css = (c: string) => `#${c}`;
const bare = (c: string) => c.replace('#', '');
const round = (n: number, digits = 1) => Number(n.toFixed(digits));
/** Percent of transparency of an opacity in 1/1000 %. */
const clear = (alpha: number | undefined) => round(100 - (alpha ?? 100_000) / 1000, 0);
const limit = (n: number, min: number, max: number) => Math.min(max, Math.max(min, n));

export function fillKind(s: ShapeSettings): FillKind {
  if (s.style.gradient) return 'gradient';
  if (s.style.picture) return 'picture';
  if (s.style.pattern) return 'pattern';
  return s.fill ? 'solid' : 'none';
}

/** Settings of an effect as the engine takes them in place of a preset. */
export const effectSettings = (v: Record<string, string | number>) =>
  `custom:${Object.entries(v)
    .map(([k, x]) => `${k}=${x}`)
    .join(';')}`;

const Section = ({ title, children }: { title: string; children: ReactNode }) => (
  <fieldset className={styles.section}>
    <legend>{title}</legend>
    {children}
  </fieldset>
);

/** A number kept between two bounds. */
function Amount({
  min,
  max,
  onSet,
  ...rest
}: {
  label: string;
  value: number;
  testId: string;
  min: number;
  max: number;
  onSet: (v: number) => void;
}) {
  return <Num {...rest} onCommit={(v) => v !== null && onSet(limit(v, min, max))} />;
}

function GradientFields({ g, run }: { g: ShapeGradient; run: Run }) {
  const { t } = useTranslation();
  const stops = g.stops.map((s) => ({
    pos: s.pos / 1000,
    color: hex(s.color),
    alpha: s.alpha / 1000,
  }));
  const [chosen, setChosen] = useState(0);
  const at = Math.min(chosen, stops.length - 1);
  const stop = stops[at];
  const send = (p: { kind?: string; angle?: number; stops?: typeof stops }) =>
    run({
      cmd: 'shapeGradient',
      kind: (p.kind ?? g.kind) as 'linear',
      angle: p.angle ?? g.angle / 60_000,
      focus: g.kind === 'linear' ? [50, 50, 50, 50] : (g.focus.map((x) => x / 1000) as Focus),
      stops: p.stops ?? stops,
    });
  const edit = (p: Partial<(typeof stops)[number]>) =>
    send({ stops: stops.map((s, i) => (i === at ? { ...s, ...p } : s)) });
  return (
    <>
      <Choice
        label={t('slideFormat.type')}
        value={g.kind}
        testId="shape-gradient-kind"
        options={[
          ['linear', t('slideFormat.linear')],
          ['circle', t('slideFormat.radial')],
          ['rect', t('slideFormat.rectangular')],
          ['shape', t('slideFormat.path')],
        ]}
        onChange={(kind) => send({ kind })}
      />
      {g.kind === 'linear' && (
        <Amount
          label={t('slideFormat.angle')}
          value={round(g.angle / 60_000)}
          testId="shape-gradient-angle"
          min={0}
          max={359.9}
          onSet={(angle) => send({ angle })}
        />
      )}
      <Choice
        label={t('slideFormat.stops')}
        value={String(at)}
        testId="shape-gradient-stop"
        options={stops.map((s, i) => [
          String(i),
          t('slideFormat.stopAt', { n: i + 1, pos: round(s.pos, 0) }),
        ])}
        onChange={(v) => setChosen(Number(v))}
      />
      <div className={styles.buttons}>
        <button
          type="button"
          data-testid="shape-gradient-add"
          disabled={stops.length >= 10}
          onClick={() => {
            const [a, b] = [stops[at], stops[at + 1] ?? stops[at - 1]];
            if (!a || !b) return;
            const mid = { ...a, pos: (a.pos + b.pos) / 2 };
            const all = [...stops, mid].sort((x, y) => x.pos - y.pos);
            setChosen(all.indexOf(mid));
            send({ stops: all });
          }}
        >
          {t('slideFormat.addStop')}
        </button>
        <button
          type="button"
          data-testid="shape-gradient-remove"
          disabled={stops.length <= 2}
          onClick={() => send({ stops: stops.filter((_, i) => i !== at) })}
        >
          {t('slideFormat.removeStop')}
        </button>
      </div>
      {stop && (
        <>
          <Color
            label={t('slideFormat.color')}
            value={css(stop.color)}
            testId="shape-gradient-color"
            onChange={(c) => c && edit({ color: bare(c) })}
          />
          <Amount
            label={t('slideFormat.stopPosition')}
            value={round(stop.pos)}
            testId="shape-gradient-pos"
            min={0}
            max={100}
            onSet={(pos) => edit({ pos })}
          />
          <Amount
            label={`${t('slideFormat.transparency')} (%)`}
            value={round(100 - stop.alpha, 0)}
            testId="shape-gradient-clear"
            min={0}
            max={100}
            onSet={(v) => edit({ alpha: 100 - v })}
          />
        </>
      )}
    </>
  );
}

function PatternFields({
  p,
  run,
  query,
}: {
  p: NonNullable<Style['pattern']>;
  run: Run;
  query: Query;
}) {
  const { t } = useTranslation();
  const [all, setAll] = useState<PatternFills['patterns']>([]);
  useEffect(() => {
    let live = true;
    void query({ cmd: 'patternFills' }).then(
      (r) => live && r?.patternFills && setAll(r.patternFills.patterns),
    );
    return () => {
      live = false;
    };
  }, [query]);
  const now = { preset: p.preset, fg: hex(p.fg), bg: hex(p.bg) };
  const send = (v: Partial<typeof now>) => run({ cmd: 'shapePattern', ...now, ...v });
  const names = all.length ? all.map((x) => x.preset) : [p.preset];
  return (
    <>
      <Choice
        label={t('slideFormat.pattern')}
        value={p.preset}
        testId="shape-pattern"
        options={names.map((n) => [
          n,
          n.startsWith('pct') ? `${n.slice(3)}%` : t(`shapeFormatDoc.patterns.${n}`),
        ])}
        onChange={(preset) => send({ preset })}
      />
      <Color
        label={t('slideFormat.foreground')}
        value={css(now.fg)}
        testId="shape-pattern-fg"
        onChange={(c) => c && send({ fg: bare(c) })}
      />
      <Color
        label={t('slideFormat.background')}
        value={css(now.bg)}
        testId="shape-pattern-bg"
        onChange={(c) => c && send({ bg: bare(c) })}
      />
    </>
  );
}

function PaintPage({
  s,
  run,
  query,
  onPicture,
}: {
  s: ShapeSettings;
  run: Run;
  query: Query;
  onPicture: () => void;
}) {
  const { t } = useTranslation();
  const kind = fillKind(s);
  const color = s.fill ?? '2E75B6';
  const lf = s.style.lineFormat;
  const pick = (k: FillKind) => {
    if (k === 'picture') onPicture();
    else if (k === 'gradient') run({ cmd: 'shapeGradient', variation: 'light', index: 1 });
    else if (k === 'pattern') run({ cmd: 'shapePattern', preset: 'pct5', fg: color, bg: 'FFFFFF' });
    else run({ cmd: 'pictureShapeFill', color: k === 'none' ? 'none' : color });
  };
  const arrow = (end: 'head' | 'tail') => {
    const own = lf?.[end];
    const size = `${own?.w || 'med'}-${own?.len || 'med'}`;
    return (
      <>
        <Choice
          label={t(`slideFormat.${end}`)}
          value={own?.kind ?? 'none'}
          testId={`shape-${end}`}
          options={ARROWS.map((a) => [a, t(`slideFormat.arrows.${a}`)])}
          onChange={(k) =>
            run({
              cmd: 'shapeLineFormat',
              [end]: k === 'none' ? null : { kind: k, w: own?.w || 'med', len: own?.len || 'med' },
            })
          }
        />
        <Choice
          label={t(`slideFormat.${end}Size`)}
          value={size}
          disabled={!own}
          testId={`shape-${end}-size`}
          options={ARROW_SIZES.map(({ w, len }, i) => [
            `${w}-${len}`,
            t('slideFormat.arrowSize', { n: i + 1 }),
          ])}
          onChange={(v) => {
            const [w, len] = v.split('-');
            if (own) run({ cmd: 'shapeLineFormat', [end]: { kind: own.kind, w, len } });
          }}
        />
      </>
    );
  };
  return (
    <>
      {!s.open && (
        <Section title={t('slideFormat.fill')}>
          <Choice
            label={t('slideFormat.fillKind')}
            value={kind}
            testId="shape-fill-kind"
            options={(['none', 'solid', 'gradient', 'picture', 'pattern'] as const).map((k) => [
              k,
              t(`slideFormat.${k === 'none' ? 'noFill' : `${k}Fill`}`),
            ])}
            onChange={(k) => pick(k as FillKind)}
          />
          {kind === 'solid' && (
            <>
              <Color
                label={t('slideFormat.color')}
                value={css(color)}
                testId="shape-fill-color"
                onChange={(c) => c && run({ cmd: 'pictureShapeFill', color: bare(c) })}
              />
              <Amount
                label={`${t('slideFormat.transparency')} (%)`}
                value={clear(s.style.fillAlpha)}
                testId="shape-fill-clear"
                min={0}
                max={100}
                onSet={(fill) => run({ cmd: 'shapeTransparency', fill })}
              />
            </>
          )}
          {s.style.gradient && <GradientFields g={s.style.gradient} run={run} />}
          {s.style.pattern && <PatternFields p={s.style.pattern} run={run} query={query} />}
          {s.style.picture && (
            <div className={styles.buttons}>
              <button type="button" data-testid="shape-fill-picture" onClick={onPicture}>
                {t('slideFormat.insertPicture')}
              </button>
            </div>
          )}
          {(s.style.gradient || s.style.picture) && (
            <Check
              label={t('slideFormat.rotateWithShape')}
              checked={s.style.rotWithShape !== false}
              testId="shape-fill-rotate"
              onChange={(on) => run({ cmd: 'shapeRotateWithShape', on })}
            />
          )}
        </Section>
      )}
      <Section title={t('slideFormat.line')}>
        <Choice
          label={t('slideFormat.lineKind')}
          value={s.line ? 'solid' : 'none'}
          testId="shape-line-kind"
          options={[
            ['none', t('slideFormat.noLine')],
            ['solid', t(lf?.gradient ? 'slideFormat.gradientLine' : 'slideFormat.solidLine')],
          ]}
          onChange={(k) =>
            run({ cmd: 'pictureShapeOutline', color: k === 'none' ? 'none' : '1F4E79' })
          }
        />
        {s.line && (
          <>
            <Color
              label={t('slideFormat.color')}
              value={css(s.line.color)}
              testId="shape-line-color"
              onChange={(c) => c && run({ cmd: 'pictureShapeOutline', color: bare(c) })}
            />
            <Amount
              label={`${t('slideFormat.transparency')} (%)`}
              value={clear(s.style.lineAlpha)}
              testId="shape-line-clear"
              min={0}
              max={100}
              onSet={(line) => run({ cmd: 'shapeTransparency', line })}
            />
            <Amount
              label={`${t('slideFormat.width')} (pt)`}
              value={round(s.line.weight, 2)}
              testId="shape-line-width"
              min={0.25}
              max={1584}
              onSet={(weight) => run({ cmd: 'pictureShapeOutline', weight })}
            />
            <Choice
              label={t('slideFormat.compound')}
              value={lf?.compound || 'sng'}
              testId="shape-line-compound"
              options={COMPOUNDS.map((c) => [c, t(`slideFormat.compounds.${c}`)])}
              onChange={(c) =>
                run({ cmd: 'shapeLineFormat', compound: c as (typeof COMPOUNDS)[number] })
              }
            />
            <Choice
              label={t('slideFormat.dash')}
              value={s.line.dash}
              testId="shape-line-dash"
              options={DASHES.map((d) => [d, t(`slideFormat.dashes.${d}`)])}
              onChange={(dash) => run({ cmd: 'pictureShapeOutline', dash })}
            />
            <Choice
              label={t('slideFormat.cap')}
              value={lf?.cap || 'flat'}
              testId="shape-line-cap"
              options={CAPS.map((c) => [c, t(`slideFormat.caps.${c}`)])}
              onChange={(c) => run({ cmd: 'shapeLineFormat', cap: c as (typeof CAPS)[number] })}
            />
            <Choice
              label={t('slideFormat.join')}
              value={lf?.join || 'round'}
              testId="shape-line-join"
              options={JOINS.map((j) => [j, t(`slideFormat.joins.${j}`)])}
              onChange={(j) => run({ cmd: 'shapeLineFormat', join: j as (typeof JOINS)[number] })}
            />
            {s.open && (
              <>
                {arrow('head')}
                {arrow('tail')}
              </>
            )}
          </>
        )}
      </Section>
    </>
  );
}

function EffectsPage({ s, run }: { s: ShapeSettings; run: Run }) {
  const { t } = useTranslation();
  const e = s.style.effects ?? {};
  type Kind = 'shadow' | 'reflection' | 'glow' | 'softEdge';
  const set = (kind: Kind, v: Record<string, string | number> | string) =>
    run({
      cmd: 'shapeEffect',
      kind,
      preset: typeof v === 'string' ? v : effectSettings(v),
    });
  const shadow = {
    inner: e.shadow?.inner ? 1 : 0,
    color: hex(e.shadow?.color ?? 0),
    transparency: clear(e.shadow?.alpha ?? 40_000),
    size: round((e.shadow?.sx || 100_000) / 1000, 0),
    blur: round((e.shadow?.blur ?? 4 * EMU) / EMU),
    angle: round((e.shadow?.dir ?? 2_700_000) / 60_000),
    distance: round((e.shadow?.dist ?? 3 * EMU) / EMU),
  };
  const reflection = {
    transparency: clear(e.reflection?.stA ?? 52_000),
    size: round((e.reflection?.endPos ?? 55_000) / 1000, 0),
    blur: round((e.reflection?.blur ?? 6350) / EMU),
    distance: round((e.reflection?.dist ?? 0) / EMU),
  };
  const glow = {
    size: round((e.glow?.rad ?? 8 * EMU) / EMU),
    color: hex(e.glow?.color ?? 0x2e75b6),
    transparency: clear(e.glow?.alpha ?? 40_000),
  };
  const amounts = <V extends Record<string, string | number>>(
    kind: Kind,
    now: V,
    fields: readonly (readonly [keyof V & string, string, number, number])[],
  ) =>
    fields.map(([key, label, min, max]) => (
      <Amount
        key={key}
        label={label}
        value={now[key] as number}
        testId={`shape-${kind}-${key}`}
        min={min}
        max={max}
        onSet={(v) => set(kind, { ...now, [key]: v })}
      />
    ));
  const pct = (key: string) => `${t(`slideFormat.${key}`)} (%)`;
  const pt = (key: string) => `${t(`slideFormat.${key}`)} (pt)`;
  return (
    <>
      <Section title={t('slideFormat.shadow')}>
        <Choice
          label={t('slideFormat.type')}
          value={e.shadow ? (e.shadow.inner ? 'inner' : 'outer') : 'none'}
          testId="shape-shadow-kind"
          options={[
            ['none', t('slideFormat.noEffect')],
            ['outer', t('slideFormat.shadow')],
            ['inner', t('slideFormat.innerShadows')],
          ]}
          onChange={(k) =>
            set('shadow', k === 'none' ? 'none' : { ...shadow, inner: k === 'inner' ? 1 : 0 })
          }
        />
        {e.shadow && (
          <>
            <Color
              label={t('slideFormat.color')}
              value={css(shadow.color)}
              testId="shape-shadow-color"
              onChange={(c) => c && set('shadow', { ...shadow, color: bare(c) })}
            />
            {amounts('shadow', shadow, [
              ['transparency', pct('transparency'), 0, 100],
              ...(e.shadow.inner ? [] : [['size', pct('effectSize'), 1, 200] as const]),
              ['blur', pt('blur'), 0, 100],
              ['angle', t('slideFormat.angle'), 0, 359.9],
              ['distance', pt('distance'), 0, 200],
            ])}
          </>
        )}
      </Section>
      <Section title={t('slideFormat.reflection')}>
        <Check
          label={t('slideFormat.reflection')}
          checked={!!e.reflection}
          testId="shape-reflection"
          onChange={(on) => set('reflection', on ? reflection : 'none')}
        />
        {e.reflection &&
          amounts('reflection', reflection, [
            ['transparency', pct('transparency'), 0, 100],
            ['size', pct('effectSize'), 0, 100],
            ['blur', pt('blur'), 0, 100],
            ['distance', pt('distance'), 0, 100],
          ])}
      </Section>
      <Section title={t('slideFormat.glow')}>
        <Check
          label={t('slideFormat.glow')}
          checked={!!e.glow}
          testId="shape-glow"
          onChange={(on) => set('glow', on ? glow : 'none')}
        />
        {e.glow && (
          <>
            <Color
              label={t('slideFormat.color')}
              value={css(glow.color)}
              testId="shape-glow-color"
              onChange={(c) => c && set('glow', { ...glow, color: bare(c) })}
            />
            {amounts('glow', glow, [
              ['size', pt('effectSize'), 0, 150],
              ['transparency', pct('transparency'), 0, 100],
            ])}
          </>
        )}
      </Section>
      <Section title={t('slideFormat.softEdges')}>
        <Amount
          label={pt('effectSize')}
          value={round((e.softEdge ?? 0) / EMU)}
          testId="shape-soft-edge"
          min={0}
          max={100}
          onSet={(v) => set('softEdge', v ? String(v) : 'none')}
        />
      </Section>
    </>
  );
}

function TextPage({ s, run }: { s: ShapeSettings; run: Run }) {
  const { t } = useTranslation();
  return (
    <Section title={t('slideFormat.textBox')}>
      <Choice
        label={t('slideFormat.anchor')}
        value={s.anchor}
        testId="shape-anchor"
        options={(['t', 'ctr', 'b'] as const).map((a) => [a, t(`slideFormat.anchors.${a}`)])}
        onChange={(anchor) =>
          run({ cmd: 'shapeTextAnchor', anchor: anchor as ShapeSettings['anchor'] })
        }
      />
      <Choice
        label={t('slideFormat.textDirection')}
        value={s.style.vert ?? 'horz'}
        testId="shape-vert"
        options={(['horz', 'vert', 'vert270'] as const).map((v) => [
          v,
          t(`docRibbon.shape.direction.${v}`),
        ])}
        onChange={(vert) => run({ cmd: 'shapeTextLayout', vert: vert as 'horz' })}
      />
      <Check
        label={t('slideFormat.autofits.resize')}
        checked={!!s.style.autoFit}
        testId="shape-autofit"
        onChange={(autoFit) => run({ cmd: 'shapeTextLayout', autoFit })}
      />
      {INSETS.map((key, i) => (
        <Amount
          key={key}
          label={`${t(`slideFormat.${key}`)} (pt)`}
          value={round(s.insets[i] ?? 0, 2)}
          testId={`shape-${key}`}
          min={0}
          max={1584}
          onSet={(v) =>
            run({
              cmd: 'shapeTextInsets',
              insets: s.insets.map((x, k) => (k === i ? v : x)) as ShapeSettings['insets'],
            })
          }
        />
      ))}
      <Check
        label={t('slideFormat.wrap')}
        checked={!s.style.noWrap}
        testId="shape-wrap"
        onChange={(wrap) => run({ cmd: 'shapeTextLayout', wrap })}
      />
    </Section>
  );
}

export function FormatShapePane({
  edit,
  query,
  run,
  onPicture,
}: {
  /** Asked again whenever the engine answers an edit. */
  edit: EditResult | null;
  query: Query;
  run: Run;
  /** Fill with a picture: the host asks for the file. */
  onPicture: () => void;
}) {
  const { t } = useTranslation();
  const [s, setS] = useState<ShapeSettings | null>(null);
  const [page, setPage] = useState<Page>('paint');
  const some = !!edit?.format.shapeTools;
  useEffect(() => {
    let live = true;
    const ask = some
      ? query({ cmd: 'shapeSettings' }).then((r) => r?.shapeSettings ?? null)
      : Promise.resolve(null);
    void ask.then((x) => live && setS(x));
    return () => {
      live = false;
    };
  }, [query, edit, some]);
  if (!s)
    return (
      <div className={styles.pane} data-testid="format-shape-pane">
        <p className={styles.empty}>{t('slideFormat.selectOne')}</p>
      </div>
    );
  const pages: { id: Page; label: string }[] = [
    { id: 'paint', label: t('slideFormat.fillLine') },
    { id: 'effects', label: t('slideFormat.effects') },
    ...(s.open ? [] : [{ id: 'text' as const, label: t('slideFormat.textBox') }]),
  ];
  const shown = pages.some((p) => p.id === page) ? page : 'paint';
  return (
    <div className={styles.pane} data-testid="format-shape-pane">
      <DialogTabs
        tabs={pages}
        value={shown}
        onChange={setPage}
        testId="format-shape-tab"
        label={t('slideFormat.options')}
      />
      {shown === 'paint' && <PaintPage s={s} run={run} query={query} onPicture={onPicture} />}
      {shown === 'effects' && <EffectsPage s={s} run={run} />}
      {shown === 'text' && <TextPage s={s} run={run} />}
    </div>
  );
}
