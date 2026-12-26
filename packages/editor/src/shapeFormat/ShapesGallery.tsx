import { useTranslation } from '@blueoffice/i18n';
import { shapeIconPath } from '@blueoffice/ui';
import { DOC_LINES, DOC_SHAPE_GROUPS, changeShape } from './catalog';
import { gridKeys } from './gridKeys';
import { usePreview } from './livePreview';
import styles from './shapeFormat.module.css';

/** Every shape by kind, for Insert › Shapes and Change Shape (`change`: with a live preview). */
export function ShapesGallery({
  label,
  change,
  onPick,
}: {
  label: string;
  change?: boolean;
  onPick: (id: string) => void;
}) {
  const { t } = useTranslation();
  const preview = usePreview();
  const name = (id: string) =>
    t(id in DOC_LINES ? `shapeFormatDoc.line.${id}` : `presetShapes.name.${id}`);
  return (
    <div className={styles.shapes} role="menu" aria-label={label} onKeyDown={gridKeys}>
      {DOC_SHAPE_GROUPS.map((g) => {
        const title = t(`presetShapes.group.${g.id}`);
        return (
          <div key={g.id} role="group" aria-label={title}>
            <p className={styles.heading} aria-hidden="true">
              {title}
            </p>
            <div className={styles.tiles}>
              {g.shapes.map((id) => (
                <button
                  key={id}
                  type="button"
                  role="menuitem"
                  data-shape-preset={id}
                  title={name(id)}
                  aria-label={name(id)}
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => onPick(id)}
                  {...(change ? preview(...changeShape(id)) : {})}
                >
                  <svg width="20" height="20" viewBox="0 0 24 24" aria-hidden="true">
                    <path
                      d={DOC_LINES[id]?.path ?? shapeIconPath(id)}
                      fill="none"
                      stroke="currentColor"
                      strokeWidth="1.3"
                    />
                  </svg>
                </button>
              ))}
            </div>
          </div>
        );
      })}
    </div>
  );
}
