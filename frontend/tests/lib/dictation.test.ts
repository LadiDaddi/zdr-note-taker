import { describe, expect, test } from 'bun:test';
import { existsSync, readdirSync } from 'node:fs';
import { byDay, matches, noteTitle } from '../../src/lib/dictation';

describe('dictation', () => {
  test('groups by day, newest first', () => {
    const at = (day: number, hour: number) => new Date(2027, 0, day, hour).toISOString();
    const entry = (id: number, time: string) => ({ id, at: time, text: '' });
    const days = byDay([entry(4, at(2, 9)), entry(3, at(2, 1)), entry(2, at(1, 23)), entry(1, new Date(2026, 11, 30).toISOString())], new Date(2027, 0, 2, 12));
    expect(days.map((d) => d.entries.map((e) => e.id))).toEqual([[4, 3], [2], [1]]);
    expect(days.slice(0, 2).map((d) => d.day)).toEqual(['Today', 'Yesterday']);
  });
  test('searches for every word and titles a note by its first line', () => {
    expect(matches('Call the Roof company', 'roof call')).toBe(true);
    expect(matches('Call the roof company', 'roof window')).toBe(false);
    expect(matches('anything', '')).toBe(true);
    expect([noteTitle('\n # Plan \nmore'), noteTitle(' \n')]).toEqual(['Plan', 'Empty note']);
  });
});

test('no page has the name of a file in public, which it would overwrite', () => {
  const root = `${import.meta.dir}/../..`;
  for (const file of readdirSync(`${root}/public`)) {
    if (file.endsWith('.html')) expect(existsSync(`${root}/src/app/${file.slice(0, -5)}`)).toBe(false);
  }
});
