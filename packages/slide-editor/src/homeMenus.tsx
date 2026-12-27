/**
 * Menus of the Home tab whose entries are drawn: how to paste, columns, direction and
 * alignment of text. The drawings are our own.
 */
import { Icon } from '@blueoffice/ui';
import { useEffect, useState, type ReactNode } from 'react';
import { Flyout, type FlyoutRow } from './flyout';
import type { RibbonContext } from './ribbonTabs';
import styles from './homeMenus.module.css';

const frame = (children: ReactNode) => (
  <svg
    width="38"
    height="34"
    viewBox="0 0 38 34"
    fill="none"
    stroke="var(--bo-text)"
    strokeWidth="1"
    aria-hidden="true"
  >
    <rect x="1.5" y="1.5" width="35" height="31" fill="var(--bo-surface)" />
    {children}
  </svg>
);
const lines = (x: number, width: number, from: number, count: number) =>
  Array.from({ length: count }, (_, i) => (
    <path key={`${x}-${i}`} d={`M${x} ${from + i * 4}h${width}`} stroke="#1f5fbf" />
  ));
const letters = (transform?: string) => (
  <text
    x="19"
    y="21"
    textAnchor="middle"
    fontSize="11"
    fill="var(--bo-text)"
    stroke="none"
    transform={transform}
  >
    ABC
  </text>
);

const COLUMNS: Record<string, ReactNode> = {
  1: frame(lines(7, 24, 7, 6)),
  2: frame([...lines(6, 11, 7, 6), ...lines(21, 11, 7, 6)]),
  3: frame([...lines(5, 7, 7, 6), ...lines(15.5, 7, 7, 6), ...lines(26, 7, 7, 6)]),
};
const DIRECTIONS: Record<string, ReactNode> = {
  horz: frame(letters()),
  vert: frame(letters('rotate(90 19 17)')),
  vert270: frame(letters('rotate(-90 19 17)')),
  wordArtVert: frame(
    ['A', 'B', 'C'].map((c, i) => (
      <text
        key={c}
        x="19"
        y={11 + i * 9}
        textAnchor="middle"
        fontSize="9"
        fill="var(--bo-text)"
        stroke="none"
      >
        {c}
      </text>
    )),
  ),
};
const ANCHORS: Record<string, ReactNode> = {
  t: frame(lines(7, 24, 6, 3)),
  ctr: frame(lines(7, 24, 13, 3)),
  b: frame(lines(7, 24, 20, 3)),
};

const PARTS = {
  columns: { drawings: COLUMNS, names: 'slideRibbon.columnCount', more: 'slideMenus.moreColumns' },
  direction: { drawings: DIRECTIONS, names: 'slideRibbon.direction', more: 'slideMenus.more' },
  anchor: { drawings: ANCHORS, names: 'slideRibbon.anchor', more: 'slideMenus.more' },
} as const;

/** Columns ▾, Text Direction ▾ and Align Text ▾. */
export function TextBoxMenu({
  c,
  part,
  close,
}: {
  c: RibbonContext;
  part: keyof typeof PARTS;
  close: () => void;
}) {
  const { t, query, exec } = c;
  const [now, setNow] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    void query?.({ cmd: 'shapeFormat' }).then((r) => {
      const box = r?.shapeFormat?.textBox;
      if (live && box)
        setNow(
          part === 'columns' ? String(box.columns) : part === 'anchor' ? box.anchor : box.vert,
        );
    });
    return () => {
      live = false;
    };
  }, [query, part]);
  const { drawings, names, more } = PARTS[part];
  const pick = (id: string) => () => {
    close();
    exec(id);
  };
  // `Object.keys` of numbers and names keeps the order they are written in.
  const rows: FlyoutRow[] = Object.keys(drawings).map((k) => ({
    id: `format.${part}.${k}`,
    label: t(`${names}.${k}`),
    icon: drawings[k],
    current: k === now,
    onSelect: pick(`format.${part}.${k}`),
  }));
  return (
    <div>
      <Flyout large label={t(`slideMenus.${part}`)} entries={rows} />
      <button
        type="button"
        className={styles.more}
        data-command="format.textBoxPane"
        onMouseDown={(e) => e.preventDefault()}
        onClick={pick('format.textBoxPane')}
      >
        {t(more)}
      </button>
    </div>
  );
}

/** Paste ▾: the forms the copied shapes can take, and Paste Special. */
export function PasteMenu({ c, close }: { c: RibbonContext; close: () => void }) {
  const { t, exec, paste } = c;
  const [choices] = useState(() => paste?.choices() ?? []);
  return (
    <div className={styles.paste}>
      <div className={styles.heading} id="slide-paste-options">
        {t('slideMenus.pasteOptions')}
      </div>
      <div className={styles.forms} role="group" aria-labelledby="slide-paste-options">
        {choices.map((k) => {
          const name = t(`pasteOptions.slide.${k}`);
          return (
            <button
              key={k}
              type="button"
              data-paste={k}
              aria-label={name}
              title={name}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => {
                close();
                paste?.onPick(k);
              }}
            >
              <Icon name={`slide.paste.${k}`} size={24} />
            </button>
          );
        })}
        {!choices.length && (
          <button
            type="button"
            data-command="edit.paste"
            aria-label={t('slideEditor.paste')}
            title={t('slideEditor.paste')}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => {
              close();
              exec('edit.paste');
            }}
          >
            <Icon name="slide.paste.theme" size={24} />
          </button>
        )}
      </div>
      <button
        type="button"
        className={styles.more}
        data-command="edit.pasteSpecial"
        onMouseDown={(e) => e.preventDefault()}
        onClick={() => {
          close();
          exec('edit.pasteSpecial');
        }}
      >
        {t('slideMenus.pasteSpecial')}
      </button>
    </div>
  );
}
