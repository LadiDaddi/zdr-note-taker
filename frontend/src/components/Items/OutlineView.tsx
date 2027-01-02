'use client';

import { useCallback, useEffect, useMemo, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { ChevronDown, ChevronRight, Copy, FileText, Folder } from 'lucide-react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { AddItem } from './AddItem';
import { kindOf, shortDate } from '@/lib/items';
import { branch, OutlineData, OutlineRow, outlineRows, outlineText, Project } from '@/lib/projects';

/** Projects, meetings and confirmed items as one numbered tree. */
export function OutlineView({ project, projects, onOpen }: {
  project: number | null;
  projects: Project[];
  onOpen: (place: { meeting_id: string; line_id: string | null }) => void;
}) {
  const [data, setData] = useState<OutlineData | null>(null);
  const [closed, setClosed] = useState<Set<string>>(new Set());
  const load = useCallback(() => {
    invoke<OutlineData>('get_outline').then(setData).catch((e) => toast.error(String(e)));
  }, []);
  // Moving or renaming a project changes the paths on the items too.
  useEffect(load, [load, projects]);

  const rows = useMemo(() => {
    if (!data) return [];
    const all = outlineRows(projects, data);
    if (project === null) return all;
    const inside = branch(projects, project);
    const top = projects.find((p) => p.id === project)?.code ?? '';
    return inside.size ? all.filter((r) => r.code === top || r.code.startsWith(`${top}.`)) : all;
  }, [data, projects, project]);

  if (!data) return null;
  if (rows.length === 0) return <p className="py-8 text-center text-sm text-gray-600">No projects yet. Add one under People and projects.</p>;

  const base = rows[0].depth;
  const hidden = (code: string) => [...closed].some((c) => code.startsWith(`${c}.`));
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(outlineText(rows));
      toast.success('Outline copied');
    } catch (e) {
      toast.error(String(e));
    }
  };
  const content = (row: OutlineRow) => {
    if ('project' in row) {
      return <span className="flex items-center gap-1.5 font-semibold text-gray-900"><Folder size={14} className="shrink-0" aria-hidden />{row.project.name}</span>;
    }
    if ('meeting' in row) {
      return (
        <button type="button" onClick={() => onOpen({ meeting_id: row.meeting.id, line_id: null })} className="flex items-center gap-1.5 text-left text-gray-900 hover:underline">
          <FileText size={14} className="shrink-0" aria-hidden />{row.meeting.title}
          <span className="shrink-0 text-xs text-gray-600">{shortDate(new Date(row.meeting.created_at))}</span>
        </button>
      );
    }
    const { item } = row;
    const said = (
      <>
        <span className={`mr-1.5 rounded px-1 py-0.5 text-xs font-medium ${kindOf(item.kind).color}`}>{kindOf(item.kind).label}</span>
        <span className={item.status === 'done' ? 'line-through opacity-70' : ''}>{item.text}</span>
        {item.owner && <span className="text-xs text-gray-600"> {item.owner}</span>}
      </>
    );
    if (!item.meeting_id) return <span className="text-gray-800">{said}</span>;
    return <button type="button" onClick={() => onOpen(item)} className="text-left text-gray-800 hover:underline">{said}</button>;
  };

  return (
    <div className="space-y-3 pt-2">
      <div className="flex items-center justify-between gap-3">
        <p className="text-sm text-gray-600">Confirmed items only. Numbers follow the current order.</p>
        <Button size="sm" variant="outline" onClick={() => void copy()}><Copy /> Copy</Button>
      </div>
      {project === null
        ? <p className="text-sm text-gray-600">Pick a project above to add an item to it.</p>
        : <AddItem projectId={project} onAdded={load} />}
      <ul className="rounded-lg border border-gray-200 bg-white p-2 text-sm">
        {rows.filter((r) => !hidden(r.code)).map((row) => {
          const isClosed = closed.has(row.code);
          const parent = rows.some((r) => r.code.startsWith(`${row.code}.`));
          return (
            <li key={row.code} className="flex items-start gap-1 py-1" style={{ paddingLeft: (row.depth - base) * 18 }}>
              {parent ? (
                <button type="button" aria-expanded={!isClosed} aria-label={`${isClosed ? 'Show' : 'Hide'} what is in ${row.code}`}
                  onClick={() => setClosed((all) => {
                    const next = new Set(all);
                    if (!next.delete(row.code)) next.add(row.code);
                    return next;
                  })}
                  className="mt-0.5 rounded text-gray-600 hover:bg-gray-100">
                  {isClosed ? <ChevronRight size={16} /> : <ChevronDown size={16} />}
                </button>
              ) : <span className="w-4 shrink-0" />}
              <span className="shrink-0 pr-1 tabular-nums text-gray-600">{row.code}</span>
              <div className="min-w-0 break-words">{content(row)}</div>
            </li>
          );
        })}
      </ul>
    </div>
  );
}
