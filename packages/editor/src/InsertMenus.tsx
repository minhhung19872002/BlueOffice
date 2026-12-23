import { useTranslation } from '@blueoffice/i18n';
import { loadRecentSymbols, pushRecentSymbol } from '@blueoffice/ui';
import { useEffect, useState } from 'react';
import styles from './InsertMenus.module.css';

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

export interface EquationTemplate {
  id: string;
  /** UnicodeMath. */
  linear: string;
}

/** Content of Equation ▾: the ready-made equations, then a new one. */
export function EquationMenuPanel({
  load,
  onPick,
  onNew,
  close,
}: {
  load: () => Promise<EquationTemplate[]>;
  onPick: (e: EquationTemplate) => void;
  onNew: () => void;
  close: () => void;
}) {
  const { t } = useTranslation();
  const [templates, setTemplates] = useState<EquationTemplate[]>([]);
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
            <span className={styles.linear}>{e.linear}</span>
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
    </div>
  );
}
