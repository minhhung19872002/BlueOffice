/**
 * Design tab of BlueDoc: page colour, page borders (line and art borders drawn with
 * BlueOffice's own motifs), watermarks, document themes and paragraph-spacing style
 * sets. Every control sends one engine command (one undo step); dialogs read the
 * current state with `{ cmd: 'design' }`.
 */
import { useTranslation } from '@blueoffice/i18n';
import type {
  DesignState,
  EditCommand,
  EditResult,
  PageBorderDisplay,
  PageBordersSpec,
  WatermarkSpec,
} from '@blueoffice/platform';
import { Dialog, Popover } from '@blueoffice/ui';
import { ChevronDown, X } from 'lucide-react';
import { useEffect, useState, type ReactNode } from 'react';
import { cssColor } from './DocColorPalette';
import { deleteThemeSet, loadThemeSets } from './themeSets';
import styles from './Editor.module.css';
import own from './PageBackgroundDialogs.module.css';

type Run = (cmd: EditCommand) => Promise<EditResult | null>;

/** Line styles offered (§17.18.2 ST_Border). */
export const LINE_STYLES = ['single', 'double', 'dotted', 'dashed', 'thick', 'dotDash'] as const;

/** Line widths in eighths of a point (¼ … 6 pt). */
export const LINE_WIDTHS = [2, 4, 6, 8, 12, 18, 24, 36, 48];

/** Art styles with a BlueOffice motif (same set as `bo_layout::ArtMotif`). */
export const ART_STYLES = [
  'basicBlackDots',
  'basicWhiteDots',
  'basicBlackSquares',
  'basicWhiteSquares',
  'diamondsGray',
  'triangles',
  'zigZag',
  'waveline',
  'checkered',
  'sawtooth',
];

/** Watermark text presets (labels in `design.presets`). */
export const WATERMARK_PRESETS = {
  confidential: ['confidential', 'internal'],
  drafts: ['draft', 'sample'],
  notices: ['copy', 'urgent'],
} as const;

/** Spacing of the style sets (mirrors `bo_edit::design::STYLE_SETS`): pt after, line. */
export const STYLE_SET_SPACING: Record<string, [number, number]> = {
  compact: [0, 1],
  snug: [3, 1.05],
  balanced: [6, 1.15],
  roomy: [9, 1.3],
  airy: [10, 1.5],
  double: [12, 2],
};

/** Fonts offered for text watermarks. */
const WATERMARK_FONTS = ['Calibri', 'Cambria', 'Arial', 'Times New Roman'];

/** Ask the engine for the Design tab state. */
function useDesign(run: Run): DesignState | null {
  const [state, setState] = useState<DesignState | null>(null);
  useEffect(() => {
    let alive = true;
    void run({ cmd: 'design' }).then((r) => {
      if (alive && r?.design) setState(r.design);
    });
    return () => {
      alive = false;
    };
  }, [run]);
  return state;
}

const HEX = /^#?([0-9a-f]{6})$/i;

/** `RRGGBB` of a typed colour, or null. */
export function parseHex(v: string): string | null {
  const m = HEX.exec(v.trim());
  return m?.[1] ? m[1].toUpperCase() : null;
}

/**
 * One tile of an art motif, centred on (cx, cy), `along` × `across` points
 * (`horizontal`: the edge runs along x). Mirrors `bo_layout`'s motif drawing.
 */
