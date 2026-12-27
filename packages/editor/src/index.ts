import '@blueoffice/ui/theme.css';

export { BlueEditor, type BlueEditorProps, type HostConfig } from './BlueEditor';
export { CommandRegistry, normalizeShortcut, type Command } from './commands';
export {
  elementScrollTarget,
  useWindowTools,
  type WindowTools,
  type WindowToolsOptions,
} from './windowTools';
export { useRecovery, type RecoverySource, type RecoveryTools } from './useRecovery';
export { useLeave, type LeaveDocument, type LeaveTools } from './useLeave';
export { overtypeInsert } from './overtype';
export { WordCountDialog } from './WordCountDialog';
export {
  CHART_KINDS,
  ChartDialog,
  fromGrid,
  parseValue,
  type ChartDialogMode,
  type ChartDialogProps,
  type ChartDraft,
} from './chart/ChartDialog';
export {
  changedFields,
  chartPreviewCommand,
  kindFields,
  newChartDraft,
  sameDraft,
} from './chart/chartDraft';
export {
  SelectDataDialog,
  chartSourceOf,
  draftOf,
  type ChartDataDraft,
  type ChartDataInfo,
  type ChartSourceChoice,
} from './chart/SelectData';
export {
  SaveChartTemplateDialog,
  chartDesignGroups,
  chartDesignLabels,
  layoutTexts,
} from './chart/chartDesign';
export {
  CHART_ELEMENT_ACTIONS,
  CHART_FORMAT_COMMAND,
  ChartElementsMenu,
  chartElementLabelKey,
  ChartElementsList,
  chartElementsGroup,
  registerChartElementCommands,
  type ChartCommandSpec,
  type ChartElementAction,
} from './chart/chartElements';
export {
  ChartFormatPane,
  chartElementIds,
  chartElementName,
  parseAmounts,
  parseNumber,
  type ChartFormatPaneProps,
} from './chart/ChartFormatPane';
export { DOC_REPEATABLE, RepeatTracker, SLIDE_REPEATABLE } from './repeat';
export {
  SHORTCUTS_FORMAT,
  assignShortcut,
  exportShortcuts,
  importShortcuts,
  loadShortcuts,
  saveShortcuts,
  shortcutFromKey,
  shortcutsKey,
  validShortcut,
  type ShortcutApp,
  type ShortcutMap,
} from './shortcuts';
export {
  ShortcutsDialog,
  useCustomShortcuts,
  type CustomShortcutsOptions,
  type ShortcutCommand,
  type ShortcutsDialogProps,
} from './ShortcutsDialog';
export {
  CUSTOMIZATION_FORMAT,
  CUSTOMIZATION_VERSION,
  exportCustomization,
  importCustomization,
  loadCustomization,
  ribbonKey,
  saveCustomization,
  type ImportResult,
  type UiCustomization,
} from './ribbonCustomization';
export {
  customizeCommands,
  RibbonCustomizeDialog,
  useRibbonCustomization,
  type CustomizeCommand,
  type CustomizePage,
  type RibbonCustomizationOptions,
  type RibbonCustomizeDialogProps,
} from './RibbonCustomizeDialog';
export { commandLabel, shortcutCommands, useContextMenu, type OpenContextMenu } from './commandUi';
export {
  SCRIPT_COMMAND_PREFIX,
  bindScripts,
  scriptShortcutConflict,
  useScriptBindings,
  validScriptShortcut,
} from './scriptBindings';
export { MacroBanner, PasswordDialog, SavePasswordPanel } from './SecurityPanels';
export { MacroViewer, useMacroViewer, type MacroViewerProps } from './MacroViewer';
export { SaveAsTypeDialog, planOpen, saveName, type OpenPlan } from './FileVariants';
export {
  BACKSTAGE_COMMANDS,
  FileBackstage,
  OTHER_FORMATS,
  type BackstageCommandAccess,
  type BackstagePageId,
  type BackstagePropertiesAccess,
  notePrinted,
  type FileBackstageProps,
} from './FileBackstage';
export { todaySerial } from './fileTemplates';
export { PdfExportDialog, type PdfExportDialogProps } from './PdfExportDialog';
export {
  FileProtectionUi,
  ProtectDialog,
  ProtectionBar,
  ProtectionStatus,
  OpenProtectionDialog,
  securityMessage,
  useFileProtection,
  type FileProtection,
  type RunSecurity,
  type SecurityAnswer,
} from './ProtectionPanels';
export type { EditorState } from './store';
export { SymbolPanel, useSymbolPickerLabels } from './SymbolPanel';
export { EquationDialog } from './DocDialogs';
export { EquationMenuPanel } from './InsertMenus';
export { equationInsertGroups } from './EquationTab';
export { IconPanel, useIconLibraryLabels } from './IconPanel';
export {
  insertDocIcons,
  insertSheetIcons,
  insertSlideIcons,
  type DocIconTarget,
  type IconRaster,
  type SlideIconTarget,
} from './insertIcons';
export { CheckDocumentDialog, type CheckDocumentBridge, type CheckTab } from './CheckDocument';
export { DocCheckDocumentDialog, docCheckBridge } from './DocCheckDocument';
export { ClipboardPanel, previewText } from './clipboard/ClipboardPanel';
export { taskPaneLabels } from './taskPaneLabels';
export {
  VersionsPane,
  versionDate,
  type ChangeRow,
  type CompareOutcome,
} from './versions/VersionsPane';
export {
  CLIP_HISTORY_MAX,
  ClipboardHistory,
  clipboardHistory,
  useClipboardHistory,
  type ClipApp,
  type ClipItem,
  type ClipKind,
} from './clipboard/history';
export {
  PASTE_OPTIONS_SHORTCUT,
  PasteOptionsButton,
  type PasteOptionItem,
  type PasteOptionsProps,
} from './clipboard/PasteOptions';
export { fromBase64, toBase64 } from './clipboard/docPaste';
export { CopyInFlight } from './clipboard/copyInFlight';
export { pictureTabLabels, presetName, registerPictureCommands } from './pictureTools';
// Shapes and pictures of BlueSheet have the same menus.
export { ArtisticPanel, ObjectsSize, PictureSize } from './PictureFormat';
export {
  PictureBorderPanel,
  PictureEffectsPanel,
  QuickStylesPanel as PictureQuickStylesPanel,
} from './PictureStyles';
export { DOC_SHAPES } from './ShapesMenu';
export { objectPlatform, objectToolsLabels, registerObjectCommands } from './objectTools';
// Spelling shared with BlueSheet / BlueSlide (CORE-SPELL-006).
export {
  SpellMenu,
  spellMenuLines,
  type SpellMenuActions,
  loadIgnoredWords,
  loadUserWords,
  saveIgnoredWord,
  saveUserWord,
} from './SpellMenu';
export { PROOF_LANGUAGES } from './SpellCheckDialog';
export {
  ProofWalkDialog,
  nextWalkIssue,
  posBefore,
  type ProofWalkActions,
  type WalkIssue,
} from './ProofWalkDialog';
// Print panel shared by the three apps (CORE-PRINT-001).
export {
  PrintPanel,
  jobOptions,
  PER_SHEET,
  PAPERS,
  type PrintApp,
  type PrintPanelProps,
} from './print/PrintPanel';
export { filePlace, type FilePlaceAccess } from './FilePlace';
export { PageTiles, type PageTilesProps } from './print/PageTiles';
export { PrintPicture, PrintTile } from './print/PrintTile';
export { PrintMargins, type MarginSide, type PageMargins } from './print/PrintMargins';
// Read aloud shared with BlueSheet / BlueSlide (CORE-LANG-003).
export {
  READ_RATES,
  ReadAloudSession,
  type ReadAloudListener,
  type ReadAloudSettings,
  type ReadAloudState,
  type ReadPosition,
  type ReadUnit,
} from './readAloud';
export {
  useReadAloud,
  type ReadAloud,
  type ReadAloudRequest,
  type ReadUnitKind,
} from './ReadAloudBar';
export {
  READ_ALOUD_COMMANDS,
  READ_ALOUD_SHORTCUT,
  ReadAloudLink,
  registerReadAloudCommands,
} from './readAloudCommands';
export { docReadRequest, docUnits, type SpeechHighlighter } from './docReadAloud';
// Focused reader (CORE-LANG-004).
export {
  FocusedReader,
  groupLines,
  lineOf,
  lineWindow,
  type FocusedReaderProps,
  type ReaderBlock,
  type ReaderLine,
  type WordBox,
} from './FocusedReader';
export {
  DEFAULT_READER_PREFS,
  READER_PALETTES,
  READER_PREFS_KEY,
  contrast,
  loadReaderPrefs,
  parseReaderPrefs,
  saveReaderPrefs,
  type ReaderPrefs,
  type ReaderTheme,
} from './focusedReaderPrefs';
export { docReaderBlocks, readerStart } from './docFocusedReader';
export { HYPHENATION_LIMITS, SYLLABLE_LIMITS, hyphenPoints, syllables } from './syllables';
export { ScreenClipDialog } from './ScreenClipDialog';
export { TrainingPane } from './TrainingPane';
// SmartArt dialog shared with BlueSheet / BlueSlide (CORE-SMART-005).
export {
  SMARTART_LAYOUTS,
  SMARTART_LIBRARY,
  SmartArtDialog,
  smartArtPicturePicker,
  smartArtPreviews,
  type SmartArtPreviewLoader,
  itemsOf as smartArtItemsOf,
  textOf as smartArtTextOf,
  type SmartArtDraft,
} from './SmartArtDialog';
// SmartArt Design tab and text pane shared with BlueSheet / BlueSlide (CORE-SMART-004).
export {
  SMARTART_COMMANDS,
  SmartArtLivePreview,
  SmartArtPaneToggle,
  SmartArtSelection,
  SmartArtTextPane,
  canSmartArtAction,
  latestOnly,
  openSteps,
  registerSmartArtTools,
  smartArtAction,
  smartArtDesignGroups,
  smartArtDesignLabels,
  type SmartArtPaneAnchor,
  type SmartArtPatch,
  type SmartArtState,
  type SmartArtToolsApi,
} from './SmartArtTools';
// Translation shared with BlueSheet / BlueSlide (CORE-LANG-001).
export {
  useTranslate,
  type Translate,
  type TranslateAction,
  type TranslateOpen,
  type TranslateRun,
  type TranslateSource,
} from './TranslatePane';
export { TranslateLink, registerTranslateCommands } from './translateCommands';
export {
  docInsertAfter,
  docSelectionText,
  translateDocumentSegments,
  translatedName,
} from './docTranslate';
export {
  AiNotice,
  useBlueAi,
  type AiApply,
  type AiFeature,
  type AiMaterial,
  type AiOpen,
  type AiPreview,
  type AiRunContext,
  type BlueAi,
} from './AiPane';
export { AiLink, registerAiCommands } from './aiCommands';
// Thesaurus shared with BlueSheet / BlueSlide (CORE-THES-001).
export {
  MENU_SYNONYMS,
  ThesaurusLink,
  thesaurusMenuEntry,
  useThesaurus,
  useThesaurusMenu,
  type Thesaurus,
  type ThesaurusMenuState,
  type ThesaurusOpen,
  type ThesaurusTarget,
} from './ThesaurusPane';
export { docReplaceWord, docWordAtCaret, type DocWord } from './docThesaurus';
export { DOC_AI_COMMANDS, docAiFeatures, docBodyText, docInsertResult } from './docAi';
// Dictation shared with BlueSheet / BlueSlide (CORE-LANG-002).
export {
  DICTATION_COMMANDS,
  DictationSession,
  applyTokens,
  composeDictation,
  diffEdit,
  normalizeWord,
  parseDictation,
  sentenceStart,
  type ComposeOptions,
  type DictationBreaks,
  type DictationEdit,
  type DictationListener,
  type DictationState,
  type DictationTarget,
  type DictationToken,
} from './dictation';
export { useDictation, type Dictation } from './DictationBar';
export {
  DICTATE_SHORTCUT,
  DICTATION_COMMANDS_IDS,
  DictationLink,
  registerDictationCommands,
} from './dictationCommands';
export { DOC_LINE_BREAK, docDictationTarget, type DictationPreviewer } from './docDictation';
export { QuickStylesPanel, QuickStylesStrip } from './PictureStyles';
// Hand drawing shared with BlueSlide (CORE-INK-001).
export { DrawLayer, type DrawLayerProps } from './draw/DrawLayer';
export { drawReplay, InkReplay, type InkReplayProps } from './draw/InkReplay';
export {
  DRAW_TOOLS,
  ERASERS,
  WIDTH_PRESETS,
  applyDrawCommand,
  isDrawChecked,
} from './draw/drawState';
export {
  HIGHLIGHTER_COLORS,
  INITIAL_DRAW,
  MIN_STEP,
  PEN_COLORS,
  REPLAY_GAP,
  REPLAY_SAMPLE_MS,
  RULER_LENGTH,
  RULER_THICKNESS,
  StrokeRecorder,
  brushOf,
  edgeDistance,
  handwritingStrokes,
  insidePolygon,
  lassoPick,
  previewWidth,
  projectOnEdge,
  replayTimeline,
  snapAngle,
  snapsToRuler,
  touches,
  visibleAt,
  type DrawState,
  type ReplayStroke,
} from './draw/inkTools';
export { AutoCorrectDialog, autoCorrectCommand, loadAutoCorrect } from './AutoCorrectDialog';
