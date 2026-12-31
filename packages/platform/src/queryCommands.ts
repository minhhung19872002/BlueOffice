/**
 * BlueDoc engine commands that only read (queries): they change neither the document nor
 * where the caret is. One list for every place that must tell a query from an edit —
 * hosted sessions (`@blueoffice/hosted`: dirty tracking and view mode), the BlueScript
 * recorder (`@blueoffice/script`) and "repeat last command" (`@blueoffice/editor`).
 *
 * These lists used to be kept separately and a new background query was missed in one of
 * them three times (a saved session turned dirty again; the recorder wrote queries into the
 * script). Add a new query HERE; `packages/platform/test/queryCommands.test.ts` scans the
 * sources and fails when a query command is sent that this list does not know.
 */
export const DOC_QUERY_COMMANDS: readonly string[] = [
  'state',
  'fontList',
  'historyLen',
  // Looks for matches; going to one is `selectMatch`.
  'find',
  // Background queries of the editor: spelling marks, navigation pane, status bar, style pane.
  'spelling',
  'spellAt',
  'outline',
  'wordCount',
  // The accessibility state in the status bar and the document inspector.
  'inspect',
  'styleList',
  'styleDetails',
  // Read aloud, focused reader and the screen-reader text layer.
  'speechText',
  'speechRects',
  'speechLine',
  'speechTree',
  // Object and document information.
  'docObjects',
  'tableRowHeight',
  'tableFrame',
  'bookmarkList',
  // Sources, citation at the caret and style of the bibliography.
  'citeState',
  'oleInfo',
  'oleLinks',
  'smartArtInfo',
  'smartArtPreviews',
  'smartArtNodeAt',
  'vbaProject',
  'checkAdminFormat',
  'docProperties',
  'crossReferenceTargets',
  'notes',
  // Comments and revisions (Go To a comment).
  'review',
  // The ASK / FILLIN questions asked before an update of the fields.
  'fieldPrompts',
  // The building blocks a gallery content control offers.
  'buildingBlocks',
  // What dialogs, galleries and panes read when they open.
  'buildingBlockPreview',
  'equationTemplates',
  'mathStructures',
  'mathLatex',
  'mathOptions',
  'pageLayout',
  'pictureArtisticPreviews',
  'revealFormatting',
  'styleInspector',
  'styleOrganizer',
  'copy',
  // The list at the caret, the parts of a table style and the custom XML parts (dialogs, panes).
  'listDefinition',
  'tableStyleParts',
  'customXmlParts',
  // The enclosed character at the caret (dialog), the ink of the pages.
  'encloseInfo',
  'inkInfo',
  // Results of Find, the table line under the pointer, more dialogs.
  'clipForms',
  'findResults',
  'tableLineAt',
  'design',
  // What dialogs ask when they open.
  'tocState',
  'captionState',
  'noteSetup',
  'goToPlaces',
  'equation',
  'signatureLines',
  // Draws generated chart texts in the language of the interface.
  'setUiLanguage',
];
