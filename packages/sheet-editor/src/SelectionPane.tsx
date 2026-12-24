/**
 * Page Layout › Selection Pane: the objects over the cells, front first. A click selects one
 * (Ctrl: adds it), a double click or F2 renames it (ECMA-376 Part 1, §20.5.2.8 cNvPr `name`), the
 * eye hides or shows it (`hidden`), the arrows move the selected one a layer.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { SheetCommand, SheetDrawing, SheetHost } from '@blueoffice/platform';
import { ArrowDown, ArrowUp, Eye, EyeOff } from 'lucide-react';
import { useEffect, useState } from 'react';
import styles from './SheetEditor.module.css';

export interface SheetSelectionPaneProps {
  host: SheetHost;
  sheet: number;
  revision: number;
  /** Whether an object is selected. */
  isSelected: (d: SheetDrawing) => boolean;
  /** Selects an object alone, or with the others. */
  onSelect: (d: SheetDrawing, extend: boolean) => void;
  exec: (cmd: SheetCommand) => Promise<unknown>;
  /** The entry with the focus is gone (grouped, deleted): the grid takes the keys. */
  onFocusLost: () => void;
}

const keyOf = (d: SheetDrawing) => `${d.kind}${d.index}`;
/** Pictures, shapes and groups have a name and can be hidden. */
const isShape = (d: SheetDrawing) => d.kind === 'shapeGroup';

export function SheetSelectionPane({
  host,
  sheet,
  revision,
  isSelected,
  onSelect,
  exec,
  onFocusLost,
}: SheetSelectionPaneProps) {
  const { t } = useTranslation();
  const [list, setList] = useState<SheetDrawing[]>([]);
  const [renaming, setRenaming] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    void host
      .exec<SheetDrawing[]>({ cmd: 'drawings', sheet })
      .then((r) => live && setList([...(r ?? [])].reverse()))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [host, sheet, revision]);
  useEffect(() => {
    if (list.length && document.activeElement === document.body) onFocusLost();
  }, [list, onFocusLost]);

  const nameOf = (d: SheetDrawing) =>
    d.name || t(`sheetEditor.objects.${d.kind}`, { n: d.index + 1 });
  const chosen = list.filter(isSelected);
  const current = chosen[0];
  const shapes = list.filter(isShape);
  const show = (of: SheetDrawing[], hidden: boolean) => {
    const indexes = of.filter((d) => !!d.hidden !== hidden).map((d) => d.index);
    if (indexes.length) void exec({ cmd: 'setShapeProps', sheet, indexes, hidden });
  };
  const rename = (d: SheetDrawing, name: string) => {
    setRenaming(null);
    const n = name.trim();
    if (n && n !== d.name) void exec({ cmd: 'setShapeProps', sheet, indexes: [d.index], name: n });
  };
  const button = (id: string, label: string, enabled: boolean, onClick: () => void) => (
    <button type="button" disabled={!enabled} data-testid={`selection-${id}`} onClick={onClick}>
      {label}
    </button>
  );
  const layer = (to: 'forward' | 'backward', Arrow: typeof ArrowUp) => (
    <button
      type="button"
      disabled={chosen.length !== 1}
      title={t(`taskPane.selection.${to}`)}
      aria-label={t(`taskPane.selection.${to}`)}
      data-testid={`selection-${to}`}
      onClick={() => {
        if (current)
          void exec({ cmd: 'drawingOrder', sheet, kind: current.kind, index: current.index, to });
      }}
    >
      <Arrow size={14} aria-hidden />
    </button>
  );
  return (
    <div className={styles.objectPane} data-testid="sheet-selection-pane">
      <div className={styles.objectTools}>
        {button(
          'show-all',
          t('pictureStyles.showAll'),
          shapes.some((d) => d.hidden),
          () => show(shapes, false),
        )}
        {button(
          'hide-all',
          t('pictureStyles.hideAll'),
          shapes.some((d) => !d.hidden),
          () => show(shapes, true),
        )}
        {layer('forward', ArrowUp)}
        {layer('backward', ArrowDown)}
      </div>
      {!list.length && <p className={styles.objectNote}>{t('sheetEditor.objects.none')}</p>}
      <ul aria-label={t('taskPane.selection.title')}>
        {list.map((d) => {
          const name = nameOf(d);
          return (
            <li key={keyOf(d)} data-selected={isSelected(d)}>
              {renaming === keyOf(d) ? (
                <input
                  autoFocus
                  data-testid="selection-name"
                  aria-label={t('pictureStyles.newName', { name })}
                  defaultValue={name}
                  onFocus={(e) => e.target.select()}
                  onBlur={(e) => rename(d, e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter') rename(d, e.currentTarget.value);
                    else if (e.key === 'Escape') {
                      e.stopPropagation();
                      setRenaming(null);
                    }
                  }}
                />
              ) : (
                <button
                  type="button"
                  aria-current={isSelected(d)}
                  data-testid="selection-item"
                  onClick={(e) => onSelect(d, e.ctrlKey || e.metaKey || e.shiftKey)}
                  onDoubleClick={() => isShape(d) && setRenaming(keyOf(d))}
                  onKeyDown={(e) => {
                    if (e.key !== 'F2' || !isShape(d)) return;
                    e.preventDefault();
                    setRenaming(keyOf(d));
                  }}
                >
                  {name}
                </button>
              )}
              {isShape(d) && (
                <button
                  type="button"
                  className={styles.objectEye}
                  data-testid="selection-eye"
                  title={t(`pictureStyles.${d.hidden ? 'show' : 'hide'}`, { name })}
                  aria-label={t(`pictureStyles.${d.hidden ? 'show' : 'hide'}`, { name })}
                  onClick={() => show([d], !d.hidden)}
                >
                  {d.hidden ? <EyeOff size={14} aria-hidden /> : <Eye size={14} aria-hidden />}
                </button>
              )}
            </li>
          );
        })}
      </ul>
    </div>
  );
}
