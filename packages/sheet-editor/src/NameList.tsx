import type { SheetHost } from '@blueoffice/platform';
import { Popover } from '@blueoffice/ui';
import { ChevronDown } from 'lucide-react';
import { useEffect, useState } from 'react';
import type { RibbonTools } from './ribbonTabs';
import styles from './SheetEditor.module.css';

type T = RibbonTools['t'];

/** The names and tables of the workbook as a menu. */
export function Names({
  host,
  t,
  onPick,
  onMore,
}: {
  host: SheetHost;
  t: T;
  onPick: (name: string) => void;
  /** Opens Paste Name. */
  onMore?: () => void;
}) {
  const [names, setNames] = useState<string[] | null>(null);
  useEffect(() => {
    let live = true;
    host.exec<{ name: string }[]>({ cmd: 'names' }).then(
      (l) => live && setNames(l.map((n) => n.name).sort((a, b) => a.localeCompare(b))),
      () => live && setNames([]),
    );
    return () => {
      live = false;
    };
  }, [host]);
  if (!names) return null;
  return (
    <div className={styles.nameList} role="menu" aria-label={t('sheetEditor.nameList')}>
      {names.length === 0 && <p>{t('sheetEditor.noNames')}</p>}
      {names.map((n, i) => (
        <button key={`${n}:${i}`} type="button" role="menuitem" onClick={() => onPick(n)}>
          {n}
        </button>
      ))}
      {onMore && (
        <button type="button" role="menuitem" data-command="formulas.pasteName" onClick={onMore}>
          {t('sheetRibbon.cmd.formulas.pasteName')}
        </button>
      )}
    </div>
  );
}

/** The arrow of the name box: the names and tables of the workbook, to go to one. */
export function NameList({
  host,
  t,
  onPick,
}: {
  host: SheetHost | null;
  t: T;
  onPick: (name: string) => void;
}) {
  return (
    <Popover
      label={t('sheetEditor.nameList')}
      testId="name-list"
      disabled={!host}
      className={styles.nameArrow}
      trigger={<ChevronDown size={12} aria-hidden="true" />}
    >
      {(close) =>
        host && (
          <Names
            host={host}
            t={t}
            onPick={(n) => {
              close();
              onPick(n);
            }}
          />
        )
      }
    </Popover>
  );
}
