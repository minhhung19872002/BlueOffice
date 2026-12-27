/** Crop ▾ and Change Picture ▾ of the Picture Format tab. */
import type { CommandRegistry } from '@blueoffice/editor';
import type { PictureCommand } from '@blueoffice/platform';
import { Icon } from '@blueoffice/ui';
import type { ReactNode } from 'react';
import { Flyout, type FlyoutEntry, type FlyoutRow } from './flyout';
import type { RibbonContext } from './ribbonTabs';
import { ShapeLibrary } from './shapeLibrary';

/** Width to height, by the way the picture lies. */
const RATIOS = [
  ['square', ['1:1']],
  ['portrait', ['2:3', '3:4', '3:5', '4:5']],
  ['landscape', ['3:2', '4:3', '5:3', '5:4', '16:9', '16:10']],
] as const;

export function CropMenu({
  c,
  send,
  close,
}: {
  c: RibbonContext;
  send: (cmd: PictureCommand) => void;
  close: () => void;
}) {
  const { t, exec } = c;
  const command = (id: string) => ({
    id,
    onSelect: () => {
      close();
      exec(id);
    },
  });
  const ratios = (): FlyoutEntry[] =>
    RATIOS.flatMap(([kind, list]) => [
      { heading: t(`slideMenus.${kind}`) },
      ...list.map((ratio) => ({
        id: `ratio-${ratio.replace(':', 'x')}`,
        label: ratio,
        onSelect: () => {
          close();
          send({ cmd: 'pictureCropAspect', ratio });
        },
      })),
    ]);
  return (
    <Flyout
      label={t('pictureTools.crop')}
      entries={[
        {
          ...command('picture.cropOnSlide'),
          label: t('pictureTools.crop'),
          icon: <Icon name="doc.crop" size={16} />,
        },
        {
          id: 'cropShape',
          label: t('slideMenus.cropToShape'),
          icon: <Icon name="insert.shapes" size={16} />,
          content: () => (
            <ShapeLibrary
              t={t}
              label={t('slideMenus.cropToShape')}
              change
              exec={(id) =>
                send({ cmd: 'pictureCropShape', preset: id.slice('shape.change.'.length) })
              }
              close={close}
            />
          ),
        },
        {
          id: 'cropRatio',
          label: t('slideMenus.aspectRatio'),
          content: () => <Flyout label={t('slideMenus.aspectRatio')} entries={ratios()} />,
        },
        'line',
        { ...command('picture.fill'), label: t('slideMenus.cropFill') },
        { ...command('picture.fit'), label: t('slideMenus.cropFit') },
        'line',
        { ...command('picture.customCrop'), label: t('pictureTools.customCrop') },
      ]}
    />
  );
}

/** A gallery of the Adjust group with the commands under it. */
export function PictureMenu({
  c,
  close,
  rows,
  children,
}: {
  c: RibbonContext;
  close: () => void;
  /** Commands, and what opens beside the menu. */
  rows: Pick<FlyoutRow, 'id' | 'label' | 'icon' | 'content'>[];
  children: ReactNode;
}) {
  return (
    <>
      {children}
      <Flyout
        label={rows[rows.length - 1]?.label ?? ''}
        entries={[
          'line',
          ...rows.map((r) => ({
            ...r,
            ...(r.content
              ? {}
              : {
                  onSelect: () => {
                    close();
                    c.exec(r.id);
                  },
                }),
          })),
        ]}
      />
    </>
  );
}

export interface PictureMenuHost {
  /** Starts cropping the selected picture on the slide, or ends it. */
  crop: () => void;
  icon: () => void;
  /** The next press takes a colour of the picture away. */
  transparent: () => void;
  /** The picture of the clipboard (base64). */
  clipboard: () => Promise<string | null>;
  send: (cmd: PictureCommand) => unknown;
}

/** The commands of the two menus the other editors do not have. */
export function registerPictureMenus<S extends { isPicture?: boolean }>(
  reg: CommandRegistry<S>,
  host: () => PictureMenuHost,
): () => void {
  const isEnabled = (s: S) => !!s.isPicture;
  const off = [
    reg.register({ id: 'picture.cropOnSlide', isEnabled, run: () => host().crop() }),
    reg.register({
      id: 'picture.transparentColor',
      isEnabled,
      run: () => host().transparent(),
    }),
    reg.register({ id: 'picture.changeIcon', isEnabled, run: () => host().icon() }),
    reg.register({
      id: 'picture.changeClipboard',
      isEnabled,
      run: async () => {
        const data = await host().clipboard();
        if (data) await host().send({ cmd: 'pictureChange', data });
      },
    }),
  ];
  return () => off.forEach((f) => f());
}
