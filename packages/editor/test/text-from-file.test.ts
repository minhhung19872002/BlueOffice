import { describe, expect, it } from 'vitest';
import { textFromBytes } from '../src/BlueEditor';

describe('text from file', () => {
  it('reads UTF-8 with or without a BOM and UTF-16 with its BOM', () => {
    const utf8 = new TextEncoder().encode('Xin chào');
    expect(textFromBytes(utf8)).toBe('Xin chào');
    expect(textFromBytes(new Uint8Array([0xef, 0xbb, 0xbf, ...utf8]))).toBe('Xin chào');
    expect(textFromBytes(new Uint8Array([0xff, 0xfe, 0x48, 0x00, 0x69, 0x00]))).toBe('Hi');
    expect(textFromBytes(new Uint8Array([0xfe, 0xff, 0x00, 0x48, 0x00, 0x69]))).toBe('Hi');
  });
});
