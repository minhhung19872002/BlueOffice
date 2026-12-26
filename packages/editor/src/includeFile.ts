/**
 * INCLUDETEXT and INCLUDEPICTURE (DOC-FIELD-002): the content of a file the user picks. The
 * field keeps the file's name; the file is never opened again by itself.
 */
import type { EditCommand, EditResult, Platform } from '@blueoffice/platform';

const TEXT_FILES = ['.docx', '.docm', '.dotx', '.doc', '.odt', '.txt', '.html', '.htm'];
const PICTURE_FILES = ['.png', '.jpg', '.jpeg', '.svg'];

function base64(bytes: Uint8Array): string {
  let s = '';
  for (let i = 0; i < bytes.length; i += 0x8000) {
    s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  }
  return btoa(s);
}

/** Asks for the file and inserts it; `null` when nothing was picked. */
export async function includeFile(
  files: Pick<Platform['files'], 'openFile'>,
  run: (c: EditCommand) => Promise<EditResult | null>,
  kind: 'INCLUDETEXT' | 'INCLUDEPICTURE',
  bookmark: string,
): Promise<EditResult | null> {
  const text = kind === 'INCLUDETEXT';
  const file = await files.openFile(text ? TEXT_FILES : PICTURE_FILES);
  if (!file) return null;
  return run({
    cmd: 'includeFile',
    kind: text ? 'text' : 'picture',
    name: file.name,
    data: base64(file.bytes),
    ...(text && bookmark ? { bookmark } : {}),
  });
}

/** Message key of a refused file. */
export const includeError = (error: string): string =>
  error === 'noBookmark'
    ? 'fieldDialog.noBookmark'
    : error === 'emptyFile'
      ? 'fieldDialog.emptyFile'
      : 'errors.open';