export function motifTile(
  style: string,
  cx: number,
  cy: number,
  along: number,
  across: number,
  horizontal: boolean,
  color: string,
  key: string,
): ReactNode {
  const p = (u: number, v: number) => (horizontal ? [cx + u, cy + v] : [cx + v, cy + u]);
  const pts = (list: [number, number][]) => list.map(([u, v]) => p(u, v).join(',')).join(' ');
  const a = along / 2;
  const s = across / 2;
  const r = Math.min(a, s);
  const [x, y] = p(0, 0);
  switch (style) {
    case 'basicBlackDots':
      return <circle key={key} cx={x} cy={y} r={r * 0.6} fill={color} />;
    case 'basicWhiteDots':
      return (
        <circle
          key={key}
          cx={x}
          cy={y}
          r={r * 0.55}
          fill="none"
          stroke={color}
          strokeWidth={r * 0.25}
        />
      );
    case 'basicBlackSquares':
      return (
        <rect
          key={key}
          x={x! - r * 0.6}
          y={y! - r * 0.6}
          width={r * 1.2}
          height={r * 1.2}
          fill={color}
        />
      );
    case 'basicWhiteSquares':
      return (
        <rect
          key={key}
          x={x! - r * 0.55}
          y={y! - r * 0.55}
          width={r * 1.1}
          height={r * 1.1}
          fill="none"
          stroke={color}
          strokeWidth={r * 0.2}
        />
      );
    case 'diamondsGray':
      return (
        <polygon
          key={key}
          points={pts([
            [-a * 0.85, 0],
            [0, -s * 0.85],
            [a * 0.85, 0],
            [0, s * 0.85],
          ])}
          fill={color}
        />
      );
    case 'triangles':
      return (
        <polygon
          key={key}
          points={pts([
            [-a * 0.8, s * 0.75],
            [0, -s * 0.75],
            [a * 0.8, s * 0.75],
          ])}
          fill={color}
        />
      );
    case 'zigZag':
      return (
        <polyline
          key={key}
          points={pts([
            [-a, s * 0.6],
            [0, -s * 0.6],
            [a, s * 0.6],
          ])}
          fill="none"
          stroke={color}
          strokeWidth={across * 0.14}
        />
      );
    case 'waveline': {
      const [x0, y0] = p(-a, 0);
      const [c1x, c1y] = p(-a / 2, -s * 1.1);
      const [c2x, c2y] = p(a / 2, s * 1.1);
      const [x1, y1] = p(a, 0);
      return (
        <path
          key={key}
          d={`M${x0} ${y0}Q${c1x} ${c1y} ${x} ${y}Q${c2x} ${c2y} ${x1} ${y1}`}
          fill="none"
          stroke={color}
          strokeWidth={across * 0.14}
        />
      );
    }
    case 'checkered':
      return (
        <g key={key} fill={color}>
          <polygon
            points={pts([
              [-a, -s],
              [0, -s],
              [0, 0],
              [-a, 0],
            ])}
          />
          <polygon
            points={pts([
              [0, 0],
              [a, 0],
              [a, s],
              [0, s],
            ])}
          />
        </g>
      );
    case 'sawtooth':
      return (
        <polygon
          key={key}
          points={pts([
            [-a, s],
            [a, -s],
            [a, s],
          ])}
          fill={color}
        />
      );
    default:
      return null;
  }
}

/** A strip of `n` motif tiles (art style samples). */
export function MotifSample({ style, color = 'currentColor' }: { style: string; color?: string }) {
  const tiles = [0, 1, 2, 3, 4].map((i) =>
    motifTile(style, 6 + i * 12, 6, 12, 12, true, color, `${i}`),
  );
  return (
    <svg width={60} height={12} viewBox="0 0 60 12" aria-hidden="true" data-motif={style}>
      {tiles}
    </svg>
  );
}

/** Miniature page with the borders of `spec` (a 120 × 170 sheet). */
export function BorderPreview({ spec }: { spec: PageBordersSpec | null }) {
  const W = 120;
  const H = 170;
  const items: ReactNode[] = [];
  if (spec) {
    const color = cssColor(spec.color, '#000000');
    const art = ART_STYLES.includes(spec.style);
    const w = art ? Math.max(4, spec.size / 2) : Math.max(0.75, spec.size / 8);
    const inset = spec.offsetFromPage ? 6 + w / 2 : 14 + w / 2;
    const [top, left, bottom, right] = spec.sides ?? [true, true, true, true];
    const edges: [boolean, boolean, number, number, number][] = [
      [top, true, inset, inset - w / 2, W - inset + w / 2],
      [bottom, true, H - inset, inset - w / 2, W - inset + w / 2],
      [left, false, inset, inset + (art ? w / 2 : -w / 2), H - inset - (art ? w / 2 : -w / 2)],
      [right, false, W - inset, inset + (art ? w / 2 : -w / 2), H - inset - (art ? w / 2 : -w / 2)],
    ];
    edges.forEach(([on, horizontal, at, from, to], e) => {
      if (!on) return;
      if (art) {
        const n = Math.max(1, Math.round((to - from) / w));
        const step = (to - from) / n;
        for (let i = 0; i < n; i++) {
          const c = from + step * (i + 0.5);
          items.push(
            motifTile(
              spec.style,
              horizontal ? c : at,
              horizontal ? at : c,
              step,
              w,
              horizontal,
              color,
              `${e}-${i}`,
            ),
          );
        }
        return;
      }
      const dash =
        spec.style === 'dotted'
          ? `${w} ${w * 2}`
          : spec.style === 'dashed'
            ? `${w * 3} ${w * 2}`
            : undefined;
      const line = (off: number, k: string, sw: number) =>
        horizontal ? (
          <line
            key={k}
            x1={from}
            y1={at + off}
            x2={to}
            y2={at + off}
            stroke={color}
            strokeWidth={sw}
            strokeDasharray={dash}
          />
        ) : (
          <line
            key={k}
            x1={at + off}
            y1={from}
            x2={at + off}
            y2={to}
            stroke={color}
            strokeWidth={sw}
            strokeDasharray={dash}
          />
        );
      if (spec.style === 'double') {
        const sw = Math.max(0.5, w / 3);
        items.push(line(-sw, `${e}a`, sw), line(sw, `${e}b`, sw));
      } else {
        items.push(line(0, `${e}`, spec.style === 'thick' ? w * 1.5 : w));
      }
      if (spec.shadow && (e === 1 || e === 3)) items.push(line(w, `${e}s`, w));
    });
  }
  return (
    <svg
      className={own.preview}
      width={W}
      height={H}
      viewBox={`0 0 ${W} ${H}`}
      data-testid="borders-preview"
      role="img"
    >
      <rect x={0} y={0} width={W} height={H} fill="#ffffff" stroke="#c8c8c8" />
      {[0, 1, 2, 3, 4, 5, 6].map((i) => (
        <rect key={i} x={24} y={32 + i * 16} width={72} height={4} fill="#d6d6d6" />
      ))}
      {items}
    </svg>
  );
}

