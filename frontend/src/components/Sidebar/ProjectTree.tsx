'use client';

import { ReactNode, useEffect, useState } from 'react';
import { ChevronDown, ChevronRight, Folder, MessageCircleQuestion } from 'lucide-react';
import { useRouter } from 'next/navigation';
import type { Project } from '@/lib/projects';
import { usePolicy } from '@/lib/policy';

const KEY = 'closed-projects';

/** Meetings filed under their projects, with the ones that have none at the end. */
export function ProjectTree<M extends { id: string }>({ projects, meetingProjects, meetings, renderMeeting }: {
  projects: Project[];
  meetingProjects: Record<string, number>;
  meetings: M[];
  renderMeeting: (meeting: M, depth: number) => ReactNode;
}) {
  const router = useRouter();
  const noAi = Boolean(usePolicy()?.disable_ai);
  const [closed, setClosed] = useState<number[]>([]);
  useEffect(() => {
    try {
      const saved = JSON.parse(localStorage.getItem(KEY) ?? '[]');
      if (Array.isArray(saved)) setClosed(saved);
    } catch { /* Start with everything open. */ }
  }, []);
  const toggle = (id: number) => {
    const next = closed.includes(id) ? closed.filter((c) => c !== id) : [...closed, id];
    setClosed(next);
    localStorage.setItem(KEY, JSON.stringify(next));
  };

  const under = (parent: Project | null): ReactNode =>
    projects.filter((p) => (parent ? p.parent_id === parent.id : p.depth === 0)).map((p) => {
      const isClosed = closed.includes(p.id);
      return (
        <div key={p.id}>
          <div className="group flex items-center rounded-md pr-1 text-sm hover:bg-gray-50" style={{ paddingLeft: p.depth * 12 }}>
            <button type="button" aria-expanded={!isClosed} onClick={() => toggle(p.id)} title={p.path}
              className="flex min-w-0 flex-1 items-center gap-1 py-1.5 text-left font-medium text-gray-800">
              {isClosed ? <ChevronRight className="h-4 w-4 shrink-0 text-gray-500" /> : <ChevronDown className="h-4 w-4 shrink-0 text-gray-500" />}
              <Folder className="h-4 w-4 shrink-0 text-gray-500" />
              <span className="truncate">{p.name}</span>
              <span className="shrink-0 text-xs font-normal text-gray-600">{p.total}</span>
            </button>
            {!noAi && <button type="button" onClick={() => router.push(`/items?tab=ask&project=${p.id}`)} aria-label={`Ask about ${p.name}`} title={`Ask about ${p.name}`}
              className="rounded p-1 text-gray-500 opacity-0 hover:bg-blue-50 hover:text-blue-700 focus:opacity-100 group-hover:opacity-100">
              <MessageCircleQuestion className="h-4 w-4" />
            </button>}
          </div>
          {!isClosed && under(p)}
          {!isClosed && meetings.filter((m) => meetingProjects[m.id] === p.id).map((m) => renderMeeting(m, p.depth + 1))}
        </div>
      );
    });

  const known = new Set(projects.map((p) => p.id));
  const loose = meetings.filter((m) => !known.has(meetingProjects[m.id]));
  return (
    <>
      {under(null)}
      {loose.length > 0 && <p className="px-1 pb-1 pt-3 text-xs font-medium text-gray-600">No project</p>}
      {loose.map((m) => renderMeeting(m, 0))}
    </>
  );
}
