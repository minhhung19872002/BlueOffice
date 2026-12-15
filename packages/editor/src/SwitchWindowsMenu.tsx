import { useTranslation } from '@blueoffice/i18n';
import type { WindowPeer } from '@blueoffice/platform';
import { Popover } from '@blueoffice/ui';
import { AppWindowMac, Check, ChevronDown } from 'lucide-react';
import styles from './Editor.module.css';

/** View › Window › Switch Windows: this window (checked) and the other open documents. */
export function SwitchWindowsMenu({
  title,
  peers,
  onSwitch,
}: {
  /** This window's document name. */
  title: string;
  peers: WindowPeer[];
  onSwitch: (peerId: string) => void;
}) {
  const { t } = useTranslation();
  const label = t('commands.window.switch');
  const untitled = t('windows.untitled');
  return (
    <Popover
      label={label}
      testId="switch-windows"
      trigger={
        <>
          <AppWindowMac size={16} />
          <span>{label}</span>
          <ChevronDown size={12} />
        </>
      }
    >
      {(close) => (
        <div className={styles.menu} role="menu" aria-label={label}>
          <button
            type="button"
            role="menuitemradio"
            aria-checked="true"
            data-window="self"
            onMouseDown={(e) => e.preventDefault()}
            onClick={close}
          >
            <Check size={14} aria-hidden="true" />
            <span>{`1 ${title || untitled}`}</span>
          </button>
          {peers.map((p, i) => (
            <button
              key={p.id}
              type="button"
              role="menuitemradio"
              aria-checked="false"
              data-window={p.id}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => {
                close();
                onSwitch(p.id);
              }}
            >
              <span style={{ width: 14 }} aria-hidden="true" />
              <span>{`${i + 2} ${p.title || untitled}`}</span>
            </button>
          ))}
        </div>
      )}
    </Popover>
  );
}
