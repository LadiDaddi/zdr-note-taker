import { describe, expect, test } from 'bun:test';
import { accepting, carriedLabel, clock, dueLabel, Item, meetingLink, references } from '../../src/lib/items';

const item = (fields: Partial<Item>) => ({ status: 'suggested', meeting_date: '2026-12-12T15:00:00Z', ...fields }) as Item;

describe('items', () => {
  test('fixing a suggestion accepts it, and fixing a finished item does not reopen it', () => {
    expect(accepting(item({}), { kind: 'risk' })).toEqual({ status: 'accepted', kind: 'risk' });
    expect(accepting(item({ status: 'done' }), { kind: 'risk' })).toEqual({ kind: 'risk' });
  });

  test('due dates are local days', () => {
    const today = new Date(2026, 11, 30, 23, 30);
    expect(dueLabel('2026-12-30', today)).toEqual({ text: 'Due today', late: true });
    expect(dueLabel('2026-12-31', today).text).toBe('Due tomorrow');
    expect(dueLabel('2026-12-29', today).late).toBe(true);
    expect(dueLabel('2027-01-05', today).late).toBe(false);
  });

  test('carried items name their day, or how many meetings', () => {
    const one = carriedLabel([item({}), item({}), item({})]);
    expect(one).toStartWith('3 still open from ');
    expect(one).toContain('12');
    expect(carriedLabel([item({}), item({ meeting_date: '2026-12-19T15:00:00Z' })])).toBe('2 still open from 2 earlier meetings');
  });

  test('times and passage numbers in an answer become references', () => {
    expect(references('Acme [03:20], agreed [1, 2]. [sic]')).toEqual([
      { text: 'Acme ' }, { time: 200 }, { text: ', agreed ' }, { passage: 1 }, { passage: 2 }, { text: '. [sic]' },
    ]);
    expect(references('Late [125:07]')).toEqual([{ text: 'Late ' }, { time: 7507 }]);
    expect(clock(7507.9)).toBe('125:07');
  });

  test('links open a meeting at a line', () => {
    expect(meetingLink('meeting-1', 'line 2')).toBe('/meeting-details?id=meeting-1&line=line%202');
    expect(meetingLink('meeting-1')).toBe('/meeting-details?id=meeting-1');
  });
});
