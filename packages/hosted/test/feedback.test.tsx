// @vitest-environment happy-dom
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { sendFeedback, type AuthSession, type FeedbackBody } from '@blueoffice/platform';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { AccountChip, type AccountSession } from '../src';

afterEach(cleanup);

const signedIn: AccountSession = {
  user: { id: 'u1', name: 'Trần Thị Bình' },
  onChange: () => () => {},
  signIn: async () => {},
  signOut: async () => {},
};

describe('Feedback (BlueAdmin contract 11.1)', () => {
  it('is offered only to a signed-in person and sends kind, rating, text and consent', async () => {
    const send = vi.fn(async (_: FeedbackBody) => {});
    const target = { area: 'sheet' as const, platform: 'web' as const, appVersion: '0.6.0', send };
    const { unmount } = render(
      <AccountChip auth={{ ...signedIn, user: null }} language="vi-VN" feedback={target} />,
    );
    expect(screen.queryByTestId('feedback-open')).toBeNull();
    unmount();

    render(<AccountChip auth={signedIn} language="vi-VN" feedback={target} />);
    fireEvent.click(screen.getByTestId('feedback-open'));
    const sendButton = screen.getByTestId('feedback-send') as HTMLButtonElement;
    expect(sendButton.disabled).toBe(true); // no text yet
    fireEvent.click(screen.getByTestId('feedback-kind-SUGGESTION'));
    fireEvent.change(screen.getByTestId('feedback-rating'), { target: { value: '4' } });
    fireEvent.change(screen.getByTestId('feedback-text'), {
      target: { value: '  Thêm mẫu biểu đồ  ' },
    });
    fireEvent.click(screen.getByTestId('feedback-contact'));
    fireEvent.click(screen.getByTestId('feedback-send'));
    await waitFor(() => expect(screen.getByTestId('feedback-sent')).toBeTruthy());
    expect(send).toHaveBeenCalledWith({
      kind: 'SUGGESTION',
      rating: 4,
      text: 'Thêm mẫu biểu đồ',
      area: 'sheet',
      platform: 'web',
      appVersion: '0.6.0',
      contactAllowed: true,
    });
    expect(screen.queryByTestId('feedback-dialog')).toBeNull();
  });

  it('keeps the dialog open with the error when sending fails', async () => {
    const send = vi.fn(async () => {
      throw new Error('feedback 500');
    });
    render(
      <AccountChip
        auth={signedIn}
        language="en-US"
        feedback={{ area: 'doc', platform: 'desktop', send }}
      />,
    );
    fireEvent.click(screen.getByTestId('feedback-open'));
    fireEvent.change(screen.getByTestId('feedback-text'), { target: { value: 'Crash on save' } });
    fireEvent.click(screen.getByTestId('feedback-send'));
    await waitFor(() =>
      expect(screen.getByTestId('feedback-error').textContent).toBe(
        'Could not send the feedback: feedback 500',
      ),
    );
    expect(screen.getByTestId('feedback-dialog')).toBeTruthy();
    expect(screen.queryByTestId('feedback-sent')).toBeNull();
  });

  it('posts to /api/feedback with the bearer token, or with the BFF cookie and its header', async () => {
    const body: FeedbackBody = {
      kind: 'PROBLEM',
      rating: null,
      text: 'x',
      area: 'doc',
      platform: 'web',
      contactAllowed: false,
    };
    const fetchImpl = vi.fn(
      async (_u: string, _i?: RequestInit) => new Response(null, { status: 201 }),
    );
    const bearer: AuthSession = {
      user: { id: 'u', name: 'n' },
      getAccessToken: async () => 'tok',
      signIn: async () => {},
      signOut: async () => {},
    };
    await sendFeedback('https://office.example', bearer, body, fetchImpl);
    const [url, init] = fetchImpl.mock.calls[0]!;
    expect(url).toBe('https://office.example/api/feedback');
    expect(init?.method).toBe('POST');
    expect(init?.credentials).toBe('omit');
    expect((init?.headers as Record<string, string>).Authorization).toBe('Bearer tok');
    expect(JSON.parse(String(init?.body))).toEqual(body);

    const bff: AuthSession = {
      ...bearer,
      getAccessToken: async () => null,
      requestHeaders: async () => ({ 'X-CSRF': '1' }),
    };
    await sendFeedback('', bff, body, fetchImpl);
    const [, init2] = fetchImpl.mock.calls[1]!;
    expect(init2?.credentials).toBe('include');
    expect((init2?.headers as Record<string, string>)['X-CSRF']).toBe('1');

    const refused = vi.fn(async () => new Response(null, { status: 400 }));
    await expect(sendFeedback('', bearer, body, refused)).rejects.toThrow('feedback 400');
  });
});
