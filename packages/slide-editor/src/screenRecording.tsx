import { useTranslation } from '@blueoffice/i18n';
import type { ScreenRecorder } from '@blueoffice/platform';
import { useEffect, useState } from 'react';
import { formatElapsed } from './show';
import styles from './showTools.module.css';

/** The bar shown while a window or screen is recorded (Record › Screen Recording). */
export function ScreenRecordingBar({ recorder }: { recorder: ScreenRecorder }) {
  const { t } = useTranslation();
  const [start] = useState(() => Date.now());
  const [now, setNow] = useState(start);
  useEffect(() => {
    const id = setInterval(() => setNow(Date.now()), 500);
    return () => clearInterval(id);
  }, []);
  return (
    <div className={styles.screenBar} role="status" data-testid="screen-recording">
      <span className={styles.recDot} aria-hidden="true" />
      <span>{t('recordTab.recording', { time: formatElapsed(now - start) })}</span>
      <button type="button" data-testid="screen-recording-stop" onClick={() => recorder.stop()}>
        {t('recordTab.stop')}
      </button>
      <button type="button" onClick={() => recorder.cancel()}>
        {t('showRecord.cancel')}
      </button>
    </div>
  );
}
