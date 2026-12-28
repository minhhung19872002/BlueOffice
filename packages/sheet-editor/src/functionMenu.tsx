/** More Functions ▾ of the Formulas tab: the other categories, each with all its functions. */
import { FUNCTION_LINES } from './functionCatalog';
import { FlyMenu, type FlyLine } from './flyMenu';

const MORE = ['stat', 'eng', 'info', 'compat', 'db', 'web'] as const;

/** The functions of a catalog group in the order of the alphabet. */
export const functionsOf = (group: (typeof MORE)[number]): string[] =>
  FUNCTION_LINES[group]
    .trim()
    .split('\n')
    .map((line) => line.trim().split(' ', 1)[0] ?? '')
    .filter(Boolean)
    .sort();

export function MoreFunctions({
  t,
  label,
  more,
  close,
  onPick,
  onInsert,
}: {
  t: (key: string) => string;
  label: string;
  /** Name of the entry that opens the list of all functions. */
  more: string;
  close: () => void;
  onPick: (name: string) => void;
  onInsert: () => void;
}) {
  const insert: FlyLine = { id: 'formula.insertFunction', label: more, run: onInsert };
  const lines: FlyLine[] = MORE.map((group) => ({
    id: `formula.cat.${group}`,
    label: t(`sheetDlg.fn.cat.${group}`),
    items: [
      ...functionsOf(group).map((name) => ({
        id: `formula.fn.${name}`,
        label: name,
        run: () => onPick(name),
      })),
      'separator' as const,
      insert,
    ],
  }));
  return <FlyMenu lines={lines} close={close} label={label} testId="more-functions" />;
}
