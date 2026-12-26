import { useTranslation } from '@blueoffice/i18n';
import type { DocRibbonContext } from '../docRibbonTabs';
import styles from './shapeFormat.module.css';

/** Edit Shape: the points of the shape and of the text around it, above the shapes to change to. */
export function EditShapeEntries({
  c,
  close,
}: {
  c: Pick<DocRibbonContext, 'exec' | 'item'>;
  close: () => void;
}) {
  const { t } = useTranslation();
  return (
    <div className={styles.editEntries} role="menu" aria-label={t('docRibbon.shape.edit')}>
      {(
        [
          ['shape.editPoints', 'drawingPoints.outline'],
          ['picture.wrapPoints', 'drawingPoints.wrap'],
        ] as const
      ).map(([id, key]) => (
        <button
          key={id}
          type="button"
          role="menuitem"
          data-command={id}
          disabled={c.item(id, key, null).enabled === false}
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => {
            close();
            c.exec(id);
          }}
        >
          {t(key)}
        </button>
      ))}
    </div>
  );
}