/** Content of Design › Watermark ▾: text presets, custom watermark, remove. */
export function WatermarkPanel({
  run,
  close,
  onCustom,
  saved,
  actions,
}: {
  run: Run;
  close: () => void;
  onCustom: () => void;
  /** One's own watermarks. */
  saved?: ReactNode;
  actions?: ReactNode;
}) {
  const { t } = useTranslation();
  return (
    <div className={styles.menu} role="menu">
      {Object.entries(WATERMARK_PRESETS).map(([group, presets]) => (
        <div key={group} role="group" aria-label={t(`design.presetGroups.${group}`)}>
          <div className={own.galleryHeading}>{t(`design.presetGroups.${group}`)}</div>
          <div className={own.watermarks}>
            {presets.flatMap((p) =>
              [true, false].map((diagonal) => {
                const text = t(`design.presets.${p}`);
                const name = t(`design.watermark.${diagonal ? 'diagonal' : 'horizontal'}`);
                return (
                  <button
                    key={`${p}${diagonal}`}
                    type="button"
                    role="menuitem"
                    data-preset={diagonal ? p : `${p}-horizontal`}
                    className={own.watermarkTile}
                    title={`${text} (${name})`}
                    aria-label={`${text} (${name})`}
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={() => {
                      close();
                      void run({ cmd: 'setWatermark', watermark: { text, diagonal } });
                    }}
                  >
                    <span aria-hidden="true" className={diagonal ? own.presetSample : undefined}>
                      {text}
                    </span>
                  </button>
                );
              }),
            )}
          </div>
        </div>
      ))}
      {saved}
      <button
        type="button"
        role="menuitem"
        data-command="design.customWatermark"
        onMouseDown={(e) => e.preventDefault()}
        onClick={() => {
          close();
          onCustom();
        }}
      >
        {t('commands.design.customWatermark')}
      </button>
      <button
        type="button"
        role="menuitem"
        data-command="design.removeWatermark"
        onMouseDown={(e) => e.preventDefault()}
        onClick={() => {
          close();
          void run({ cmd: 'setWatermark' });
        }}
      >
        {t('commands.design.removeWatermark')}
      </button>
      {actions}
    </div>
  );
}

/** Content of Design › Themes ▾ (BlueOffice themes: own palettes and font pairs), then `actions`. */
export function ThemePanel({
  run,
  close,
  actions,
}: {
  run: Run;
  close: () => void;
  actions?: ReactNode;
}) {
  const { t } = useTranslation();
  const design = useDesign(run);
  return (
    <>
      {design ? (
        <div className={own.themes} role="menu">
          {design.themes.map((th) => (
            <button
              key={th.id}
              type="button"
              role="menuitemradio"
              aria-checked={design.theme === th.id}
              data-theme-id={th.id}
              className={own.themeTile}
              title={t('design.themeFonts', { major: th.major, minor: th.minor })}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => {
                close();
                void run({ cmd: 'applyTheme', id: th.id });
              }}
            >
              <span className={own.themePage} aria-hidden="true">
                <span style={{ color: `#${th.colors[2]}` }}>
                  <span style={{ fontFamily: `'${th.major}'` }}>A</span>
                  <span style={{ fontFamily: `'${th.minor}'` }}>a</span>
                </span>
                <span className={own.themeStrip}>
                  {th.colors.slice(4, 10).map((c) => (
                    <span key={c} style={{ background: `#${c}` }} />
                  ))}
                </span>
              </span>
              <span className={own.themeName}>{t(`design.themes.${th.id}`)}</span>
            </button>
          ))}
        </div>
      ) : (
        <div className={styles.hint}>…</div>
      )}
      {actions}
    </>
  );
}

