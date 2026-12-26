/** AutoCorrect in the text of slides: the options kept for BlueDoc, and their dialog. */
import { AutoCorrectDialog, autoCorrectCommand, loadAutoCorrect } from '@blueoffice/editor';
import type { EditResult, SlideCommand } from '@blueoffice/platform';
import { useCallback, type ComponentProps } from 'react';
import type { SlideController } from './controller';

/** Hands the kept options (or the defaults) to the engine. */
export function slideAutoCorrect(): SlideCommand {
  return autoCorrectCommand(loadAutoCorrect()) as SlideCommand;
}

export function SlideAutoCorrectDialog({
  controller,
  onClose,
}: {
  controller: SlideController;
  onClose: () => void;
}) {
  // The dialog sends `autoCorrect` only and reads the options of the answer.
  const run = useCallback<ComponentProps<typeof AutoCorrectDialog>['run']>(
    async (cmd) => {
      const r = await controller.query(cmd as SlideCommand);
      return r?.autocorrect ? ({ autocorrect: r.autocorrect } as EditResult) : null;
    },
    [controller],
  );
  return <AutoCorrectDialog run={run} onClose={onClose} />;
}
