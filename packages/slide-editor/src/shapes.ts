/**
 * The shape tools other apps use: Format Shape pane, colours, styles and effects. An entry of
 * its own, so that they do not load the slide editor.
 */
export { chartResets, chartStyleGroups } from './chartFormat';
export { FormatShapePane } from './format/FormatShapePane';
export { ShapeColorMenu, type PaletteLoader } from './format/ShapeColorMenu';
export { registerEquationCommands, slideEquationTab } from './equations';
export { focusMath, MathEditor } from './mathEditor';
export { warpPreviewLoader } from './shapeEffects';
export {
  QUICK_COLUMNS,
  QUICK_ROWS,
  WORD_ART,
  WordArtPanel,
  WordArtTile,
  shapeStyleGroups,
  useGallery,
  type GalleryLoader,
} from './styleTools';