/**
 * Document style sets (Design › Document Formatting): the look of Title, Heading 1 and
 * Heading 2 per set, mirroring `bo_edit::design::DOC_STYLE_SETS` (half-points, bold, caps).
 */
export const DOCUMENT_STYLE_SETS: {
  id: string;
  title: [number, boolean, boolean];
  heading1: [number, boolean, boolean];
}[] = [
  { id: 'standard', title: [56, false, false], heading1: [32, false, false] },
  { id: 'capital', title: [52, false, true], heading1: [28, true, true] },
  { id: 'lotus', title: [64, true, false], heading1: [30, true, false] },
  { id: 'river', title: [48, false, false], heading1: [28, false, true] },
  { id: 'harbor', title: [60, true, true], heading1: [32, true, false] },
  { id: 'quiet', title: [44, false, false], heading1: [26, false, false] },
  { id: 'bold', title: [72, true, false], heading1: [36, true, false] },
];

type LookOf = [size: number, bold: boolean, caps: boolean];

/** A miniature page in the looks of a style set. */
function StyleSetTile({
  id,
  name,
  title,
  heading1,
  scale,
  role,
  disabled,
  onPick,
}: {
  id: string;
  name: string;
  title: LookOf;
  heading1: LookOf;
  scale: number;
  /** `menuitem` in the drop-down; plain buttons on the ribbon. */
  role?: 'menuitem';
  disabled?: boolean;
  onPick: () => void;
}) {
  const { t } = useTranslation();
  const look = ([size, bold, caps]: LookOf) => ({
    fontSize: `${Math.max(5, (size / 2) * scale)}px`,
    fontWeight: bold ? 700 : 400,
    textTransform: caps ? ('uppercase' as const) : undefined,
  });
  return (
    <button
      type="button"
      role={role}
      data-document-style-set={id}
      className={own.styleSetTile}
      title={name}
      aria-label={name}
      disabled={disabled}
      onMouseDown={(e) => e.preventDefault()}
      onClick={onPick}
    >
      <span className={own.miniPage} aria-hidden="true">
        <span className={own.miniTitle} style={look(title)}>
          {t('design.sampleTitle')}
        </span>
        <span className={own.miniHeading} style={look(heading1)}>
          {t('design.sampleHeading')}
        </span>
        {role ? (
          <span className={own.miniBody} style={{ gap: '2px' }}>
            {[0, 1, 2].map((i) => (
              <span key={i} />
            ))}
          </span>
        ) : (
          <span className={own.miniText}>{t('design.sampleBody')}</span>
        )}
      </span>
      {role && <span className={own.styleSetName}>{name}</span>}
    </button>
  );
}

/** Miniature pages of the document style sets, one button each. */
function StyleSetTiles({
  run,
  close,
  ...tile
}: {
  run: Run;
  close?: () => void;
  disabled?: boolean;
  scale: number;
  role?: 'menuitem';
}) {
  const { t } = useTranslation();
  return DOCUMENT_STYLE_SETS.map((set) => (
    <StyleSetTile
      key={set.id}
      {...set}
      {...tile}
      name={t(`design.documentStyleSets.${set.id}`)}
      onPick={() => {
        close?.();
        void run({ cmd: 'applyDocumentStyleSet', id: set.id });
      }}
    />
  ));
}

/** The arrow of the style sets: one's own, the ready-made ones, reset and save. */
function StyleSetMenu({
  run,
  close,
  label,
  onSave,
}: {
  run: Run;
  close: () => void;
  label: string;
  onSave: () => void;
}) {
  const { t } = useTranslation();
  const [mine, setMine] = useState(() => loadThemeSets().styles);
  return (
    <div role="menu" aria-label={label}>
      {mine.length > 0 && (
        <>
          <div className={own.galleryHeading}>{t('design.custom.own')}</div>
          <div className={own.styleSetGallery} role="presentation">
            {mine.map((s) => {
              const [title, heading1] = s.heads.map((h): LookOf => [h.size, h.bold, h.caps]);
              if (!title || !heading1) return null;
              return (
                <span key={s.name} className={own.ownSet} role="presentation">
                  <StyleSetTile
                    id={`own:${s.name}`}
                    name={s.name}
                    title={title}
                    heading1={heading1}
                    scale={0.33}
                    role="menuitem"
                    onPick={() => {
                      close();
                      void run({ cmd: 'applyHeadLooks', heads: s.heads });
                    }}
                  />
                  <DeleteSet
                    name={s.name}
                    onDelete={() => setMine(deleteThemeSet('styles', s.name).styles)}
                  />
                </span>
              );
            })}
          </div>
          <div className={own.galleryHeading}>{t('design.custom.builtIn')}</div>
        </>
      )}
      <div className={own.styleSetGallery} role="presentation">
        <StyleSetTiles run={run} close={close} scale={0.33} role="menuitem" />
      </div>
      <MenuLine
        id="reset"
        label={t('design.custom.resetStyleSet')}
        onPick={() => {
          close();
          void run({ cmd: 'applyDocumentStyleSet', id: 'standard' });
        }}
      />
      <MenuLine
        id="save"
        label={t('design.custom.saveStyleSet')}
        onPick={() => {
          close();
          onSave();
        }}
      />
    </div>
  );
}

