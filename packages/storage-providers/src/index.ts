import type { DocumentRef, FileAccess, StoredDocument } from '@blueoffice/platform';
import { FileAccessStorage, webOpenExtensions } from '@blueoffice/platform';

/**
 * Local files: upload/download (or File System Access API) on the web, the real
 * disk on desktop — both through the platform's {@link FileAccess}. Saving is that of
 * {@link FileAccessStorage}: over the open file where the host can write there.
 */
export class LocalStorageProvider extends FileAccessStorage {
  constructor(
    files: FileAccess,
    accept: string[] = [
      '.docx',
      '.docm',
      '.dotx',
      '.dotm',
      '.txt',
      '.md',
      // Web pages and Flat OPC (CORE-FMT-003).
      ...webOpenExtensions('doc'),
      // PDF, best effort: the text of each page (CORE-FMT-004).
      '.pdf',
    ],
  ) {
    super(files, accept);
  }

  override async open(ref?: DocumentRef): Promise<StoredDocument | null> {
    if (ref) throw new Error('storage.local.openByRefUnsupported');
    return super.open();
  }
}

export * from './server';
