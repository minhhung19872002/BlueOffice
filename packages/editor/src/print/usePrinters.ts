import type { PrinterInfo, PrintService } from '@blueoffice/platform';
import { useEffect, useState } from 'react';

/** The way of printing that asks the system for a printer. */
export const SYSTEM_DIALOG = '';

/** The printer of the last job, kept while the app runs. */
let last: string | undefined;

export interface Printers {
  /** `null` until they are known. */
  list: PrinterInfo[] | null;
  /** {@link SYSTEM_DIALOG} or the name of a printer. */
  chosen: string;
  choose: (name: string) => void;
}

/** The printers of this computer, none where only the system's dialog knows them. */
export function usePrinters(service: PrintService | undefined): Printers {
  const canList = !!service?.printers && !!service.printTo;
  const [list, setList] = useState<PrinterInfo[] | null>(canList ? null : []);
  const [picked, setPicked] = useState<string | undefined>(last);
  useEffect(() => {
    if (!canList) return undefined;
    let live = true;
    void service?.printers?.().then(
      (v) => live && setList(v),
      () => live && setList([]),
    );
    return () => {
      live = false;
    };
  }, [service, canList]);
  const known = list?.some((p) => p.name === picked) || picked === SYSTEM_DIALOG;
  return {
    list,
    chosen: known ? picked! : (list?.find((p) => p.default)?.name ?? SYSTEM_DIALOG),
    choose: (name) => {
      last = name;
      setPicked(name);
    },
  };
}
