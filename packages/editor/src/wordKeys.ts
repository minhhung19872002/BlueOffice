/**
 * Keys that word processors have beside the first one of a command (measured in the reference's
 * own key table, `docs/ui/shortcuts.md`). The first key is registered with the command; the user's
 * own shortcut of a command takes the place of the first one only.
 */
export const WORD_KEYS: Readonly<Record<string, readonly string[]>> = {
  'edit.goTo': ['F5'],
  'edit.copy': ['Ctrl+Insert'],
  'edit.cut': ['Shift+Delete'],
  'edit.undo': ['Alt+Backspace'],
  'edit.redo': ['Alt+Shift+Backspace'],
  'edit.repeat': ['Alt+Enter'],
  'edit.selectAll': ['Ctrl+Num5'],
  'edit.repeatFind': ['Ctrl+Alt+Y'],
  'file.save': ['Shift+F12', 'Alt+Shift+F2'],
  'file.open': ['Ctrl+F12', 'Ctrl+Alt+F2'],
  'file.print': ['Ctrl+F2', 'Ctrl+Shift+F12', 'Ctrl+Alt+I'],
  'file.close': ['Ctrl+F4'],
  'format.bold': ['Ctrl+Shift+B'],
  'format.italic': ['Ctrl+Shift+I'],
  'format.underline': ['Ctrl+Shift+U'],
  'format.subscript': ['Ctrl+Shift+-'],
  'format.fontDialog': ['Ctrl+Shift+F', 'Ctrl+Shift+P'],
  'format.clearChar': ['Ctrl+Shift+Z'],
  'format.copyFormat': ['Ctrl+Shift+C'],
  'format.highlight': ['Ctrl+Alt+H'],
  'style.normal': ['Alt+Shift+Num5'],
  'fields.lock': ['Ctrl+3'],
  'fields.unlock': ['Ctrl+4'],
  'fields.unlink': ['Ctrl+6'],
  'fields.next': ['Alt+F1'],
  'fields.previous': ['Alt+Shift+F1'],
  'references.updateFields': ['Alt+Shift+U'],
  'view.stylesPane': ['Ctrl+Shift+S'],
  'view.zoomIn': ['Ctrl+Alt+='],
  'review.wordCount': ['Ctrl+Shift+G'],
  'review.readAloud': ['Ctrl+Alt+Space'],
  'insert.bookmark': ['Ctrl+Shift+F5'],
  'hf.linkToPrevious': ['Alt+Shift+R'],
  'script.viewMacros': ['Alt+F8'],
  'mailings.checkErrors': ['Alt+Shift+K'],
  'mailings.mergeDocument': ['Alt+Shift+N'],
  'mailings.finishPrint': ['Alt+Shift+M'],
  'mailings.editRecipients': ['Alt+Shift+E'],
  'mailings.insertField': ['Alt+Shift+F'],
};

/** Keys that browsers and their windows keep for themselves: in the desktop app only. */
export const DESKTOP_KEYS: readonly string[] = [
  'Ctrl+F4',
  'Ctrl+Tab',
  'Ctrl+PageUp',
  'Ctrl+PageDown',
  'Ctrl+Shift+W',
  'Ctrl+Shift+B',
  'Ctrl+Shift+I',
];
