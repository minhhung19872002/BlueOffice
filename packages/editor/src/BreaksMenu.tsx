import { useTranslation } from '@blueoffice/i18n';
import type { EditCommand } from '@blueoffice/platform';
import { Popover } from '@blueoffice/ui';
import { ChevronDown, SeparatorHorizontal } from 'lucide-react';
import styles from './Editor.module.css';

/** Layout › Breaks entries: page / text wrapping breaks (§17.3.3.1 br) and section breaks (§17.18.77). */
const BREAKS: { id: string; group: 'page' | 'section'; cmd: EditCommand }[] = [
  { id: 'page', group: 'page', cmd: { cmd: 'insertPageBreak' } },
  // A text wrapping break is the line break of Shift+Enter (vertical tab in the text).
  { id: 'textWrapping', group: 'page', cmd: { cmd: 'insertText', text: '\u000b' } },
  { id: 'nextPage', group: 'section', cmd: { cmd: 'insertSectionBreak', kind: 'nextPage' } },
  { id: 'continuous', group: 'section', cmd: { cmd: 'insertSectionBreak', kind: 'continuous' } },
  { id: 'evenPage', group: 'section', cmd: { cmd: 'insertSectionBreak', kind: 'evenPage' } },
  { id: 'oddPage', group: 'section', cmd: { cmd: 'insertSectionBreak', kind: 'oddPage' } },
];

export function BreaksMenu({
  disabled,
  run,
}: {
  disabled: boolean;
  run: (cmd: EditCommand) => void;
}) {
  const { t } = useTranslation();
  const label = t('commands.layout.breaks');
  return (
    <Popover
      label={label}
      disabled={disabled}
      testId="layout-breaks"
      trigger={
        <>
          <SeparatorHorizontal size={16} />
          <span>{label}</span>
          <ChevronDown size={12} />
        </>
      }
    >
      {(close) => (
        <div className={styles.menu} role="menu" aria-label={label}>
          {(['page', 'section'] as const).map((group) => (
            <div key={group} role="group" aria-label={t(`breaks.${group}Heading`)}>
              <div className={styles.menuHeading}>{t(`breaks.${group}Heading`)}</div>
              {BREAKS.filter((b) => b.group === group).map((b) => (
                <button
                  key={b.id}
                  type="button"
                  role="menuitem"
                  data-break={b.id}
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => {
                    close();
                    run(b.cmd);
                  }}
                >
                  <strong>{t(`breaks.${b.id}`)}</strong>
                  <span className={styles.hint}>{t(`breaks.${b.id}Hint`)}</span>
                </button>
              ))}
            </div>
          ))}
        </div>
      )}
    </Popover>
  );
}
