// @vitest-environment happy-dom
import { createI18n } from '@blueoffice/i18n';
import type { DisplayScreen, Platform } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  MonitorField,
  audienceTarget,
  loadMonitor,
  saveMonitor,
  wantsMonitor,
  type MonitorChoice,
} from '../src/monitor';

afterEach(() => {
  cleanup();
  localStorage.clear();
});

const i18n = createI18n('en-US');
const t = i18n.t.bind(i18n) as (key: string, o?: Record<string, unknown>) => string;

const monitor = (id: string, primary = false) => ({ id, primary }) as DisplayScreen;
const host = (screens: DisplayScreen[], kind = 'desktop') =>
  ({
    kind,
    channel: {},
    displays: {
      capabilities: () => ({ screens: true, presentation: false }),
      screens: () => Promise.resolve(screens),
    },
  }) as unknown as Platform;

const auto: MonitorChoice = { target: { kind: 'window' }, presenter: true };
const two = [monitor('0', true), monitor('1')];

describe('monitor of the show', () => {
  it('automatic: the other monitor with the presenter view here', async () => {
    expect(await audienceTarget(host(two), auto)).toEqual({ kind: 'screen', id: '1' });
  });

  it('one monitor, or a chosen one that is gone: a plain show', async () => {
    expect(await audienceTarget(host([monitor('0', true)]), auto)).toBeNull();
    const gone: MonitorChoice = { target: { kind: 'screen', id: '7' }, presenter: true };
    expect(await audienceTarget(host(two), gone)).toBeNull();
  });

  it('without the presenter view automatic stays in this window', () => {
    expect(wantsMonitor(host(two), { ...auto, presenter: false })).toBe(false);
  });

  it('a browser is not asked for its screens until one is chosen', () => {
    expect(wantsMonitor(host(two, 'web'), auto)).toBe(false);
  });

  it('the choice is kept on this device', () => {
    expect(loadMonitor()).toEqual(auto);
    const mine: MonitorChoice = { target: { kind: 'screen', id: '1' }, presenter: false };
    saveMonitor(mine);
    expect(loadMonitor()).toEqual(mine);
  });

  it('the list offers the monitors', async () => {
    const onChange = vi.fn();
    render(<MonitorField t={t} platform={host(two)} value={auto.target} onChange={onChange} />);
    expect(await screen.findByRole('option', { name: 'Monitor 2' })).toBeTruthy();
    fireEvent.change(screen.getByRole('combobox'), { target: { value: 'screen:1' } });
    expect(onChange).toHaveBeenCalledWith({ kind: 'screen', id: '1' });
  });
});
