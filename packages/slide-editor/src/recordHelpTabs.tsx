import { TrainingPane, type BackstageCommandAccess } from '@blueoffice/editor';
import type { RibbonGroup, RibbonItem, RibbonTab } from '@blueoffice/ui';
import { Flyout } from './flyout';
import { screenshotMenu, stacked, type CommandItem, type RibbonContext } from './ribbonTabs';

/** What this host can do beyond every platform's commands. */
export interface HostTools {
  /** Pictures of windows and screens (`ShellIntegration.captureScreen`). */
  capture: boolean;
  /** Videos of them (`ShellIntegration.recordScreen`). */
  record: boolean;
  /** Sounds from a microphone (`Platform.media`). */
  microphone?: boolean;
  /** Updates of the desktop app. */
  updates: boolean;
}

/** Record ▾: the show from here or from the start, and what to clear (SLIDE-REC-001). */
export function recordMenu(t: RibbonContext['t'], item: CommandItem): RibbonItem {
  const start = [
    item('show.recordFromCurrent', t('showRecord.recordFromCurrent'), null),
    item('show.recordFromStart', t('showRecord.recordFromStart'), null),
    item('show.recordSlide', t('showRecord.recordSlide'), null),
  ];
  const clear = [
    item('show.clearTimingCurrent', t('showRecord.clearTimingCurrent'), null),
    item('show.clearTimingAll', t('showRecord.clearTimingAll'), null),
    item('show.clearRecordingCurrent', t('showRecord.clearRecordingCurrent'), null),
    item('show.clearRecordingAll', t('showRecord.clearRecordingAll'), null),
  ];
  const rows = (items: RibbonItem[], close: () => void) =>
    items.map((i) => ({
      id: i.id,
      label: i.label,
      enabled: i.enabled,
      onSelect: () => {
        close();
        i.onSelect();
      },
    }));
  return {
    ...item('show.recordFromCurrent', t('showRecord.groupRecord'), null),
    tooltip: t('showRecord.recordFromCurrent'),
    menu: [...start, ...clear],
    menuContent: (close) => (
      <Flyout
        label={t('showRecord.groupRecord')}
        entries={[
          ...rows(start, close),
          'line',
          {
            id: 'clear',
            label: t('slideMenus.clear'),
            content: () => <Flyout label={t('slideMenus.clear')} entries={rows(clear, close)} />,
          },
        ]}
      />
    ),
  };
}

/** The Record tab: recording the show, the screen and clips, and saving the result. */
export function recordTab(c: RibbonContext, host: HostTools): RibbonTab {
  const { t, item } = c;
  const groups: RibbonGroup[] = [
    { id: 'record', label: t('showRecord.groupRecord'), items: [recordMenu(t, item)] },
  ];
  if (host.capture)
    groups.push({
      id: 'recordContent',
      label: t('recordTab.content'),
      items: [screenshotMenu(c, 'large')],
    });
  groups.push(
    {
      id: 'recordMedia',
      label: t('recordTab.media'),
      items: [
        ...(host.record ? [item('insert.screenRecording', t('recordTab.screen'), null)] : []),
        item('insert.video', t('recordTab.video'), null),
        item('insert.audio', t('recordTab.audio'), null),
      ],
    },
    {
      id: 'recordSave',
      label: t('recordTab.save'),
      items: [
        item('file.saveAsShow', t('recordTab.saveShow'), null),
        item('file.exportVideo', t('recordTab.exportVideo'), null),
      ],
    },
  );
  return stacked({ id: 'record', label: t('recordTab.tab'), groups });
}

/** The Help tab: finding a command, shortcuts, lessons, updates. */
export function helpTab(c: RibbonContext, host: HostTools): RibbonTab {
  const { t, item } = c;
  return stacked({
    id: 'help',
    label: t('ribbon.tabs.help'),
    groups: [
      {
        id: 'help',
        label: t('ribbon.tabs.help'),
        items: [
          item('help.search', t('commands.help.search'), null),
          item('options.shortcuts', t('commands.help.shortcuts'), null),
          item('help.training', t('commands.help.training'), null),
          ...(host.updates ? [item('file.checkUpdates', t('commands.help.whatsNew'), null)] : []),
        ],
      },
    ],
  });
}

/** Lessons of Help › Show Training: each step runs the command it describes. */
export const SLIDE_LESSONS: Record<string, readonly string[]> = {
  slides: ['slide.new', 'slide.reset', 'view.sorter', 'design.slideSize'],
  objects: ['insert.picture', 'insert.chart', 'insert.smartart', 'design.ideas'],
  motion: ['transition.fade', 'anim.in.fade', 'anim.preview'],
  present: ['show.setup', 'show.rehearse', 'show.recordFromCurrent', 'show.fromStart'],
};

export const SlideTraining = ({ commands }: { commands: BackstageCommandAccess }) => (
  <TrainingPane commands={commands} lessons={SLIDE_LESSONS} />
);
