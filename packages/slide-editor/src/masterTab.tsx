/**
 * The "Slide Master" tab, its groups in the order of desktop presentation programs, and the box
 * that brings the placeholders of a master back.
 */
import { useTranslation } from '@blueoffice/i18n';
import {
  SLIDE_PLACEHOLDER_KINDS,
  type SlideCommand,
  type SlideMasterElements,
} from '@blueoffice/platform';
import { Dialog, type RibbonTab } from '@blueoffice/ui';
import { useState } from 'react';
import { ShapeColorMenu } from './format/ShapeColorMenu';
import type { MasterState } from './masterView';
import styles from './masterView.module.css';
import { kit, type RibbonContext } from './ribbonTabs';

/** What the theme and background groups take over from the Design tab ({@link tabsOfMaster}). */
export function masterTab(c: RibbonContext, state: MasterState): RibbonTab {
  const { t, item } = c;
  const { named, drop, check } = kit(c);
  const tm = (key: string) => t(`slideEditor.master.${key}`);
  const large = (id: string, key: string, iconName: string) => ({
    ...item(id, tm(key), null),
    iconName,
  });
  const toggle = (base: string, on: boolean | undefined, label: string) =>
    check(`${base}.${on ? 'off' : 'on'}`, label, !!on);
  const placeholders = SLIDE_PLACEHOLDER_KINDS.map((k) => ({
    ...item(`master.placeholder.${k}`, tm(`phShort.${k}`), null),
    iconName: `slide.ph.${k}`,
  }));
  const reset = item('design.resetBackground', t('slideEditor.design.resetBackground'), null);
  const format = item('design.formatBackground', t('slideFormat.formatBackgroundMenu'), null);
  return {
    id: 'slideMaster',
    label: tm('tab'),
    groups: [
      {
        id: 'masterEdit',
        label: tm('groupEdit'),
        items: [
          large('master.insertMaster', 'insertMaster', 'slide.newMaster'),
          {
            ...large('master.insertLayout', 'insertLayout', 'slide.newLayout'),
            menu: [
              item('master.insertLayout', tm('insertLayout'), null),
              item('master.duplicateLayout', tm('duplicateLayout'), null),
            ],
          },
          named('master.delete', tm('delete'), { iconName: 'slide.masterDelete' }),
          named('master.rename', tm('rename'), { iconName: 'slide.masterRename' }),
          {
            ...named(`master.preserve.${state.preserved ? 'off' : 'on'}`, tm('preserve'), {
              iconName: 'slide.masterPreserve',
            }),
            checked: !!state.preserved,
          },
        ],
      },
      {
        id: 'masterLayout',
        label: tm('groupLayout'),
        items: [
          large('master.elements', 'layoutBox', 'slide.layout'),
          drop(
            'master.placeholderMenu',
            tm('insertPlaceholder'),
            'slide.ph.content',
            placeholders,
            { enabled: placeholders.some((p) => p.enabled) },
          ),
          toggle('master.title', state.layoutTitle, tm('title')),
          toggle('master.footers', state.layoutFooters, tm('footers')),
        ],
      },
      {
        id: 'masterBackground',
        label: t('slideEditor.design.groupBackground'),
        launcher: {
          id: 'design.formatBackground',
          label: t('slideFormat.formatBackground'),
          onSelect: () => c.exec('design.formatBackground'),
        },
        items: [
          drop(
            'master.backgroundMenu',
            t('slideRibbon.background'),
            'slide.background',
            [reset, format],
            {
              size: 'small',
              labelled: true,
              enabled: reset.enabled,
              menuContent: (close) => (
                <ShapeColorMenu
                  load={c.palette ?? (() => Promise.resolve(null))}
                  none={reset.label}
                  onPick={(color) => {
                    close();
                    if (color) c.run({ cmd: 'setBackgroundPaint', fill: { kind: 'solid', color } });
                    else reset.onSelect();
                  }}
                >
                  <button
                    type="button"
                    className={styles.menuRow}
                    data-command={format.id}
                    onClick={() => {
                      close();
                      format.onSelect();
                    }}
                  >
                    {format.label}
                  </button>
                </ShapeColorMenu>
              ),
            },
          ),
          toggle('design.hideGraphics', state.hideGraphics, t('slideEditor.design.hideGraphics')),
        ],
      },
      {
        id: 'masterSize',
        label: t('slideEditor.design.size'),
        items: [item('design.slideSize', t('slideEditor.design.slideSize'), null)],
      },
      {
        id: 'masterClose',
        label: tm('groupClose'),
        items: [large('master.close', 'close', 'slide.masterClose')],
      },
    ],
  };
}

const ELEMENTS = ['title', 'body', 'date', 'number', 'footer'] as const;

/**
 * Master Layout: a placeholder that was deleted from the master comes back; one that is there
 * stays (it is deleted on the slide).
 */
export function MasterLayoutDialog({
  has,
  onClose,
  onApply,
}: {
  has: SlideMasterElements;
  onClose: () => void;
  onApply: (cmd: SlideCommand) => void;
}) {
  const { t } = useTranslation();
  const [want, setWant] = useState(has);
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('slideEditor.master.layoutBox')}
      testId="master-layout-dialog"
      footer={
        <>
          <button type="button" onClick={onClose}>
            {t('slideEditor.cancel')}
          </button>
          <button
            type="button"
            data-testid="master-layout-ok"
            onClick={() => {
              onApply({ cmd: 'masterElements', ...want });
              onClose();
            }}
          >
            {t('slideEditor.master.ok')}
          </button>
        </>
      }
    >
      <fieldset className={styles.form}>
        <legend>{t('slideEditor.master.placeholders')}</legend>
        {ELEMENTS.map((k) => (
          <label key={k} className={styles.row}>
            <input
              type="checkbox"
              data-testid={`master-element-${k}`}
              checked={want[k]}
              disabled={has[k]}
              onChange={(e) => setWant({ ...want, [k]: e.target.checked })}
            />
            {t(`slideEditor.master.element.${k}`)}
          </label>
        ))}
      </fieldset>
    </Dialog>
  );
}
