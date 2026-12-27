import { useTranslation } from '@blueoffice/i18n';
import {
  blocksOfGroup,
  type EditCommand,
  type EditResult,
  type EquationPicture as Picture,
  type EquationTemplate,
} from '@blueoffice/platform';
import { loadRecentSymbols, pushRecentSymbol } from '@blueoffice/ui';
import { useEffect, useState } from 'react';
import { BlockPreview, useBlocks } from './BuildingBlocks';
import { blockLabel } from './builtinBlocks';
import styles from './InsertMenus.module.css';

/** No building blocks. */
const NO_BLOCKS = () => Promise.resolve(null);

/**
 * Menus of Insert › Symbols: the symbols used last, and the ready-made equations of the engine.
 */

/** Symbols shown after the recent ones until the grid is full. */
const COMMON = [...'€£¥©®™±≠≤≥÷×∞µαβπΩ∑☺'];
const SHOWN = 20;

/** Content of Symbol ▾: a grid of the last and the most common symbols, then the full picker. */
export function SymbolMenuPanel({
  onInsert,
  onMore,
  close,
}: {
  onInsert: (char: string) => void;
  onMore: () => void;
  close: () => void;
}) {
  const { t } = useTranslation();
  const [symbols] = useState(() =>
    [...new Set([...loadRecentSymbols(), ...COMMON])].slice(0, SHOWN),
  );
  return (
    <div role="menu" aria-label={t('commands.insert.symbol')}>
      <div className={styles.symbols}>
        {symbols.map((s) => (
          <button
            key={s}
            type="button"
            role="menuitem"
            data-symbol={s}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => {
              close();
              pushRecentSymbol(s);
              onInsert(s);
            }}
          >
            {s}
          </button>
        ))}
      </div>
      <button
        type="button"
        role="menuitem"
        className={styles.row}
        data-command="insert.symbol"
        onMouseDown={(e) => e.preventDefault()}
        onClick={() => {
          close();
          onMore();
        }}
      >
        {t('docTable.moreSymbols')}
      </button>
    </div>
  );
}

/** Pixels per point of the equations in the menu. */
const EQ_SCALE = 1.5;

/** The equation as the document shows it; its linear form when the engine gives no drawing. */
export function EquationPicture({
  picture: p,
  linear,
  scale = EQ_SCALE,
}: {
  picture?: Picture;
  linear: string;
  scale?: number;
}) {
  if (!p) return <span className={styles.linear}>{linear}</span>;
  // The boxes of empty places may stand out of the line of the glyphs.
  const top = Math.min(-p.asc, ...(p.empty ?? []).map(([, y]) => y));
  const h = Math.max(p.desc, ...(p.empty ?? []).map(([, y, , height]) => y + height)) - top;
  return (
    <svg
      className={styles.built}
      width={(p.w + 2) * scale}
      height={(h + 2) * scale}
      viewBox={`-1 ${top - 1} ${p.w + 2} ${h + 2}`}
      aria-hidden="true"
      focusable="false"
    >
      {p.glyphs.map(([x, y, k, d], i) => (
        <path key={i} d={d} transform={`translate(${x} ${y}) scale(${k})`} />
      ))}
      {p.rules.map(([x1, y1, x2, y2, w], i) => (
        <line key={i} {...{ x1, y1, x2, y2 }} strokeWidth={w} />
      ))}
      {p.empty?.map(([x, y, w, height], i) => (
        <rect key={i} className={styles.empty} {...{ x, width: w }} y={y + 1} height={height - 1} />
      ))}
    </svg>
  );
}

/** Content of Equation ▾: the ready-made equations, then a new one. */
export function EquationMenuPanel({
  load,
  onPick,
  onNew,
  extra = [],
  query = NO_BLOCKS,
  onBlock,
  close,
}: {
  load: () => Promise<EquationTemplate[]>;
  onPick: (e: EquationTemplate) => void;
  onNew: () => void;
  /** Saved equations (the `eq` gallery of building blocks) and what picking one does. */
  query?: (c: EditCommand) => Promise<EditResult | null>;
  onBlock?: (key: string) => void;
  /** More commands after "new" (edit in place, …). */
  extra?: { id: string; label: string; enabled: boolean; run: () => void }[];
  close: () => void;
}) {
  const { t } = useTranslation();
  const [templates, setTemplates] = useState<EquationTemplate[]>([]);
  const [blocks] = useBlocks(query);
  const saved = blocksOfGroup(blocks ?? [], 'equation');
  useEffect(() => {
    let live = true;
    void load().then((r) => {
      if (live) setTemplates(r);
    });
    return () => {
      live = false;
    };
    // Read once, when the menu opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  return (
    <div role="menu" aria-label={t('commands.insert.equation')} className={styles.equations}>
      <div className={styles.list}>
        {templates.map((e) => (
          <button
            key={e.id}
            type="button"
            role="menuitem"
            className={styles.equation}
            data-equation={e.id}
            onMouseDown={(ev) => ev.preventDefault()}
            onClick={() => {
              close();
              onPick(e);
            }}
          >
            <span>{t(`equation.templates.${e.id}`)}</span>
            <EquationPicture picture={e.picture} linear={e.linear} />
          </button>
        ))}
        {saved.map((b) => (
          <button
            key={b.key}
            type="button"
            role="menuitem"
            className={styles.equation}
            data-block={b.name}
            onMouseDown={(ev) => ev.preventDefault()}
            onClick={() => {
              close();
              onBlock?.(b.key);
            }}
          >
            <span>{blockLabel(b, t)}</span>
            <BlockPreview block={b} query={query} />
          </button>
        ))}
      </div>
      <button
        type="button"
        role="menuitem"
        className={styles.row}
        data-testid="equation-new"
        onMouseDown={(e) => e.preventDefault()}
        onClick={() => {
          close();
          onNew();
        }}
      >
        {t('docRibbon.newEquation')}
      </button>
      {extra.map((c) => (
        <button
          key={c.id}
          type="button"
          role="menuitem"
          className={styles.row}
          data-command={c.id}
          disabled={!c.enabled}
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => {
            close();
            c.run();
          }}
        >
          {c.label}
        </button>
      ))}
    </div>
  );
}
