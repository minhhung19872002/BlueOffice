import { useState } from 'react';

/**
 * The ribbon tab of a master view (slide, handout or notes master) comes to the front when the
 * view opens; closing the view from that tab goes back to the tab that was open before.
 */
export function useMasterTabInFront(
  /** Id of the tab of the open master view, null in the other views. */
  master: string | null,
  tab: string,
  setTab: (id: string) => void,
): void {
  const [seen, setSeen] = useState<{ master: string | null; back: string }>({
    master: null,
    back: tab,
  });
  if (seen.master === master) return;
  setSeen({ master, back: seen.master === null ? tab : seen.back });
  if (master !== null) setTab(master);
  else if (tab === seen.master) setTab(seen.back);
}
