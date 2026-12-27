import type { SlideShowSetup } from '@blueoffice/platform';
import type { RibbonTab } from '@blueoffice/ui';
import type { ReactNode } from 'react';
import { recordMenu } from './recordHelpTabs';

type Item = (
  id: string,
  label: string,
  icon: ReactNode,
  size?: 'large' | 'small',
  checked?: boolean,
) => RibbonTab['groups'][number]['items'][number];

/**
 * The Slide Show tab (SLIDE-SHOW-001): starting the show, custom shows, setup,
 * rehearsal and the audience screen. Commands are registered by the editor
 * (`show.*`).
 */
export function slideShowTab(
  t: (key: string, o?: Record<string, unknown>) => string,
  item: Item,
  setup: Pick<SlideShowSetup, 'useTimings' | 'narration' | 'mediaControls'>,
  captions = false,
  monitors?: { field: ReactNode; presenter: boolean },
): RibbonTab {
  const check = (id: string, label: string, on: boolean) => ({
    ...item(id, label, null, 'small', on),
    labelled: true,
    checkbox: true,
  });
  return {
    id: 'slideShow',
    label: t('showTools.tab'),
    groups: [
      {
        id: 'showStart',
        label: t('showTools.groupStart'),
        items: [
          item('show.fromStart', t('showTools.fromStart'), null),
          item('show.fromCurrent', t('showTools.fromCurrent'), null),
          {
            ...item('show.customShows', t('showTools.customShows'), null),
            menu: [
              item('show.customShows', t('showTools.customShows'), null),
              item('show.linkCustom', t('showTools.linkShape'), null),
            ],
          },
        ],
      },
      {
        id: 'showSetup',
        label: t('showTools.groupSetup'),
        items: [
          item('show.setup', t('showTools.setup'), null),
          item('slide.hide', t('slideEditor.hideSlide'), null),
          item('show.rehearse', t('showTools.rehearse'), null),
          recordMenu(t, item),
          check('show.playNarration', t('showRecord.playNarration'), setup.narration),
          check('show.useTimings', t('showTools.useTimings'), setup.useTimings),
          check('show.mediaControls', t('slideMenus.mediaControls'), setup.mediaControls !== false),
        ],
      },
      {
        id: 'showScreens',
        label: t('showTools.groupScreens'),
        items: [
          ...(monitors
            ? [
                {
                  id: 'show.monitor',
                  label: t('slideMonitor.monitor'),
                  size: 'small' as const,
                  onSelect: () => undefined,
                  render: monitors.field,
                },
              ]
            : []),
          check('show.usePresenter', t('slideMonitor.usePresenter'), !!monitors?.presenter),
          {
            ...item('show.audience', t('showTools.audience'), null, 'small'),
            labelled: true,
            menu: [
              item('show.audience', t('showTools.audience'), null),
              item('show.presenter', t('showTools.presenter'), null),
            ],
          },
        ],
      },
      {
        // Phone remote, online presentation, live subtitles (SLIDE-REMOTE-001).
        id: 'showRemote',
        label: t('remoteShow.groupRemote'),
        items: [
          item('show.remote', t('remoteShow.remoteControl'), null),
          item('show.online', t('remoteShow.online'), null),
          {
            ...item('show.captions', t('remoteShow.captionsToggle'), null, 'large', captions),
            menu: [
              item('show.captions', t('remoteShow.captionsToggle'), null, 'large', captions),
              item('show.captionSettings', t('remoteShow.captionSettings'), null),
            ],
          },
        ],
      },
    ],
  };
}
