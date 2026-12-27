/** Info page of the File screen: where the file is, with its path to copy and its folder to open. */
import { useTranslation } from '@blueoffice/i18n';
import type { Platform } from '@blueoffice/platform';
import { Copy, FolderOpen } from 'lucide-react';
import { useState } from 'react';
import styles from './FilePlace.module.css';

/** The path of the open file and what can be done with one. */
export interface FilePlaceAccess {
  /** Absolute path; null for a file without a place (new, or in a browser). */
  path: () => string | null;
  copy: (text: string) => Promise<void>;
  /** Shows the file in its folder; absent where that cannot be done. */
  reveal?: (path: string) => Promise<void>;
}

/** The place `path` names, through what the platform can do. */
export const filePlace = (platform: Platform, path: () => string | null): FilePlaceAccess => ({
  path,
  copy: (text) => platform.clipboard.writeText(text),
  reveal: platform.shell.revealFile?.bind(platform.shell),
});

export function FilePlace({ path, access }: { path: string; access: FilePlaceAccess }) {
  const { t } = useTranslation();
  const [said, setSaid] = useState('');
  const tell = (done: Promise<void>, ok: string, failed: string) =>
    void done.then(
      () => setSaid(ok && t(ok)),
      () => setSaid(t(failed)),
    );
  // The folders as steps, the way a path is read aloud.
  const folders = path.split(/[\\/]/).filter(Boolean).slice(0, -1).join(' › ');
  return (
    <section
      className={styles.place}
      aria-label={t('backstage.place.title')}
      data-testid="file-place"
    >
      <p title={path}>{folders}</p>
      <div>
        <button
          type="button"
          data-testid="file-place-copy"
          onClick={() =>
            tell(access.copy(path), 'backstage.place.copied', 'backstage.place.notCopied')
          }
        >
          <Copy size={16} aria-hidden />
          {t('backstage.place.copy')}
        </button>
        {access.reveal && (
          <button
            type="button"
            data-testid="file-place-open"
            onClick={() => tell(access.reveal!(path), '', 'backstage.place.notOpened')}
          >
            <FolderOpen size={16} aria-hidden />
            {t('backstage.place.open')}
          </button>
        )}
        <span role="status">{said}</span>
      </div>
    </section>
  );
}
