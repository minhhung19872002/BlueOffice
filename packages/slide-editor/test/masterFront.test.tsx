// @vitest-environment happy-dom
import { Ribbon } from '@blueoffice/ui';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, describe, expect, it } from 'vitest';
import { useMasterTabInFront } from '../src/masterFront';

afterEach(cleanup);

const plain = ['home', 'view'].map((id) => ({ id, label: id, groups: [] }));

function Editor({ master }: { master: string | null }) {
  const [tab, setTab] = useState('home');
  useMasterTabInFront(master, tab, setTab);
  return (
    <Ribbon
      tabs={[...(master ? [{ id: master, label: master, groups: [] }] : []), ...plain]}
      value={tab}
      onValueChange={setTab}
    />
  );
}

const inFront = () => screen.getByRole('tab', { selected: true }).textContent;
const pick = (name: string) =>
  fireEvent.mouseDown(screen.getByRole('tab', { name }), { button: 0 });

describe('the tab of a master view', () => {
  it.each(['slideMaster', 'pageMaster'])('%s comes to the front and goes back', (master) => {
    const { rerender } = render(<Editor master={null} />);
    pick('view');
    expect(inFront()).toBe('view');
    rerender(<Editor master={master} />);
    expect(inFront()).toBe(master);
    rerender(<Editor master={null} />);
    expect(inFront()).toBe('view');
  });

  it('leaves the tab picked in the master view, and comes to the front again the next time', () => {
    const { rerender } = render(<Editor master={null} />);
    pick('view');
    rerender(<Editor master="slideMaster" />);
    pick('home');
    rerender(<Editor master="slideMaster" />);
    expect(inFront()).toBe('home');
    rerender(<Editor master={null} />);
    expect(inFront()).toBe('home');
    rerender(<Editor master="slideMaster" />);
    expect(inFront()).toBe('slideMaster');
  });
});
