import { useTranslation } from '@blueoffice/i18n';
import type { EditCommand } from '@blueoffice/platform';
import { Popover } from '@blueoffice/ui';
import { ChevronDown, ListPlus } from 'lucide-react';
import styles from './Editor.module.css';

/**
 * References › Table of Contents › Add Text: puts the paragraph in the table of contents at
 * a level (its heading style) or keeps it out (§17.3.1.20 outlineLvl = body text).
 */
export function AddTextMenu({
  disabled,
  run,
}: {
  disabled: boolean;
  run: (cmd: EditCommand) => void;
}) {
  const { t } = useTranslation();
  const label = t('addText.label');
  const entries: { id: string; label: string; cmd: EditCommand }[] = [
    {
      id: 'none',
      label: t('addText.none'),
      cmd: { cmd: 'formatParagraph', format: { kind: 'props', format: { outlineLevel: 10 } } },
    },
    ...[1, 2, 3].map((level) => ({
      id: String(level),
      label: t('addText.level', { level }),
      cmd: { cmd: 'applyStyle', id: `Heading${level}` } as EditCommand,
    })),
  ];
  return (
    <Popover
      label={label}
      disabled={disabled}
      testId="add-text"
      trigger={
        <>
          <ListPlus size={16} />
          <span>{label}</span>
          <ChevronDown size={12} />
        </>
      }
    >
      {(close) => (
        <div className={styles.menu} role="menu" aria-label={label}>
          {entries.map((e) => (
            <button
              key={e.id}
              type="button"
              role="menuitem"
              data-add-text={e.id}
              onMouseDown={(ev) => ev.preventDefault()}
              onClick={() => {
                close();
                run(e.cmd);
              }}
            >
              {e.label}
            </button>
          ))}
        </div>
      )}
    </Popover>
  );
}
