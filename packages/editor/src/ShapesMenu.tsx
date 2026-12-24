import { useTranslation } from '@blueoffice/i18n';
import { Icon, Popover } from '@blueoffice/ui';
import { ChevronDown } from 'lucide-react';

/**
 * Insert › Shapes: preset geometries (ECMA-376 Part 1, §20.1.10.56 ST_ShapeType) with the
 * size each is inserted at, in points. The tiles are BlueOffice's own drawings.
 */
export const DOC_SHAPES: { preset: string; size: [number, number]; path: string }[] = [
  { preset: 'rect', size: [96, 72], path: 'M3 5h18v14H3z' },
  {
    preset: 'roundRect',
    size: [96, 72],
    path: 'M7 5h10a4 4 0 0 1 4 4v6a4 4 0 0 1-4 4H7a4 4 0 0 1-4-4V9a4 4 0 0 1 4-4z',
  },
  { preset: 'ellipse', size: [96, 72], path: 'M12 5a9 7 0 1 0 0.01 0z' },
  { preset: 'triangle', size: [80, 72], path: 'M12 4l9 16H3z' },
  { preset: 'rtTriangle', size: [80, 72], path: 'M4 4v16h16z' },
  { preset: 'diamond', size: [80, 80], path: 'M12 3l9 9-9 9-9-9z' },
  { preset: 'pentagon', size: [96, 60], path: 'M3 6h13l5 6-5 6H3z' },
  { preset: 'hexagon', size: [96, 72], path: 'M7 5h10l4 7-4 7H7l-4-7z' },
  { preset: 'rightArrow', size: [96, 48], path: 'M3 9h11V5l7 7-7 7v-4H3z' },
  { preset: 'leftArrow', size: [96, 48], path: 'M21 9H10V5l-7 7 7 7v-4h11z' },
  { preset: 'upArrow', size: [48, 96], path: 'M9 21V10H5l7-7 7 7h-4v11z' },
  { preset: 'downArrow', size: [48, 96], path: 'M9 3v11H5l7 7 7-7h-4V3z' },
  {
    preset: 'star5',
    size: [80, 80],
    path: 'M12 3l2.6 5.6 6.1.7-4.5 4.2 1.2 6L12 16.6 6.6 19.5l1.2-6-4.5-4.2 6.1-.7z',
  },
  { preset: 'wedgeRectCallout', size: [120, 72], path: 'M3 4h18v11H11l-5 5v-5H3z' },
];

/** The tiles of the shapes. */
export function ShapesGrid({ onPick }: { onPick: (shape: (typeof DOC_SHAPES)[number]) => void }) {
  const { t } = useTranslation();
  const label = t('commands.insert.shapes');
  return (
    <div
      role="menu"
      aria-label={label}
      style={{ display: 'grid', gridTemplateColumns: 'repeat(7, 32px)', gap: 4, padding: 4 }}
    >
      {DOC_SHAPES.map((s) => (
        <button
          key={s.preset}
          type="button"
          role="menuitem"
          data-shape-preset={s.preset}
          title={t(`shapes.${s.preset}`)}
          aria-label={t(`shapes.${s.preset}`)}
          style={{ width: 32, height: 32, display: 'grid', placeItems: 'center' }}
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => onPick(s)}
        >
          <svg width="22" height="22" viewBox="0 0 24 24" aria-hidden="true">
            <path d={s.path} fill="none" stroke="currentColor" strokeWidth="1.5" />
          </svg>
        </button>
      ))}
    </div>
  );
}

/** The Shapes dropdown of Insert › Illustrations. */
export function ShapesMenu({
  disabled,
  onPick,
}: {
  disabled: boolean;
  onPick: (shape: (typeof DOC_SHAPES)[number]) => void;
}) {
  const { t } = useTranslation();
  const label = t('commands.insert.shapes');
  return (
    <Popover
      label={label}
      disabled={disabled}
      testId="shapes-menu"
      trigger={
        <>
          <Icon name="insert.shapes" size={20} />
          <span>{label}</span>
          <ChevronDown size={12} />
        </>
      }
    >
      {(close) => (
        <ShapesGrid
          onPick={(s) => {
            close();
            onPick(s);
          }}
        />
      )}
    </Popover>
  );
}
