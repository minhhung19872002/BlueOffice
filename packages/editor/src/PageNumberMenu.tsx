/**
 * Insert › Page Number (ECMA-376 Part 1, §17.16.5.44 PAGE): the places of a page number, each with
 * its designs in a gallery beside the menu, then the format of the numbers and their removal.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { BlockInfo } from '@blueoffice/platform';
import { Popover } from '@blueoffice/ui';
import { ChevronDown, ChevronRight } from 'lucide-react';
import { useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { BlockGallery, insertBlock, MenuActions, type BlockMenuAction } from './BuildingBlocks';
import own from './BuildingBlocks.module.css';
import styles from './Editor.module.css';

type Run = Parameters<typeof insertBlock>[2];

/** What a design for the caret is made of: words and fields. */
export type NumberPart = { text: string } | { field: 'PAGE' | 'NUMPAGES' };

const PLACES = [
  { id: 'top', galleries: ['pgNumT', 'custPgNumT'] },
  { id: 'bottom', galleries: ['pgNumB', 'custPgNumB'] },
  { id: 'margins', galleries: ['pgNumMargins'] },
  { id: 'current', galleries: ['pgNum', 'custPgNum'] },
] as const;

/** The designs for the caret, which may be in a header, a footer or the text. */
export function currentDesigns(word: string): { id: string; parts: NumberPart[] }[] {
  const x: NumberPart = { field: 'PAGE' };
  return [
    { id: 'plain', parts: [x] },
    { id: 'pageX', parts: [{ text: `${word} ` }, x] },
    { id: 'pageXofY', parts: [{ text: `${word} ` }, x, { text: ' / ' }, { field: 'NUMPAGES' }] },
  ];
}

/** Arrow keys walk the buttons of `box`. */
function walk(e: KeyboardEvent, box: HTMLElement | null): void {
  const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
  const all = [...(box?.querySelectorAll<HTMLElement>('button:not(:disabled)') ?? [])];
  if (!step || !all.length) return;
  e.preventDefault();
  e.stopPropagation();
  const at = all.indexOf(document.activeElement as HTMLElement);
  all[(at + step + all.length) % all.length]?.focus();
}

/** A gallery beside the entry `anchor` of the menu, on its left where the right has no room. */
function Beside({
  anchor,
  label,
  focus,
  onBack,
  children,
}: {
  anchor: HTMLElement;
  label: string;
  /** Opened from the keyboard: the focus goes in. */
  focus: boolean;
  onBack: () => void;
  children: ReactNode;
}) {
  const box = useRef<HTMLDivElement>(null);
  const [at, setAt] = useState({ left: 0, top: 0 });
  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    const place = () => {
      const r = anchor.getBoundingClientRect();
      const right = r.right + 4;
      const left = right + el.offsetWidth < window.innerWidth ? right : r.left - el.offsetWidth - 4;
      const top = Math.min(r.top - 6, window.innerHeight - el.offsetHeight - 4);
      const next = { left: Math.max(4, left), top: Math.max(4, top) };
      setAt((o) => (o.left === next.left && o.top === next.top ? o : next));
    };
    place();
    // The gallery grows when the engine has answered.
    let wants = focus;
    const grown = () => {
      place();
      const first = wants && el.querySelector('button');
      if (first) {
        wants = false;
        first.focus();
      }
    };
    grown();
    if (typeof ResizeObserver === 'undefined') return;
    const watch = new ResizeObserver(grown);
    watch.observe(el);
    return () => watch.disconnect();
  }, [anchor, focus]);
  return createPortal(
    <div
      ref={box}
      role="menu"
      aria-label={label}
      data-bo-popover=""
      data-testid="page-number-designs"
      className={`${styles.menu} ${own.menu} ${own.beside}`}
      style={at}
      onKeyDown={(e) => {
        if (e.key === 'ArrowLeft') {
          e.preventDefault();
          e.stopPropagation();
          onBack();
        } else walk(e, box.current);
      }}
    >
      {children}
    </div>,
    anchor.closest('.bo-root') ?? document.body,
  );
}

