/**
 * Shape effects and WordArt in BlueSlide (CORE-SHAPE-002): the menus of the Shape Format tab, and
 * every ready-made effect as a registry command (`shapeEffects` of the engine).
 */
import type { CommandRegistry } from '@blueoffice/editor';
import type { SlideCommand } from '@blueoffice/platform';
import {
  WARP_PRESETS,
  allEffectIds,
  effectOpOf,
  type RibbonItem,
  type WarpPreview,
} from '@blueoffice/ui';
import { EffectsMenu } from './fxMenus';
import { kit, type RibbonContext } from './ribbonTabs';
import type { ShapeToolState } from './shapeFormat';

/** Effects apply to every selected shape. */
const anyShape = (s: ShapeToolState) => !!s.isShape || !!s.mergeable;

/** Register the effect gallery commands; returns the unregister function. */
export function registerShapeEffects<S extends ShapeToolState>(
  reg: CommandRegistry<S>,
  run: (cmd: SlideCommand) => void,
): () => void {
  const off = allEffectIds(WARP_PRESETS).map((id) =>
    reg.register({
      id,
      isEnabled: anyShape,
      run: () => {
        const op = effectOpOf(id);
        if (op) run({ cmd: 'shapeEffects', op });
      },
    }),
  );
  return () => off.forEach((f) => f());
}

/** Warp thumbnails from the engine (`warpPreviews`). */
export function warpPreviewLoader(
  run: (cmd: SlideCommand) => Promise<{ warpPreviews?: WarpPreview[] } | null>,
): () => Promise<WarpPreview[] | null> {
  let cached: Promise<WarpPreview[] | null> | null = null;
  return () => {
    cached ??= run({ cmd: 'shapeEffects', op: { kind: 'warpPreviews' } }).then(
      (r) => r?.warpPreviews ?? null,
    );
    return cached;
  };
}

/** Shape Effects and Text Effects of the Shape Format tab. */
export function effectItems(
  c: RibbonContext,
  loadWarps: () => Promise<WarpPreview[] | null>,
): [shape: RibbonItem, text: RibbonItem] {
  const { t, state } = c;
  const { drop } = kit(c);
  const small = { size: 'small' as const, labelled: true };
  return [
    drop('shape.effects', t('slideRibbon.shapeEffects'), 'slide.effects', [], {
      ...small,
      enabled: anyShape(state),
      menuContent: (close) => <EffectsMenu c={c} of="shape" close={close} />,
    }),
    drop('text.effects', t('shapeEffects.textEffects'), 'format.textEffects', [], {
      ...small,
      enabled: state.hasText,
      menuContent: (close) => <EffectsMenu c={c} of="text" close={close} loadWarps={loadWarps} />,
    }),
  ];
}
