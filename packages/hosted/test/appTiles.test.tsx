// @vitest-environment happy-dom
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { LauncherTile } from '@blueoffice/platform';
import { afterEach, describe, expect, it } from 'vitest';
import { AccountChip, type AccountSession } from '../src';

afterEach(cleanup);

const signedIn: AccountSession = {
  user: { id: 'u1', name: 'Trần Thị Bình' },
  onChange: () => () => {},
  signIn: async () => {},
  signOut: async () => {},
};

const TILES: LauncherTile[] = [
  {
    id: 't1',
    name: 'Chấm công',
    url: 'https://hr.acme.test/',
    description: 'Giờ làm',
    iconUrl: 'https://hr.acme.test/i.png',
  },
  { id: 't2', name: 'Wiki', url: 'https://wiki.acme.test/', description: null, iconUrl: null },
];

describe('App launcher tiles (BlueAdmin contract 2.5, P-OFFICE-14)', () => {
  it("lists the organization's tiles as links that open in a new tab", async () => {
    render(<AccountChip auth={signedIn} language="vi-VN" apps={{ load: async () => TILES }} />);
    const open = await screen.findByTestId('apps-open');
    expect(open.textContent).toBe('Ứng dụng');
    expect(open.getAttribute('aria-expanded')).toBe('false');
    fireEvent.click(open);
    expect(open.getAttribute('aria-expanded')).toBe('true');
    const links = screen.getAllByTestId('apps-tile') as HTMLAnchorElement[];
    expect(links.map((a) => [a.textContent, a.href, a.target, a.rel])).toEqual([
      ['Chấm công', 'https://hr.acme.test/', '_blank', 'noopener noreferrer'],
      ['Wiki', 'https://wiki.acme.test/', '_blank', 'noopener noreferrer'],
    ]);
    expect(links[0]?.title).toBe('Giờ làm');
    expect(screen.getByRole('navigation', { name: 'Ứng dụng của tổ chức' })).toBeTruthy();
    // Escape closes the list and gives the focus back to the chip.
    fireEvent.keyDown(document, { key: 'Escape' });
    expect(screen.queryByTestId('apps-list')).toBeNull();
    expect(document.activeElement).toBe(open);
  });

  it('shows nothing when there are no tiles or they cannot be read, and the account chip stays', async () => {
    let fail: () => void = () => {};
    const { unmount } = render(
      <AccountChip
        auth={signedIn}
        language="en-US"
        apps={{
          load: () =>
            new Promise<LauncherTile[]>((_, reject) => {
              fail = () => reject(new Error('down'));
            }),
        }}
      />,
    );
    await act(async () => fail());
    expect(screen.queryByTestId('apps-open')).toBeNull();
    expect(screen.getByTestId('account')).toBeTruthy();
    unmount();

    render(<AccountChip auth={signedIn} language="en-US" apps={{ load: async () => [] }} />);
    await waitFor(() => expect(screen.getByTestId('account')).toBeTruthy());
    expect(screen.queryByTestId('apps-open')).toBeNull();
  });
});
