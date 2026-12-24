import type { FileAccess } from './types';

/**
 * What became of writing over the open file: written, not written because another program
 * (or window) changed it since it was read, or not possible (read-only, locked, moved).
 */
export type ReplaceResult = 'saved' | 'changed' | 'failed';

/** Saving over the open file did not happen; the document is not saved. */
export class FileSaveError extends Error {
  constructor(readonly reason: 'changed' | 'failed' | 'cancelled') {
    super(`file.save ${reason}`);
  }
}

/** The i18n key that says why the file dialog is shown instead. */
export const replaceMessage = (reason: 'changed' | 'failed'): string =>
  reason === 'changed' ? 'fileVariants.changedElsewhere' : 'fileVariants.cannotReplace';

/**
 * `files` with some calls answered differently. All its other calls stay: a copy made by
 * hand silently loses the optional ones, and Save then asks for a place every time.
 */
export function withFileCalls(files: FileAccess, calls: Partial<FileAccess>): FileAccess {
  return Object.assign(Object.create(files) as FileAccess, calls);
}

const isPath = (s: string): boolean => /[\\/]/.test(s);
export const pathName = (path: string): string => path.split(/[\\/]/).pop() ?? path;
const extension = (name: string): string => /\.([^.\\/]+)$/.exec(name)?.[1]?.toLowerCase() ?? '';
export const sameType = (a: string, b: string): boolean => extension(a) === extension(b);

/**
 * The file the open document belongs to. Save writes there without asking; the first save
 * of a new document, another file type, Save As, and the web ask through the file dialog.
 */
export class SaveFile {
  private path: string | null = null;

  /** Another document is open: its file, or none (new, from a template). */
  opened(path?: string | null): void {
    this.path = path && isPath(path) ? path : null;
  }

  /** `null` when the user cancelled. `notify` tells why Save has to ask after all. */
  async save(
    files: FileAccess,
    bytes: Uint8Array,
    name: string,
    mime: string,
    options: { as?: boolean; notify?: (reason: 'changed' | 'failed') => void } = {},
  ): Promise<{ path: string; name: string } | null> {
    const path = this.path;
    if (!options.as && path && files.replaceFile && sameType(path, name)) {
      const r = await files.replaceFile(path, bytes);
      if (r === 'saved') return { path, name: pathName(path) };
      options.notify?.(r);
    }
    const saved = await files.saveFile(bytes, name, mime);
    if (!saved) return null;
    this.opened(saved);
    return { path: saved, name: isPath(saved) ? pathName(saved) : name };
  }
}
