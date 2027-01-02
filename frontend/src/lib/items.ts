import { invoke } from '@tauri-apps/api/core';

export const KINDS = [
  { id: 'action', label: 'Action', color: 'bg-blue-100 text-blue-800' },
  { id: 'decision', label: 'Decision', color: 'bg-emerald-100 text-emerald-800' },
  { id: 'follow_up', label: 'Follow-up', color: 'bg-cyan-100 text-cyan-800' },
  { id: 'question', label: 'Open question', color: 'bg-purple-100 text-purple-800' },
  { id: 'risk', label: 'Risk', color: 'bg-red-100 text-red-800' },
  { id: 'commitment', label: 'Commitment', color: 'bg-amber-100 text-amber-900' },
  { id: 'fyi', label: 'FYI', color: 'bg-gray-200 text-gray-800' },
] as const;

export const kindOf = (id: string) => KINDS.find((k) => k.id === id) ?? KINDS[KINDS.length - 1];

export type Status = 'suggested' | 'accepted' | 'dismissed' | 'done';

export interface Item {
  id: string;
  meeting_id: string;
  meeting_title: string;
  meeting_date: string;
  kind: string;
  text: string;
  owner: string | null;
  owner_key: string;
  mine: boolean;
  due: string | null;
  due_said: string | null;
  line_id: string | null;
  at: number | null;
  mentions: number;
  important: boolean;
  status: Status;
  project_id: number | null;
  /** With the projects above it: "Project > Sub-item". */
  project: string | null;
  /** The larger item this one is part of. */
  parent_id: string | null;
  part_of: string | null;
  /** A model suggested it; edited if the user changed the words or type after that. */
  from_ai: boolean;
  edited: boolean;
  score: number;
}

export interface Speaker { speaker: string; person_id: number | null; name: string | null }
export interface Person { id: number; name: string; is_me: boolean }

export interface MeetingItems {
  items: Item[];
  carried: Item[];
  speakers: Speaker[];
  project_id: number | null;
  tagged: boolean;
}

export type Change = Partial<Pick<Item, 'kind' | 'text' | 'owner_key' | 'due' | 'project_id' | 'status'>>;

/** Save one item with some fields changed. */
export function saveItem(item: Item, change: Change) {
  const { id, kind, text, owner_key, due, project_id, status } = { ...item, ...change };
  return invoke('save_item', { id, edit: { kind, text, owner_key, due, project_id, status } });
}

/** Changing what an item says about itself also accepts it: one click to fix. */
export const accepting = (item: Item, change: Change): Change =>
  item.status === 'suggested' ? { status: 'accepted', ...change } : change;

export const clock = (seconds: number) => {
  const s = Math.max(0, Math.floor(seconds));
  return `${String(Math.floor(s / 60)).padStart(2, '0')}:${String(s % 60).padStart(2, '0')}`;
};

/** "2027-01-05" as a local day. `new Date(text)` would read it as UTC and show the day before. */
export const localDay = (day: string) => {
  const [y, m, d] = day.split('-').map(Number);
  return new Date(y, m - 1, d);
};

export const shortDate = (date: Date) =>
  date.toLocaleDateString(undefined, {
    month: 'short',
    day: 'numeric',
    ...(date.getFullYear() === new Date().getFullYear() ? {} : { year: 'numeric' }),
  });

export function dueLabel(due: string, today = new Date()): { text: string; late: boolean } {
  const day = localDay(due);
  const start = new Date(today.getFullYear(), today.getMonth(), today.getDate());
  const days = Math.round((day.getTime() - start.getTime()) / 86_400_000);
  if (days < 0) return { text: `Overdue since ${shortDate(day)}`, late: true };
  if (days === 0) return { text: 'Due today', late: true };
  if (days === 1) return { text: 'Due tomorrow', late: false };
  return { text: `Due ${shortDate(day)}`, late: false };
}

/** "3 still open from Mar 4", or a range of meetings. */
export function carriedLabel(items: Item[]): string {
  const days = [...new Set(items.map((i) => shortDate(new Date(i.meeting_date))))];
  const from = days.length === 1 ? days[0] : `${days.length} earlier meetings`;
  return `${items.length} still open from ${from}`;
}

export const meetingLink = (meetingId: string, lineId?: string | null) =>
  `/meeting-details?id=${encodeURIComponent(meetingId)}${lineId ? `&line=${encodeURIComponent(lineId)}` : ''}`;

/** Split an answer into text and the [03:20] or [2] references inside it. */
export function references(answer: string): Array<{ text: string } | { time: number } | { passage: number }> {
  const parts: ReturnType<typeof references> = [];
  let from = 0;
  for (const match of answer.matchAll(/\[(\d{2,3}):(\d{2})\]|\[(\d{1,2}(?:\s*,\s*\d{1,2})*)\]/g)) {
    if (match.index > from) parts.push({ text: answer.slice(from, match.index) });
    if (match[1]) parts.push({ time: Number(match[1]) * 60 + Number(match[2]) });
    else match[3].split(',').forEach((n) => parts.push({ passage: Number(n) }));
    from = match.index + match[0].length;
  }
  if (from < answer.length) parts.push({ text: answer.slice(from) });
  return parts;
}
