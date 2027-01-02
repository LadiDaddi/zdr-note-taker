import { describe, expect, test } from 'bun:test';
import type { Item } from '../../src/lib/items';
import { branch, outlineRows, outlineText, projectTree, roomFor } from '../../src/lib/projects';

const p = (id: number, name: string, parent_id: number | null, meetings = 0) => ({ id, name, parent_id, meetings });
const tree = projectTree([p(1, 'Alpha', null, 1), p(2, 'North', 1), p(3, 'Garden', null), p(4, 'South', 1, 2), p(5, 'Meetings', 2, 3)]);
const item = (id: string, meeting_id: string, project_id: number, parent_id: string | null = null) =>
  ({ id, meeting_id, project_id, parent_id, kind: 'action', text: `Do ${id}`, status: 'accepted', owner: null, due: null }) as Item;

describe('projects', () => {
  test('each project is followed by what is inside it, numbered and counted', () => {
    expect(tree.map((t) => `${t.code} ${t.path} ${t.total}`)).toEqual([
      '1 Alpha 6', '1.1 Alpha > North 3', '1.1.1 Alpha > North > Meetings 3', '1.2 Alpha > South 2', '2 Garden 0',
    ]);
  });

  test('a branch never includes a neighbour', () => {
    expect([...branch(tree, 2)]).toEqual([2, 5]);
    expect([...branch(tree, 1)]).toEqual([1, 2, 5, 4]);
    expect(branch(tree, 99).size).toBe(0);
  });

  test('nothing moves into itself or below level 4', () => {
    const [alpha, north, meetings, south, garden] = tree;
    expect([roomFor(tree, alpha, garden), roomFor(tree, alpha, south), roomFor(tree, alpha, alpha)]).toEqual([true, false, false]);
    expect([roomFor(tree, garden, meetings), roomFor(tree, north, south), roomFor(tree, north, meetings)]).toEqual([true, true, false]);
    const deep = projectTree([p(1, 'A', null), p(2, 'B', 1), p(3, 'C', 2), p(4, 'D', 3), p(5, 'E', null)]);
    expect([roomFor(deep, deep[4], deep[3]), roomFor(deep, deep[0], deep[4])]).toEqual([false, false]);
  });

  test('a missing parent does not hide a project', () => {
    expect(projectTree([p(7, 'Lost', 99)])[0].code).toBe('1');
  });

  test('the outline numbers sub-items, meetings, items and their parts', () => {
    const at = '2026-12-12T15:00:00Z';
    const text = outlineText(outlineRows(tree, {
      meetings: [{ id: 'all', title: 'Overview', created_at: at, project_id: 1 }, { id: 'm', title: 'Kickoff', created_at: at, project_id: 5 }],
      items: [item('a', 'm', 5), item('a1', 'm', 5, 'a'), item('a2', 'm', 5, 'a'), item('b', 'm', 5), item('sent', 'm', 3)],
    }));
    expect(text.split('\n').map((l) => l.replace(/, Dec 12.*/, ''))).toEqual([
      '1 Alpha', '  1.1 North', '    1.1.1 Meetings', '      1.1.1.1 Kickoff',
      '        1.1.1.1.1 Action: Do a', '          1.1.1.1.1.1 Action: Do a1', '          1.1.1.1.1.2 Action: Do a2',
      '        1.1.1.1.2 Action: Do b', '  1.2 South', '  1.3 Overview', '2 Garden', '  2.1 Action: Do sent',
    ]);
  });
});
