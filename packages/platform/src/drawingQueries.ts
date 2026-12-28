/**
 * Commands outside the engine's list of document queries that only read: with `DOC_QUERY_COMMANDS`, every place that tells
 * a query from an edit takes them (hosted sessions, the script recorder, repeat).
 */
export const DRAWING_QUERY_COMMANDS: readonly string[] = [
  'drawingLayout',
  'drawingPoints',
  'drawingPreview',
  'hyphenCandidate',
  'objectPicture',
  'pastePreview',
  'patternFills',
  'shapeSettings',
  'sourceDocument',
  'textWarpPreviews',
];