export function PageNumberMenu({
  label,
  icon,
  disabled,
  run,
  query,
  page,
  actions,
  onCurrent,
}: {
  label: string;
  icon: ReactNode;
  disabled: boolean;
  run: Run;
  query: Run;
  /** Page whose header or footer gets the number. */
  page: number;
  actions: BlockMenuAction[];
  /** Inserts a design at the caret. */
  onCurrent: (parts: NumberPart[]) => void;
}) {
  return (
    <Popover
      label={label}
      disabled={disabled}
      testId="page-number-gallery"
      trigger={
        <>
          {icon}
          <span className={own.triggerLabel}>{label}</span>
          <ChevronDown size={12} />
        </>
      }
    >
      {(close) => (
        <PageNumberPanel
          close={close}
          run={run}
          query={query}
          page={page}
          actions={actions}
          onCurrent={onCurrent}
        />
      )}
    </Popover>
  );
}

export function PageNumberPanel({
  close,
  run,
  query,
  page,
  actions,
  onCurrent,
}: {
  close: () => void;
  run: Run;
  query: Run;
  page: number;
  actions: BlockMenuAction[];
  onCurrent: (parts: NumberPart[]) => void;
}) {
  const { t } = useTranslation();
  const menu = useRef<HTMLDivElement>(null);
  const [open, setOpen] = useState<{ id: string; at: HTMLElement; keys: boolean } | null>(null);
  const pick = (b: BlockInfo) => {
    close();
    insertBlock(b, page, run);
  };
  return (
    <div
      ref={menu}
      className={styles.menu}
      role="menu"
      onKeyDown={(e) => {
        const id = (e.target as HTMLElement).dataset.place;
        if (e.key === 'ArrowRight' && id) {
          e.preventDefault();
          setOpen({ id, at: e.target as HTMLElement, keys: true });
        } else walk(e, menu.current);
      }}
    >
      {PLACES.map(({ id, galleries }) => (
        <div key={id} role="none">
          <button
            type="button"
            role="menuitem"
            className={own.place}
            aria-haspopup="menu"
            aria-expanded={open?.id === id}
            data-place={id}
            onMouseDown={(e) => e.preventDefault()}
            onMouseEnter={(e) => setOpen({ id, at: e.currentTarget, keys: false })}
            onClick={(e) => setOpen({ id, at: e.currentTarget, keys: e.detail === 0 })}
          >
            <span>{t(`blocks.pageNumber.${id}`)}</span>
            <ChevronRight size={12} aria-hidden="true" />
          </button>
          {open?.id === id && (
            <Beside
              anchor={open.at}
              label={t(`blocks.pageNumber.${id}`)}
              focus={open.keys}
              onBack={() => {
                open.at.focus();
                setOpen(null);
              }}
            >
              {id === 'current' &&
                currentDesigns(t('blocks.pageNumber.word')).map((d) => (
                  <button
                    key={d.id}
                    type="button"
                    role="menuitem"
                    className={own.current}
                    data-design={d.id}
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={() => {
                      close();
                      onCurrent(d.parts);
                    }}
                  >
                    <span className={own.sample} aria-hidden="true">
                      {d.parts.map((p) => ('text' in p ? p.text : '1')).join('')}
                    </span>
                    <span className={own.itemName}>{t(`blocks.pageNumber.${d.id}`)}</span>
                  </button>
                ))}
              <BlockGallery
                group="pageNumber"
                galleries={galleries}
                query={query}
                onPick={pick}
                quiet={id === 'current'}
              />
            </Beside>
          )}
        </div>
      ))}
      <div className={own.stacked} onMouseEnter={() => setOpen(null)}>
        <MenuActions actions={actions} close={close} />
      </div>
    </div>
  );
}
