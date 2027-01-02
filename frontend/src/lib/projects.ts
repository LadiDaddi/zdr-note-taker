import { Item, kindOf, shortDate } from '@/lib/items';

export interface StoredProject { id: number; name: string; parent_id: number | null; meetings: number }

/** A project with its place in the tree. */
export interface Project extends StoredProject {
  /** 0 for a main project. */
  depth: number;
  /** Outline number, such as "1.2". */
  code: string;
  /** "Project > Sub-item" */
  path: string;
  /** Meetings in it and in everything below it. */
  total: number;
}

/** Every project directly followed by the ones inside it. */
export function projectTree(stored: StoredProject[]): Project[] {
  const known = new Set(stored.map((p) => p.id));
  const under = (parent: Project | null): Project[] =>
    stored
      .filter((p) => (p.parent_id !== null && known.has(p.parent_id) ? p.parent_id : null) === (parent?.id ?? null))
      .flatMap((p, i) => {
        const here: Project = {
          ...p,
          depth: parent ? parent.depth + 1 : 0,
          code: parent ? `${parent.code}.${i + 1}` : String(i + 1),
          path: parent ? `${parent.path} > ${p.name}` : p.name,
          total: 0,
        };
        const below = under(here);
        here.total = below.reduce((sum, b) => sum + b.meetings, p.meetings);
        return [here, ...below];
      });
  return under(null);
}

/** A project and everything below it. */
export function branch(projects: Project[], id: number): Set<number> {
  const at = projects.findIndex((p) => p.id === id);
  if (at < 0) return new Set();
  let end = at + 1;
  while (end < projects.length && projects[end].depth > projects[at].depth) end += 1;
  return new Set(projects.slice(at, end).map((p) => p.id));
}

/** A project, a sub-item, a sub-sub-item and one more. The backend refuses anything deeper. */
export const LEVELS = 4;

/** Whether a project, with everything in it, fits inside another one. */
export function roomFor(projects: Project[], moving: Project, to: Project): boolean {
  const inside = branch(projects, moving.id);
  const height = Math.max(...projects.filter((p) => inside.has(p.id)).map((p) => p.depth - moving.depth));
  return !inside.has(to.id) && to.depth + 1 + height < LEVELS;
}

/** Indented name for a drop-down list. Ordinary spaces would be dropped there. */
export const optionLabel = (p: Project) => `${'\u00a0\u00a0\u00a0'.repeat(p.depth)}${p.name}`;

/** Items with their parts right after them. A part whose larger item is not listed stands on its own. */
export function nestItems(items: Item[]): Array<{ item: Item; depth: number }> {
  const listed = new Set(items.map((i) => i.id));
  const under = (parent: string | null, depth: number): Array<{ item: Item; depth: number }> =>
    items
      .filter((i) => (i.parent_id && listed.has(i.parent_id) ? i.parent_id : null) === parent)
      .flatMap((item) => [{ item, depth }, ...under(item.id, depth + 1)]);
  return under(null, 0);
}

export interface OutlineData {
  meetings: Array<{ id: string; title: string; created_at: string; project_id: number }>;
  items: Item[];
}

export type OutlineRow = { code: string; depth: number } & (
  | { project: Project }
  | { meeting: OutlineData['meetings'][number] }
  | { item: Item }
);

/** The whole tree, numbered: sub-items first, then meetings, then items sent here from other projects. */
export function outlineRows(projects: Project[], data: OutlineData): OutlineRow[] {
  const home = new Map(data.meetings.map((m) => [m.id, m.project_id]));
  const numbered = (items: Item[], code: string, depth: number, from: number): OutlineRow[] => {
    const counts: number[] = [];
    return nestItems(items).map(({ item, depth: d }) => {
      counts.length = d + 1;
      counts[d] = (counts[d] ?? (d === 0 ? from : 0)) + 1;
      return { code: `${code}.${counts.join('.')}`, depth: depth + d, item };
    });
  };
  const own = (p: Project): OutlineRow[] => {
    let n = projects.filter((c) => c.parent_id === p.id).length;
    const depth = p.depth + 1;
    const meetings = data.meetings.filter((m) => m.project_id === p.id).flatMap((meeting): OutlineRow[] => {
      const code = `${p.code}.${(n += 1)}`;
      const items = data.items.filter((i) => i.meeting_id === meeting.id && i.project_id === p.id);
      return [{ code, depth, meeting }, ...numbered(items, code, depth + 1, 0)];
    });
    const sent = data.items.filter((i) => i.project_id === p.id && home.get(i.meeting_id) !== p.id);
    return [...meetings, ...numbered(sent, p.code, depth, n)];
  };
  // Sub-items come before a project's own meetings, so finish a project only after the ones inside it.
  const rows: OutlineRow[] = [];
  const open: Project[] = [];
  const close = (depth: number) => {
    while (open.length > depth) rows.push(...own(open.pop()!));
  };
  for (const project of projects) {
    close(project.depth);
    rows.push({ code: project.code, depth: project.depth, project });
    open.push(project);
  }
  close(0);
  return rows;
}

export function rowText(row: OutlineRow): string {
  if ('project' in row) return row.project.name;
  if ('meeting' in row) return `${row.meeting.title}, ${shortDate(new Date(row.meeting.created_at))}`;
  const { item } = row;
  const details = [item.owner, item.due && `due ${item.due}`, item.status === 'done' && 'done'].filter(Boolean).join(', ');
  return `${kindOf(item.kind).label}: ${item.text}${details ? ` (${details})` : ''}`;
}

/** Plain text with numbers, for pasting elsewhere. */
export const outlineText = (rows: OutlineRow[]) =>
  rows.map((r) => `${'  '.repeat(r.depth - (rows[0]?.depth ?? 0))}${r.code} ${rowText(r)}`).join('\n');
