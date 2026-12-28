/**
 * What the engine answers when it refuses a command or cannot read a file: short codes
 * (`noSelection`, `badColor`) and English phrases (`unsupported: the caret is not in a table`).
 * The interface shows them as sentences in the language of the user (`engineErrors.*`).
 */

type Translate = (key: string) => string;

/** Codes with a sentence of their own (`engineErrors.<code>`). */
const CODES = [
  'cutNotCopied',
  'pasteIncomplete',
  'noSelection',
  'noMarkList',
  'noSlide',
  'noText',
  'noTable',
  'noShape',
  'noPicture',
  'noLayout',
  'noCustomShow',
  'noAnimation',
  'noFreeform',
  'noCell',
  'noPlaceholder',
  'noComment',
  'noClip',
  'clipMissingPart',
  'noSection',
  'noObject',
  'noChart',
  'chartDataLocked',
  'noStyle',
  'noTheme',
  'masterView',
  'notMasterView',
  'masterViewCollab',
  'protected',
  'readOnly',
  'badImage',
  'badSound',
  'badLink',
  'badName',
  'badRange',
  'badFile',
  'emptyName',
  'emptyText',
  'emptyComment',
  'nameTaken',
  'duplicateName',
  'unsupportedLink',
  'unsafeAction',
  'linkedObject',
  'unsupported',
  'notSvg',
  'notShape',
  'mergeShapesOnly',
  'mergeSameGroup',
  'mergeNeedsTwo',
  'mergeEmpty',
  'groupNeedsTwo',
  'groupSameLevel',
  'groupPlaceholder',
  'groupPages',
  'connectNeedsTwo',
  'masterInUse',
  'layoutInUse',
  'lastSlide',
  'lastMaster',
  'defaultStyle',
  'zOrderEnd',
] as const;

/** Phrases of the engines that reach the interface. */
const PHRASES: readonly (readonly [RegExp, string])[] = [
  [/^(no document is open|engine\.notInitialized|noDocument)$/, 'noDocument'],
  [/^unsupported file type\b/, 'fileType'],
  [/^spreadsheet error: (selection too large to copy|paste area too large)$/, 'tooManyCells'],
  [/^spreadsheet error: paste area outside the sheet$/, 'pasteOutside'],
  [/^spreadsheet error: not possible with several areas$/, 'severalAreas'],
  [/^(cannot read (document|presentation)|spreadsheet error)\b/, 'unreadable'],
  [/^page \d+ out of range$/, 'noPage'],
  [/^wrong password$/, 'wrongPassword'],
  [/^password required$/, 'passwordRequired'],
  [/^encryption error\b/, 'encryption'],
  [/^(layout|rendering) failed\b/, 'drawing'],
  [/^engine\.workerCrashed$/, 'crashed'],
  [/^(position does not address a paragraph|invalid position|operation does not match)/, 'stale'],
  [/^invalid clipboard data\b/, 'clipboard'],
  [/^invalid regular expression\b/, 'pattern'],
  [/caret is not in a table/, 'caretNotInTable'],
  [/selection holds a table/, 'selectionHoldsTable'],
  [/(inside|in) a table$|paragraph inside a table/, 'insideTable'],
  [/not in a list|unknown list/, 'notInList'],
  [/no list above to continue/, 'noListAbove'],
  [/no (floating )?picture here|not a floating picture/, 'noPicture'],
  [/no shape here/, 'noShape'],
  [/no chart here/, 'noChart'],
  [/no (SmartArt|object) here/, 'noObject'],
  [/cells do not form a rectangle/, 'notRectangle'],
  [/^too many cells$/, 'tooManyCells'],
];

/**
 * The sentence for an engine error, `null` when it is not one of the engine's own (an error
 * of the system or of a service: the caller shows its message).
 */
export function engineErrorText(t: Translate, error: unknown): string | null {
  let raw = (error instanceof Error ? error.message : String(error ?? '')).trim();
  raw = raw.replace(/^(?:Error: )?(?:unsupported|invalid command): /, '');
  if ((CODES as readonly string[]).includes(raw)) return t(`engineErrors.${raw}`);
  for (const [re, key] of PHRASES) if (re.test(raw)) return t(`engineErrors.${key}`);
  if (/^bad[A-Z][A-Za-z]*$/.test(raw)) return t('engineErrors.badValue');
  // Any other code: never shown as it is.
  if (/^[a-z]+(?:[A-Z][a-z]+)+$/.test(raw)) return t('engineErrors.other');
  return null;
}
