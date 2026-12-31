export { BlueFluentProvider, blueOfficeBrand, blueOfficeFluentTheme } from './BlueFluentProvider';
export { Dialog, type DialogProps } from './Dialog';
export { UnsavedDialog, type UnsavedAnswer, type UnsavedDialogLabels } from './UnsavedDialog';
export {
  Accel,
  accelText,
  DialogButton,
  DialogButtonLabels,
  DialogButtons,
  DialogCheck,
  DialogField,
  DialogGroup,
  dialogKeyDown,
  DialogPicks,
  DialogTabs,
  lengthUnit,
  parseSpin,
  POINTS,
  Spin,
  spinText,
  type SpinUnit,
} from './DialogParts';
export {
  FileTypeDialog,
  type FileTypeDialogLabels,
  type FileTypeDialogProps,
  type FileTypeOption,
} from './FileTypeDialog';
export {
  ribbonLabels,
  SIMPLIFIED_COUNT,
  simplifiedItems,
  useRibbonGrowth,
  type RibbonGroup,
  type RibbonItem,
  type RibbonLabels,
  type RibbonLauncher,
  type RibbonFileMenu,
  type RibbonProps,
  type RibbonCustomizeMenu,
  type RibbonTab,
} from './Ribbon';
export {
  addCustomGroup,
  addCustomTab,
  addGroupCommand,
  applyRibbonCustomization,
  compactCustomization,
  customizationTree,
  DEFAULT_QAT,
  isCustomId,
  isEmptyCustomization,
  mergeOrder,
  moveGroupCommand,
  moveNode,
  nodeKey,
  qatAdd,
  qatCommands,
  qatMove,
  qatRemove,
  removeCustomNode,
  removeGroupCommand,
  renameNode,
  resetTab,
  ribbonItems,
  sanitizeCustomization,
  sanitizeQat,
  setNodeHidden,
  type CustomGroup,
  type CustomTab,
  type QatCustomization,
  type RibbonCustomization,
  type RibbonNode,
  type TreeGroup,
  type TreeTab,
} from './ribbonCustomize';
export {
  arrangeTabs,
  decideActiveTab,
  EMPTY_TRACKER,
  RIBBON_CONTEXTS,
  type ActiveTabDecision,
  type ContextTracker,
  type RibbonContext,
} from './ribbonContext';
export {
  getRibbonPrefs,
  setRibbonDefaults,
  setRibbonPrefs,
  toggleRibbonAutoHide,
  toggleRibbonCollapsed,
  toggleRibbonSimplified,
  useRibbonPrefs,
  type RibbonPrefs,
} from './ribbonMode';
export {
  planRibbonLayout,
  type CollapseLevel,
  type GroupWidths,
  type RibbonLayoutPlan,
} from './ribbonLayout';
export {
  StatusAccessibility,
  accessibilityState,
  useAccessibilityState,
  type AccessibilityCheckOptions,
  type AccessibilityReport,
  type AccessibilityState,
  type StatusAccessibilityProps,
} from './StatusAccessibility';
export {
  StatusButtons,
  StatusZoom,
  type StatusBarCustomize,
  type StatusBarMenuItem,
  type StatusBarProps,
  type StatusToggle,
  type StatusZoomProps,
} from './StatusBar';
export {
  STATUS_ITEMS,
  isStatusItemShown,
  loadStatusPrefs,
  sanitizeStatusPrefs,
  saveStatusPrefs,
  setStatusItem,
  shownStatusItems,
  statusBarKey,
  useStatusBarPrefs,
  type StatusBarApp,
  type StatusBarCustomization,
  type StatusBarPrefs,
  type StatusItemDef,
} from './statusBarPrefs';
export {
  getSeparatorsPref,
  setSeparatorsPref,
  useSeparatorsPref,
  validSeparators,
  type Separators,
} from './separatorsPref';
export { THEME_SETTINGS, getThemePref, setThemePref, useThemePref } from './themePref';
export {
  nextTheme,
  resolveTheme,
  useResolvedTheme,
  type ResolvedTheme,
  type SystemThemeSignals,
  type ThemeSetting,
} from './theme';
export { MenuCloseContext, Popover, type PopoverProps } from './Popover';
export {
  CommentThreads,
  type CommentThread,
  type CommentThreadsLabels,
  type CommentThreadsProps,
  type ThreadComment,
} from './CommentThreads';
export {
  CommentTaskLine,
  MentionComposer,
  MentionText,
  type MentionComposerLabels,
  type MentionComposerProps,
  type MentionSubmit,
} from './MentionComposer';
export * from './mentions';
export * from './tokens';
export * from './icons';
export { getDensity, nextDensity, setDensity, useDensity, type Density } from './density';
export {
  SymbolPicker,
  moveIndex as moveSymbolIndex,
  type SymbolPickerLabels,
  type SymbolPickerProps,
} from './SymbolPicker';
export {
  SPECIAL_CHARACTERS,
  VIETNAMESE_BLOCK,
  foldText,
  formatCodePoint,
  loadRecentSymbols,
  pushRecentSymbol,
  searchSymbols,
  symbolBlocks,
  symbolEntry,
  type SpecialCharacterId,
  type SymbolBlock,
  type SymbolEntry,
} from './symbols/catalog';
export {
  IconLibraryPicker,
  type IconLibraryLabels,
  type IconLibraryPickerProps,
  type IconPick,
} from './IconLibraryPicker';
export {
  iconLocale,
  loadIconLibrary,
  searchIcons,
  type IconLibrary,
  type IconLibraryCategory,
  type IconLibraryEntry,
  type IconLibraryManifest,
  type IconLocale,
} from './iconLibrary/catalog';
export { svgToPng } from './iconLibrary/raster';
export {
  isCaptionTarget,
  type QuickAccessItem,
  type SaveState,
  type TitleBarProps,
  titleBarWindow,
  type TitleBarWindow,
  type WindowControls,
} from './TitleBar';
export {
  CommandSearch,
  isCommandSearchKey,
  useCommandSearchShortcut,
  type CommandSearchLabels,
  type CommandSearchProps,
} from './CommandSearch';
export {
  flattenRibbon,
  loadRecentCommands,
  normalize,
  pushRecentCommand,
  relatedCommands,
  searchCommands,
  type SearchEntry,
} from './searchRank';
export {
  ContextMenu,
  isContextMenuKey,
  isEntry,
  menuPointOf,
  type ContextMenuProps,
  type MenuEntry,
  type MenuLine,
  type MenuSearch,
} from './ContextMenu';
export {
  menuSearch,
  pasteOptionLines,
  withAccessKeys,
  type MenuKeys,
  type PasteWay,
} from './menuKeys';
export {
  CONTEXT_MENUS,
  DOC_COMMENT_LINES,
  DOC_FIELD_LINES,
  DOC_MENUS,
  DOC_SUBMENUS,
  SLIDE_MENU_OPTIONAL,
  SLIDE_SUBMENUS,
  SHEET_MENUS,
  SLIDE_MENUS,
  registryMenuLookup,
  resolveMenu,
  ribbonMenuLookup,
  type DocMenuContext,
  type MenuLookup,
  type MenuSpec,
  type SheetMenuContext,
  type SlideMenuContext,
} from './contextMenus';
export {
  assignKeyTips,
  keyTipHit,
  keyTipMatches,
  KEYTIP_OVERRIDES,
  type KeyTipEntry,
} from './keyTips';
export { KeyTipsLayer, type KeyTipsLayerProps } from './KeyTipsLayer';
export {
  MINI_CLOSE_AT,
  MINI_FADE_FROM,
  MiniToolbar,
  miniOpacity,
  rectDistance,
  type MiniToolbarProps,
} from './MiniToolbar';
export {
  CHART_TEMPLATES_KEY,
  ChartChoices,
  ChartColorsMenu,
  ChartLayoutMenu,
  ChartStyleGallery,
  ChartStyleStrip,
  ChartTemplateList,
  deleteChartTemplate,
  loadChartTemplates,
  saveChartTemplate,
  type ChartDesignGalleryData,
  type ChartDesignLabels,
  type ChartPresetPreview,
  type ChartTemplateListLabels,
  type NamedChartTemplate,
} from './ChartDesign';
export { StyleStrip, stripRun, type StripChoice } from './StyleStrip';
export {
  COMPRESS_PPI,
  CROP_RATIOS,
  CROP_SHAPES,
  DUOTONES,
  hasPreset,
  TONE_PRESETS,
  LUM_PRESETS,
  RECOLOR_PRESETS,
  RECOLOR_RESET,
  SATURATION_PRESETS,
  SHARPNESS_PRESETS,
  TRANSPARENCY_PRESETS,
  PictureAdjustDialog,
  PictureColorGallery,
  PictureCompressDialog,
  PictureCorrectionsGallery,
  PictureCropDialog,
  PictureCropMenu,
  PictureTransparencyGallery,
  formatBytes,
  mergeFx,
  type CropAction,
  type PictureCompressValue,
  type PictureFxValue,
  type PicturePreset,
  type PictureToolsLabels,
} from './PictureTools';
export {
  PICTURE_COMMANDS,
  PictureActionsHub,
  toBase64,
  usePictureTools,
  type PictureActions,
  type PicturePanels,
  type PictureTabLabels,
  type PictureToolsCommand,
  type PictureToolsHost,
  type PictureToolsInfo,
} from './usePictureTools';
export {
  BackgroundRemovalMode,
  MARK_RADIUS,
  graphCutProvider,
  type BackgroundMarkValue,
  type BackgroundPreviewValue,
  type BackgroundPriorValue,
  type BackgroundRemovalLabels,
  type RemovalSpecValue,
  type SegmentationProvider,
} from './BackgroundRemoval';
export {
  EditObjectDialog,
  InsertObjectDialog,
  OBJECT_COMMANDS,
  ObjectActionsHub,
  areaOrigin,
  columnName,
  resizeGrid,
  useObjectTools,
  type ObjectActions,
  type ObjectToolsCommand,
  type ObjectToolsHost,
  type ObjectToolsInfo,
  type ObjectToolsLabels,
  type ObjectToolsResult,
} from './ObjectTools';
export {
  REFLECTION_PRESETS,
  ROTATION_PRESETS,
  SOFT_EDGE_PRESETS,
  ShapeEffectsMenu,
  TEXT_COLORS,
  TEXT_GRADIENTS,
  TextEffectsMenu,
  WARP_PRESETS,
  allEffectIds,
  effectIds,
  rotationThumb,
  effectOpOf,
  type EffectLabel,
  type EffectOp,
  type ReflectionPreset,
  type WarpPreview,
} from './ShapeEffects';
export {
  TASK_PANE_DEFAULT_WIDTH,
  TASK_PANE_MAX_WIDTH,
  TASK_PANE_MIN_WIDTH,
  TaskPaneHost,
  activateTaskPane,
  clampTaskPaneRect,
  dockTaskPane,
  emptyTaskPaneLayout,
  loadTaskPaneLayout,
  parseTaskPaneLayout,
  rememberOpenTaskPanes,
  reopenedTaskPanes,
  useRememberOpenTaskPanes,
  resizeTaskPaneDock,
  saveTaskPaneLayout,
  taskPaneDock,
  taskPaneInsets,
  taskPaneStorageKey,
  useTaskPaneLayout,
  type TaskPaneDef,
  type TaskPaneDock,
  type TaskPaneHostProps,
  type TaskPaneLabels,
  type TaskPaneLayout,
  type TaskPaneLayoutUpdate,
  type TaskPanePlacement,
  type TaskPaneRect,
  type TaskPaneSide,
  type TaskPaneStorage,
} from './TaskPanes';
export {
  Backstage,
  BackstageCommands,
  BackstageFormats,
  backstagePage,
  navTarget,
  type BackstageCommand,
  type BackstageFile,
  type BackstageFormat,
  type BackstageLabels,
  type BackstageProps,
  type BackstageSection,
} from './Backstage';
export {
  BackstageRecent,
  type FolderList,
  type RecentLabels,
  type RecentRow,
} from './BackstageRecent';
export { BackstageMore, BackstageTemplates, type TemplateCard } from './BackstageTemplates';
export { BackstageColumns, BackstageTiles, type BackstageTile } from './BackstageTiles';
export {
  BackstageProperties,
  initials,
  type BackstageField,
  type BackstageFieldGroup,
} from './BackstageProperties';
export {
  loadPinned,
  pinnedKey,
  savePinned,
  togglePinned,
  usePinnedFiles,
  type PinnedFile,
  type SettingStore,
} from './pinnedFiles';

// Window chrome the editors rebuild on every keystroke: re-rendered only when its props change
// in content, so typing does not re-render the ribbon / status bar / title bar
// (docs/perf/RESULTS.md, step 4).
import { Ribbon as RibbonView } from './Ribbon';
import { StatusBar as StatusBarView } from './StatusBar';
import { stableMemo } from './stableMemo';
import { QuickAccessBar as QuickAccessBarView, TitleBar as TitleBarView } from './TitleBar';
export { sameContent, stableMemo } from './stableMemo';
export const Ribbon = stableMemo(RibbonView);
export const StatusBar = stableMemo(StatusBarView);
export const TitleBar = stableMemo(TitleBarView);
export const QuickAccessBar = stableMemo(QuickAccessBarView);
export * from './color';
export { PRESET_SHAPES, SHAPE_GROUPS, shapeIconPath } from './shapeCatalog';
export { darkRecolor, lightRecolor, themeRecolors, type RecolorTint } from './pictureRecolor';