/** The small button that deletes an own set. */
function DeleteSet({ name, onDelete }: { name: string; onDelete: () => void }) {
  const { t } = useTranslation();
  const label = t('design.custom.delete', { name });
  return (
    <button
      type="button"
      role="menuitem"
      className={own.ownDelete}
      title={label}
      aria-label={label}
      onMouseDown={(e) => e.preventDefault()}
      onClick={onDelete}
    >
      <X size={14} />
    </button>
  );
}

/**
 * Design › Style Set: the document style sets as page tiles on the ribbon (fewer in a narrow
 * window, see the style sheet) and, under the arrow, all of them with their names.
 */
export function DocumentStyleSetGallery({
  run,
  disabled,
  compact,
  onSave,
}: {
  run: Run;
  disabled: boolean;
  /** Save as a New Style Set…. */
  onSave: () => void;
  /** Only the drop-down (the one-row ribbon). */
  compact?: boolean;
}) {
  const { t } = useTranslation();
  const label = t('commands.design.documentStyleSets');
  const more = (
    <Popover
      label={label}
      disabled={disabled}
      testId="document-style-sets"
      menuId="design.documentStyleSets"
      className={compact ? undefined : own.stripMore}
      trigger={
        compact ? (
          <>
            <span className={own.triggerLabel}>{label}</span>
            <ChevronDown size={12} />
          </>
        ) : (
          <ChevronDown size={14} />
        )
      }
    >
      {(close) => <StyleSetMenu run={run} close={close} label={label} onSave={onSave} />}
    </Popover>
  );
  if (compact) return more;
  return (
    <div className={own.strip} role="group" aria-label={label} data-testid="style-set-strip">
      <StyleSetTiles run={run} disabled={disabled} scale={0.46} />
      {more}
    </div>
  );
}

/** A line of text across a gallery menu. */
function MenuLine({ id, label, onPick }: { id: string; label: string; onPick: () => void }) {
  return (
    <button
      type="button"
      role="menuitem"
      data-menu-line={id}
      className={own.menuLine}
      onMouseDown={(e) => e.preventDefault()}
      onClick={onPick}
    >
      {label}
    </button>
  );
}

/** Content of Design › Paragraph Spacing ▾ (paragraph spacing presets). */
export function StyleSetPanel({
  run,
  close,
  onCustom,
}: {
  run: Run;
  close: () => void;
  onCustom: () => void;
}) {
  const { t } = useTranslation();
  return (
    <div className={own.styleSetGallery} role="menu">
      <MenuLine
        id="default"
        label={t('design.styleSets.default')}
        onPick={() => {
          close();
          void run({ cmd: 'setDefaultSpacing' });
        }}
      />
      {Object.entries(STYLE_SET_SPACING).map(([id, [after, line]]) => (
        <button
          key={id}
          type="button"
          role="menuitem"
          data-style-set={id}
          className={own.styleSetTile}
          title={t('design.styleSetHint', { after, line })}
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => {
            close();
            void run({ cmd: 'applyStyleSet', id });
          }}
        >
          {/* A miniature page: title, heading and body lines spaced like the set. */}
          <span className={own.miniPage} aria-hidden="true">
            <span className={own.miniTitle}>{t('design.sampleTitle')}</span>
            <span className={own.miniHeading}>{t('design.sampleHeading')}</span>
            <span className={own.miniBody} style={{ gap: `${1 + after / 4}px` }}>
              {[0, 1, 2, 3].map((i) => (
                <span key={i} style={{ marginBottom: (line - 1) * 3 }} />
              ))}
            </span>
          </span>
          <span className={own.styleSetName}>{t(`design.styleSets.${id}`)}</span>
        </button>
      ))}
      <MenuLine
        id="custom"
        label={t('design.custom.spacing')}
        onPick={() => {
          close();
          onCustom();
        }}
      />
    </div>
  );
}

