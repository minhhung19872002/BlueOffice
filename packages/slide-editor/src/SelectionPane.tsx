import { useTranslation } from '@blueoffice/i18n';
import type { SlideCommand } from '@blueoffice/platform';
import { ArrowDown, ArrowUp, Eye, EyeOff } from 'lucide-react';
import { useRef, useState, type KeyboardEvent, type MouseEvent, type ReactNode } from 'react';
import styles from './SlideEditor.module.css';

export interface SelectionPaneProps {
  /** Top-level objects of the slide in z-order (back first, ECMA-376 Part 1, §19.3.1.45 spTree). */
  objects: { id: number; name: string; hidden?: boolean }[];
  /** Ids of the selected objects. */
  selected: number[];
  run: (cmd: SlideCommand) => void;
  /** Several commands as one undo step. */
  runAll?: (cmds: SlideCommand[]) => void;
}

/** Ids after a click on `id` (Ctrl / ⌘ adds or removes it, else it alone). */
export function selectionAfterClick(selected: number[], id: number, extend: boolean): number[] {
  if (!extend) return [id];
  return selected.includes(id) ? selected.filter((x) => x !== id) : [...selected, id];
}

/**
 * Selection task pane of BlueSlide (CORE-UI-006): the slide's objects, front first. Click
 * selects (Ctrl+click adds), a double click renames, the eye hides (`cNvPr@hidden`). Keys on an
 * object: ↑ / ↓ go on (with Shift they select), Enter or Space selects, F2 renames,
 * Ctrl+Shift+F / B bring it forward / send it back, Ctrl+Shift+S hides or shows it.
 */
export function SelectionPane({ objects, selected, run, runAll }: SelectionPaneProps) {
  const { t } = useTranslation();
  const list = [...objects].reverse();
  const any = selected.length > 0;
  const [renaming, setRenaming] = useState<number | null>(null);
  const rows = useRef(new Map<number, HTMLLIElement>());
  const hide = (o: { id: number; hidden?: boolean }) =>
    run({ cmd: 'setShapeProps', id: o.id, hidden: !o.hidden });
  const all = (hidden: boolean) => {
    const cmds = objects
      .filter((o) => !!o.hidden !== hidden)
      .map((o): SlideCommand => ({ cmd: 'setShapeProps', id: o.id, hidden }));
    if (runAll) runAll(cmds);
    else cmds.forEach(run);
  };
  const pick = (id: number, extend: boolean) =>
    run({ cmd: 'select', ids: selectionAfterClick(selected, id, extend) });
  const renamed = (id: number, name: string) => {
    setRenaming(null);
    const old = objects.find((o) => o.id === id)?.name;
    if (name.trim() && name.trim() !== old) run({ cmd: 'setShapeProps', id, name: name.trim() });
    // The field goes away: the keyboard stays on the object.
    requestAnimationFrame(() => rows.current.get(id)?.focus());
  };

  const onKey = (e: KeyboardEvent<HTMLLIElement>, at: number) => {
    const o = list[at];
    if (!o || e.target !== e.currentTarget) return;
    const mod = e.ctrlKey || e.metaKey;
    const k = e.key.toLowerCase();
    if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
      const next = list[at + (e.key === 'ArrowUp' ? -1 : 1)];
      if (next) {
        rows.current.get(next.id)?.focus();
        if (e.shiftKey) run({ cmd: 'select', ids: [next.id] });
      }
    } else if (e.key === 'Enter' || e.key === ' ') pick(o.id, mod);
    else if (e.key === 'F2') setRenaming(o.id);
    else if (mod && e.shiftKey && (k === 'f' || k === 'b')) {
      if (!selected.includes(o.id)) run({ cmd: 'select', ids: [o.id] });
      run({ cmd: 'zOrder', to: k === 'f' ? 'forward' : 'backward' });
    } else if (mod && e.shiftKey && k === 's') hide(o);
    else return;
    e.preventDefault();
    e.stopPropagation();
  };

  const tool = (id: string, disabled: boolean, icon: ReactNode, onClick: () => void) => (
    <button
      type="button"
      disabled={disabled}
      title={t(`taskPane.selection.${id}`)}
      aria-label={t(`taskPane.selection.${id}`)}
      data-testid={`selection-${id}`}
      onClick={onClick}
    >
      {icon}
    </button>
  );
  return (
    <div className={styles.selPane} data-testid="selection-pane">
      <div className={styles.selTools}>
        {tool('forward', !any, <ArrowUp size={14} aria-hidden />, () =>
          run({ cmd: 'zOrder', to: 'forward' }),
        )}
        {tool('backward', !any, <ArrowDown size={14} aria-hidden />, () =>
          run({ cmd: 'zOrder', to: 'backward' }),
        )}
        {tool('showAll', !objects.some((o) => o.hidden), <Eye size={14} aria-hidden />, () =>
          all(false),
        )}
        {tool('hideAll', !objects.some((o) => !o.hidden), <EyeOff size={14} aria-hidden />, () =>
          all(true),
        )}
      </div>
      {list.length === 0 ? (
        <p className={styles.selNote}>{t('taskPane.selection.empty')}</p>
      ) : (
        <>
          <p className={styles.selNote}>{t('taskPane.selection.hint')}</p>
          <ul
            className={styles.selList}
            role="listbox"
            aria-multiselectable
            aria-label={t('taskPane.selection.title')}
          >
            {list.map((o, at) => {
              const name = o.name || `#${o.id}`;
              return (
                <li
                  key={o.id}
                  ref={(el) => {
                    if (el) rows.current.set(o.id, el);
                    else rows.current.delete(o.id);
                  }}
                  role="option"
                  aria-selected={selected.includes(o.id)}
                  aria-label={o.hidden ? t('taskPane.selection.isHidden', { name }) : undefined}
                  tabIndex={0}
                  className={styles.selItem}
                  data-testid="selection-item"
                  data-shape-id={o.id}
                  data-hidden={o.hidden || undefined}
                  onClick={(e) => renaming !== o.id && pick(o.id, e.ctrlKey || e.metaKey)}
                  onDoubleClick={() => setRenaming(o.id)}
                  onKeyDown={(e) => onKey(e, at)}
                >
                  {renaming === o.id ? (
                    <input
                      autoFocus
                      className={styles.selName}
                      data-testid="selection-rename"
                      aria-label={t('taskPane.selection.rename')}
                      defaultValue={o.name}
                      onFocus={(e) => e.currentTarget.select()}
                      onBlur={(e) => renamed(o.id, e.currentTarget.value)}
                      onKeyDown={(e) => {
                        e.stopPropagation();
                        if (e.key === 'Enter') e.currentTarget.blur();
                        else if (e.key === 'Escape') {
                          e.currentTarget.value = o.name;
                          e.currentTarget.blur();
                        }
                      }}
                    />
                  ) : (
                    <span className={styles.selName}>{name}</span>
                  )}
                  {/* For the pointer; the keyboard has Ctrl+Shift+S. */}
                  <span
                    aria-hidden
                    className={styles.selEye}
                    data-testid="selection-eye"
                    title={t(o.hidden ? 'taskPane.selection.show' : 'taskPane.selection.hide')}
                    onClick={(e: MouseEvent) => {
                      e.stopPropagation();
                      hide(o);
                    }}
                    onDoubleClick={(e: MouseEvent) => e.stopPropagation()}
                  >
                    {o.hidden ? <EyeOff size={14} /> : <Eye size={14} />}
                  </span>
                </li>
              );
            })}
          </ul>
        </>
      )}
    </div>
  );
}
