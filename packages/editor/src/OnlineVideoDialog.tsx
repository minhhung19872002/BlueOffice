import { useTranslation } from '@blueoffice/i18n';
import { Dialog } from '@blueoffice/ui';
import { useState } from 'react';
import styles from './Editor.module.css';

/** A video address the dialog accepts: http(s) only. */
export function videoUrl(text: string): string | null {
  try {
    const u = new URL(text.trim());
    return u.protocol === 'https:' || u.protocol === 'http:' ? u.href : null;
  } catch {
    return null;
  }
}

/** Width × height of the poster frame (16:9, CSS pixels → inserted at 96 dpi). */
export const POSTER_SIZE = [480, 270] as const;

/**
 * Poster frame of an online video: a dark 16:9 frame with a play button, the title and the
 * site's host name (drawn here; nothing is fetched from the site).
 */
export async function videoPoster(url: string, title: string): Promise<Uint8Array> {
  const [w, h] = POSTER_SIZE;
  const canvas = document.createElement('canvas');
  canvas.width = w;
  canvas.height = h;
  const g = canvas.getContext('2d');
  if (!g) throw new Error('canvas');
  g.fillStyle = '#1f2933';
  g.fillRect(0, 0, w, h);
  // Play button.
  g.fillStyle = 'rgba(255,255,255,0.92)';
  g.beginPath();
  g.arc(w / 2, h / 2 - 10, 34, 0, Math.PI * 2);
  g.fill();
  g.fillStyle = '#1f2933';
  g.beginPath();
  g.moveTo(w / 2 - 11, h / 2 - 30);
  g.lineTo(w / 2 - 11, h / 2 + 10);
  g.lineTo(w / 2 + 21, h / 2 - 10);
  g.closePath();
  g.fill();
  g.fillStyle = '#ffffff';
  g.textAlign = 'center';
  g.font = '600 18px sans-serif';
  const text = title.trim() || new URL(url).host;
  g.fillText(text.length > 48 ? `${text.slice(0, 47)}…` : text, w / 2, h - 52, w - 32);
  g.fillStyle = '#c7d0d9';
  g.font = '14px sans-serif';
  g.fillText(new URL(url).host, w / 2, h - 28, w - 32);
  const blob = await new Promise<Blob | null>((ok) => canvas.toBlob(ok, 'image/png'));
  if (!blob) throw new Error('png');
  return new Uint8Array(await blob.arrayBuffer());
}

/** Insert › Online Video: a video address (and title) inserted as a linked poster frame. */
export function OnlineVideoDialog({
  onInsert,
  onClose,
}: {
  onInsert: (url: string, title: string) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [address, setAddress] = useState('');
  const [title, setTitle] = useState('');
  const url = videoUrl(address);
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('onlineVideo.title')}
      testId="online-video-dialog"
      footer={
        <>
          <button type="button" className={styles.dialogButton} onClick={onClose}>
            {t('security.cancel')}
          </button>
          <button
            type="submit"
            form="online-video-form"
            className={styles.dialogPrimary}
            data-testid="online-video-insert"
            disabled={!url}
          >
            {t('onlineVideo.insert')}
          </button>
        </>
      }
    >
      <form
        id="online-video-form"
        className={styles.fieldset}
        onSubmit={(e) => {
          e.preventDefault();
          if (url) onInsert(url, title);
        }}
      >
        <p className={styles.hint}>{t('onlineVideo.hint')}</p>
        <label>
          {t('onlineVideo.address')}
          <input
            data-testid="online-video-address"
            value={address}
            autoFocus
            placeholder="https://"
            onChange={(e) => setAddress(e.target.value)}
          />
        </label>
        <label>
          {t('onlineVideo.name')}
          <input
            data-testid="online-video-name"
            value={title}
            onChange={(e) => setTitle(e.target.value)}
          />
        </label>
      </form>
    </Dialog>
  );
}