type Setting = 'none' | 'box' | 'shadow' | 'custom';
export type PageBorderApply = 'document' | 'section' | 'sectionFirst' | 'sectionNotFirst';

/** The page borders command of the dialog's values. */
export function bordersCommand(
  setting: Setting,
  spec: PageBordersSpec,
  applyTo: PageBorderApply,
): EditCommand {
  const scope = applyTo === 'document' ? 'document' : 'section';
  if (setting === 'none') return { cmd: 'setPageBorders', scope };
  const display: PageBorderDisplay =
    applyTo === 'sectionFirst'
      ? 'firstPage'
      : applyTo === 'sectionNotFirst'
        ? 'notFirstPage'
        : 'allPages';
  const borders: PageBordersSpec = {
    ...spec,
    sides: setting === 'custom' ? spec.sides : [true, true, true, true],
    shadow: setting === 'shadow',
    display,
  };
  return { cmd: 'setPageBorders', borders, scope };
}

/** The watermark command of the dialog's values (null: nothing to send yet). */
export function watermarkCommand(
  kind: 'none' | 'text' | 'picture',
  text: WatermarkSpec,
  picture: string | null,
  scale: number | null,
  washout: boolean,
): EditCommand | null {
  if (kind === 'none') return { cmd: 'setWatermark' };
  if (kind === 'picture') {
    if (!picture) return null;
    return { cmd: 'setWatermark', watermark: { picture, scale, washout } };
  }
  if (!text.text?.trim()) return null;
  return { cmd: 'setWatermark', watermark: { ...text, text: text.text.trim() } };
}

