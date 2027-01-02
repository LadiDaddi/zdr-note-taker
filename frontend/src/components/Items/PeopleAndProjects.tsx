'use client';

import { ReactNode, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { Trash2 } from 'lucide-react';
import { toast } from 'sonner';
import { ConfirmationModal } from '@/components/ConfirmationModel/confirmation-modal';
import { Button } from '@/components/ui/button';
import { peopleOrProjectsChanged } from '@/hooks/usePeopleAndProjects';
import type { Person } from '@/lib/items';
import { branch, LEVELS, optionLabel, Project, roomFor } from '@/lib/projects';

async function run(command: string, args: Record<string, unknown>) {
  try {
    await invoke(command, args);
  } catch (e) {
    toast.error(String(e));
  }
  peopleOrProjectsChanged();
}

function Row({ name, code, depth = 0, onRename, onDelete, children }: {
  name: string;
  /** Outline number and depth, for projects. */
  code?: string;
  depth?: number;
  onRename: (newName: string) => void;
  onDelete: () => void;
  children?: ReactNode;
}) {
  const [typed, setTyped] = useState<string | null>(null);
  return (
    <li style={{ marginLeft: depth * 20 }} className="flex items-center gap-2 rounded-lg border border-gray-200 bg-white p-2">
      {code && <span className="pl-1 text-xs tabular-nums text-gray-600">{code}</span>}
      <input aria-label={`Rename ${name}`} value={typed ?? name} maxLength={60} onChange={(e) => setTyped(e.target.value)}
        onKeyDown={(e) => { if (e.key === 'Enter') e.currentTarget.blur(); }}
        onBlur={() => {
          if (typed?.trim() && typed.trim() !== name) onRename(typed.trim());
          setTyped(null);
        }}
        className="min-w-0 flex-1 rounded border border-transparent px-2 py-1 text-sm hover:border-gray-300 focus:border-gray-400" />
      {children}
      <button type="button" onClick={onDelete} aria-label={`Delete ${name}`} className="rounded p-1.5 text-gray-600 hover:bg-red-50 hover:text-red-700">
        <Trash2 size={16} />
      </button>
    </li>
  );
}

export function PeopleAndProjects({ people, projects }: { people: Person[]; projects: Project[] }) {
  const [newName, setNewName] = useState('');
  const [inside, setInside] = useState<number | null>(null);
  // Its project may have been deleted since.
  const parentId = projects.some((p) => p.id === inside) ? inside : null;
  const [deleting, setDeleting] = useState<{ command: string; id: number; text: string } | null>(null);

  return (
    <div className="space-y-6 pt-2">
      <section>
        <h2 className="mb-2 text-sm font-semibold text-gray-900">Projects</h2>
        <form className="mb-2 flex gap-2" onSubmit={(e) => {
          e.preventDefault();
          if (!newName.trim()) return;
          void run('add_project', { newName: newName.trim(), parentId });
          setNewName('');
        }}>
          <input value={newName} onChange={(e) => setNewName(e.target.value)} maxLength={60} aria-label="New project" placeholder="New project"
            className="min-w-0 flex-1 rounded-md border border-gray-300 bg-white px-3 py-2 text-sm" />
          {projects.length > 0 && (
            <select aria-label="Put it inside" value={parentId ?? ''} onChange={(e) => setInside(e.target.value ? Number(e.target.value) : null)}
              className="max-w-44 rounded-md border border-gray-300 bg-white px-2 text-sm">
              <option value="">Main project</option>
              {projects.filter((p) => p.depth + 1 < LEVELS).map((p) => <option key={p.id} value={p.id}>{optionLabel(p)}</option>)}
            </select>
          )}
          <Button type="submit" disabled={!newName.trim()}>Add</Button>
        </form>
        <ul className="space-y-2">
          {projects.map((p) => (
            <Row key={p.id} name={p.name} code={p.code} depth={p.depth} onRename={(name) => void run('rename_project', { id: p.id, newName: name })}
              onDelete={() => setDeleting({ command: 'delete_project', id: p.id, text: `Delete the project "${p.name}"? What is in it ${p.parent_id === null ? 'stays and moves to the top' : 'moves up one level'}.` })}>
              <span className="shrink-0 text-xs text-gray-600">{p.total} {p.total === 1 ? 'meeting' : 'meetings'}</span>
              {projects.length > 1 && (
                <select aria-label={`Move ${p.name}`} title="Move" value={p.parent_id ?? ''} className="w-28 rounded border border-gray-300 bg-white px-1 py-1 text-xs"
                  onChange={(e) => void run('move_project', { id: p.id, parentId: e.target.value ? Number(e.target.value) : null })}>
                  <option value="">Main project</option>
                  {projects.filter((to) => roomFor(projects, p, to)).map((to) => <option key={to.id} value={to.id}>{optionLabel(to)}</option>)}
                </select>
              )}
            </Row>
          ))}
        </ul>
      </section>
      <section>
        <h2 className="mb-2 text-sm font-semibold text-gray-900">People</h2>
        {people.length === 0 && <p className="text-sm text-gray-600">Name a speaker in a meeting to add someone.</p>}
        <ul className="space-y-2">
          {people.map((p) => (
            <Row key={p.id} name={p.name} onRename={(name) => void run('rename_person', { id: p.id, newName: name })}
              onDelete={() => setDeleting({ command: 'delete_person', id: p.id, text: `Delete "${p.name}"? Meetings go back to showing the speaker number.` })}>
              <label className="flex items-center gap-1.5 text-xs text-gray-700">
                <input type="checkbox" checked={p.is_me} onChange={() => void run('set_me', { id: p.is_me ? null : p.id })} /> This is me
              </label>
            </Row>
          ))}
        </ul>
      </section>
      <ConfirmationModal isOpen={deleting !== null} text={deleting?.text ?? ''} onCancel={() => setDeleting(null)}
        onConfirm={() => {
          if (deleting) void run(deleting.command, { id: deleting.id });
          setDeleting(null);
        }} />
    </div>
  );
}
