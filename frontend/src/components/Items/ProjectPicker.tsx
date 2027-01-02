'use client';

import { useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { FolderKanban } from 'lucide-react';
import { toast } from 'sonner';
import { peopleOrProjectsChanged } from '@/hooks/usePeopleAndProjects';
import { LEVELS, optionLabel, Project } from '@/lib/projects';

/** Which project a meeting belongs to, with a way to start a new one. */
export function ProjectPicker({ meetingId, projectId, projects, onChanged }: {
  meetingId: string;
  projectId: number | null;
  projects: Project[];
  onChanged: () => void;
}) {
  const [name, setName] = useState<string | null>(null);
  const current = projects.find((p) => p.id === projectId);
  const [inside, setInside] = useState<number | null>(null);

  const move = async (to: number | null) => {
    try {
      await invoke('set_meeting_project', { meetingId, projectId: to });
    } catch (e) {
      toast.error(String(e));
    }
    peopleOrProjectsChanged();
    onChanged();
  };
  const create = async () => {
    const newName = name?.trim();
    if (!newName) return setName(null);
    try {
      const id = await invoke<number>('add_project', { newName, parentId: inside });
      setName(null);
      await move(id);
    } catch (e) {
      toast.error(String(e));
    }
  };

  return (
    <div className="mt-3 flex flex-wrap items-center justify-center gap-2 text-sm text-gray-700">
      <FolderKanban size={16} aria-hidden />
      {name === null && current && current.depth > 0 && (
        <span className="text-gray-600">{current.path.slice(0, -current.name.length)}</span>
      )}
      {name === null ? (
        <select aria-label="Project" title={current?.path} value={projectId ?? ''} className="max-w-60 rounded border border-gray-300 bg-white px-2 py-1"
          onChange={(e) => {
            if (e.target.value === 'new' || e.target.value === 'inside') {
              setInside(e.target.value === 'inside' ? projectId : null);
              setName('');
            } else void move(e.target.value ? Number(e.target.value) : null);
          }}>
          <option value="">No project</option>
          {projects.map((p) => <option key={p.id} value={p.id}>{optionLabel(p)}</option>)}
          {current && current.depth + 1 < LEVELS && <option value="inside">New sub-item in {current.name}…</option>}
          <option value="new">New project…</option>
        </select>
      ) : (
        <form className="flex gap-2" onSubmit={(e) => { e.preventDefault(); void create(); }}>
          <input autoFocus aria-label="New project name" placeholder={inside === null ? 'Project name' : 'Sub-item name'} value={name} maxLength={60}
            onChange={(e) => setName(e.target.value)} onKeyDown={(e) => { if (e.key === 'Escape') setName(null); }}
            className="w-44 rounded border border-gray-300 px-2 py-1" />
          <button type="submit" className="rounded bg-gray-900 px-2 text-white">Add</button>
          <button type="button" onClick={() => setName(null)} className="px-1 text-gray-600">Cancel</button>
        </form>
      )}
    </div>
  );
}