/** Custom watermark dialog: none, text (font, size, colour, transparency, layout) or picture. */
export function WatermarkDialog({
  run,
  onClose,
  pickPicture,
}: {
  run: Run;
  onClose: () => void;
  /** Ask the user for a picture; resolves to its bytes in base64 and file name. */
  pickPicture: () => Promise<{ base64: string; name: string } | null>;
}) {
  const { t } = useTranslation();
  const [design, setDesign] = useState<DesignState | null>(null);
  const [kind, setKind] = useState<'none' | 'text' | 'picture'>('text');
  const [text, setText] = useState<WatermarkSpec>({
    text: t('design.presets.draft'),
    font: 'Calibri',
    size: null,
    color: 'C0C0C0',
    semitransparent: true,
    diagonal: true,
    bold: false,
    italic: false,
  });
  const [colorText, setColorText] = useState('C0C0C0');
  const [picture, setPicture] = useState<{ base64: string; name: string } | null>(null);
  const [scale, setScale] = useState<number | null>(null);
  const [washout, setWashout] = useState(true);
  // Start from the document's watermark.
  useEffect(() => {
    let alive = true;
    void run({ cmd: 'design' }).then((r) => {
      const d = r?.design;
      if (!alive || !d) return;
      setDesign(d);
      const w = d.watermark;
      if (!w) return;
      if (w.picture) {
        setKind('picture');
        setWashout(w.washout);
        return;
      }
      setKind('text');
      setText((s) => ({
        ...s,
        text: w.text ?? s.text,
        font: w.font || s.font,
        color: w.color ?? s.color,
        semitransparent: w.semitransparent,
        diagonal: w.diagonal,
      }));
      setColorText(w.color ?? '');
    });
    return () => {
      alive = false;
    };
  }, [run]);
  const patch = (p: Partial<WatermarkSpec>) => setText((s) => ({ ...s, ...p }));
  const command = watermarkCommand(kind, text, picture?.base64 ?? null, scale, washout);
  const current = design?.watermark;
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('design.watermark.title')}
      width={460}
      testId="watermark-dialog"
      footer={
        <>
          <button type="button" className={styles.dialogButton} onClick={onClose}>
            {t('design.cancel')}
          </button>
          <button
            type="button"
            className={styles.dialogPrimary}
            data-testid="watermark-ok"
            disabled={!command}
            onClick={() => {
              if (!command) return;
              onClose();
              void run(command);
            }}
          >
            {t('design.ok')}
          </button>
        </>
      }
    >
      {current && (
        <div className={styles.hint} data-testid="watermark-current">
          {current.picture
            ? t('design.watermark.currentPicture')
            : t('design.watermark.current', { text: current.text ?? '' })}
        </div>
      )}
      <div className={styles.menuRow} role="radiogroup" aria-label={t('design.watermark.title')}>
        {(['none', 'text', 'picture'] as const).map((k) => (
          <label key={k} className={styles.field}>
            <input
              type="radio"
              name="watermark-kind"
              data-testid={`watermark-kind-${k}`}
              checked={kind === k}
              onChange={() => setKind(k)}
            />
            {t(`design.watermark.${k}`)}
          </label>
        ))}
      </div>
      {kind === 'text' && (
        <div className={styles.formGrid}>
          <label className={styles.field}>
            <span>{t('design.watermark.content')}</span>
            <input
              data-testid="watermark-text"
              list="bo-watermark-presets"
              maxLength={200}
              value={text.text ?? ''}
              onChange={(e) => patch({ text: e.target.value })}
            />
            <datalist id="bo-watermark-presets">
              {Object.values(WATERMARK_PRESETS)
                .flat()
                .map((p) => (
                  <option key={p} value={t(`design.presets.${p}`)} />
                ))}
            </datalist>
          </label>
          <label className={styles.field}>
            <span>{t('design.watermark.font')}</span>
            <select
              data-testid="watermark-font"
              value={text.font}
              onChange={(e) => patch({ font: e.target.value })}
            >
              {WATERMARK_FONTS.map((f) => (
                <option key={f} value={f}>
                  {f}
                </option>
              ))}
            </select>
          </label>
          <label className={styles.field}>
            <span>{t('design.watermark.size')}</span>
            <input
              type="number"
              min={8}
              max={400}
              data-testid="watermark-size"
              placeholder={t('design.watermark.auto')}
              value={text.size ?? ''}
              onChange={(e) => {
                const v = Number(e.target.value);
                patch({
                  size: e.target.value && Number.isFinite(v) ? Math.min(400, Math.max(8, v)) : null,
                });
              }}
            />
            <span className={styles.unit}>pt</span>
          </label>
          <label className={styles.field}>
            <span>{t('design.watermark.color')}</span>
            <input
              data-testid="watermark-color"
              value={colorText}
              onChange={(e) => {
                setColorText(e.target.value);
                patch({ color: parseHex(e.target.value) });
              }}
            />
            <span
              className={own.swatch}
              style={{ background: text.color ? `#${text.color}` : 'transparent' }}
            />
          </label>
          <label className={styles.field}>
            <input
              type="checkbox"
              data-testid="watermark-semitransparent"
              checked={!!text.semitransparent}
              onChange={(e) => patch({ semitransparent: e.target.checked })}
            />
            {t('design.watermark.semitransparent')}
          </label>
          <label className={styles.field}>
            <span>{t('design.watermark.layout')}</span>
            <select
              data-testid="watermark-layout"
              value={text.diagonal ? 'diagonal' : 'horizontal'}
              onChange={(e) => patch({ diagonal: e.target.value === 'diagonal' })}
            >
              <option value="diagonal">{t('design.watermark.diagonal')}</option>
              <option value="horizontal">{t('design.watermark.horizontal')}</option>
            </select>
          </label>
          <label className={styles.field}>
            <input
              type="checkbox"
              data-testid="watermark-bold"
              checked={!!text.bold}
              onChange={(e) => patch({ bold: e.target.checked })}
            />
            {t('design.watermark.bold')}
          </label>
          <label className={styles.field}>
            <input
              type="checkbox"
              data-testid="watermark-italic"
              checked={!!text.italic}
              onChange={(e) => patch({ italic: e.target.checked })}
            />
            {t('design.watermark.italic')}
          </label>
        </div>
      )}
      {kind === 'picture' && (
        <div className={styles.formGrid}>
          <div className={styles.field}>
            <button
              type="button"
              className={styles.dialogButton}
              data-testid="watermark-choose"
              onClick={() => void pickPicture().then((p) => p && setPicture(p))}
            >
              {t('design.watermark.choosePicture')}
            </button>
            <span className={styles.hint} data-testid="watermark-picture-name">
              {picture?.name ?? t('design.watermark.noPicture')}
            </span>
          </div>
          <label className={styles.field}>
            <span>{t('design.watermark.scale')}</span>
            <select
              data-testid="watermark-scale"
              value={scale ?? ''}
              onChange={(e) => setScale(e.target.value ? Number(e.target.value) : null)}
            >
              <option value="">{t('design.watermark.auto')}</option>
              {[50, 100, 150, 200].map((s) => (
                <option key={s} value={s}>
                  {s} %
                </option>
              ))}
            </select>
          </label>
          <label className={styles.field}>
            <input
              type="checkbox"
              data-testid="watermark-washout"
              checked={washout}
              onChange={(e) => setWashout(e.target.checked)}
            />
            {t('design.watermark.washout')}
          </label>
        </div>
      )}
    </Dialog>
  );
}

/** Design › Effects: BlueOffice's theme effect sets (the engine's ids). */
const THEME_EFFECTS = [
  'flat',
  'soft',
  'lifted',
  'glow',
  'inset',
  'gloss',
  'outline',
  'deep',
] as const;

/**
 * Content of Design › Colors / Fonts / Effects ▾: one part of a theme (its twelve colours, its
 * heading and body fonts, or an effect set) without the rest, as word processors offer beside
 * the theme gallery (DrawingML clrScheme / fontScheme / fmtScheme, ECMA-376 Part 1, §20.1.4).
 */
export function ThemePartPanel({
  part,
  run,
  close,
  onCustom,
}: {
  part: 'colors' | 'fonts' | 'effects';
  run: Run;
  close: () => void;
  /** Customize Colors… / Customize Fonts…. */
  onCustom: () => void;
}) {
  const { t } = useTranslation();
  const label = t(`commands.design.${part}`);
  return part === 'effects' ? (
    <div className={own.gallery} role="menu" aria-label={label}>
      {THEME_EFFECTS.map((id) => (
        <button
          key={id}
          type="button"
          role="menuitem"
          data-effects-id={id}
          className={own.galleryItem}
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => {
            close();
            void run({ cmd: 'applyThemeEffects', id });
          }}
        >
          <span className={own.galleryName}>{t(`design.effects.${id}`)}</span>
        </button>
      ))}
    </div>
  ) : (
    <ThemePartList part={part} run={run} close={close} label={label} onCustom={onCustom} />
  );
}

function ThemePartList({
  part,
  run,
  close,
  label,
  onCustom,
}: {
  part: 'colors' | 'fonts';
  run: Run;
  close: () => void;
  label: string;
  onCustom: () => void;
}) {
  const { t } = useTranslation();
  const design = useDesign(run);
  const [mine, setMine] = useState(loadThemeSets);
  if (!design) return <div className={styles.hint}>…</div>;
  // One entry per distinct palette / font pair, named after the first theme that has it.
  const seen = new Set<string>();
  const themes = design.themes.filter((th) => {
    const key = part === 'colors' ? th.colors.join() : `${th.major}|${th.minor}`;
    if (seen.has(key)) return false;
    seen.add(key);
    return true;
  });
  const entry = (id: string, name: string, cmd: EditCommand, look: ReactNode) => (
    <button
      key={id}
      type="button"
      role="menuitem"
      data-theme-part={id}
      className={own.galleryItem}
      onMouseDown={(e) => e.preventDefault()}
      onClick={() => {
        close();
        void run(cmd);
      }}
    >
      <span className={own.galleryName}>{name}</span>
      {look}
    </button>
  );
  const colors = (id: string, name: string, set: string[], scheme: string) =>
    entry(
      id,
      name,
      { cmd: 'applyThemeParts', colors: set, name: scheme },
      <span className={own.swatches}>
        {set.slice(4, 10).map((c, i) => (
          <span key={i} className={own.swatch} style={{ background: `#${c}` }} />
        ))}
      </span>,
    );
  const fonts = (id: string, name: string, major: string, minor: string, scheme: string) =>
    entry(
      id,
      name,
      { cmd: 'applyThemeParts', major, minor, name: scheme },
      <span className={own.fontPair}>
        <span style={{ fontFamily: `"${major}"` }}>{major}</span>
        <span style={{ fontFamily: `"${minor}"` }}>{minor}</span>
      </span>,
    );
  const ownSets = part === 'colors' ? mine.colors : mine.fonts;
  return (
    <div role="menu" aria-label={label}>
      {ownSets.length > 0 && (
        <>
          <div className={own.galleryHeading}>{t('design.custom.own')}</div>
          <div className={own.gallery} role="presentation">
            {ownSets.map((s) => (
              <span key={s.name} className={own.ownSet} role="presentation">
                {'colors' in s
                  ? colors(`own:${s.name}`, s.name, s.colors, s.name)
                  : fonts(`own:${s.name}`, s.name, s.major, s.minor, s.name)}
                <DeleteSet name={s.name} onDelete={() => setMine(deleteThemeSet(part, s.name))} />
              </span>
            ))}
          </div>
          <div className={own.galleryHeading}>{t('design.custom.builtIn')}</div>
        </>
      )}
      <div className={own.gallery} role="presentation">
        {themes.map((th) => {
          const name = t(`design.themes.${th.id}`);
          return part === 'colors'
            ? colors(th.id, name, th.colors, th.id)
            : fonts(th.id, name, th.major, th.minor, th.id);
        })}
      </div>
      <MenuLine
        id="custom"
        label={t(`design.custom.${part}`)}
        onPick={() => {
          close();
          onCustom();
        }}
      />
    </div>
  );
}
