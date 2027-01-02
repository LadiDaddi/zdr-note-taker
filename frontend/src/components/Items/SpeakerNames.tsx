'use client';

import { useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { toast } from 'sonner';
import { peopleOrProjectsChanged } from '@/hooks/usePeopleAndProjects';
import type { Person, Speaker } from '@/lib/items';

/** Put names on "Speaker 1" and so on. Names are typed or picked; voices are never recognized or stored. */
export function SpeakerNames({ meetingId, speakers, people, onChanged }: {
  meetingId: string;
  speakers: Speaker[];
  people: Person[];
  onChanged: () => void;
}) {
  const [typed, setTyped] = useState<Record<string, string>>({});
  if (speakers.length === 0) return null;

  const run = async (command: string, args: Record<string, unknown>) => {
    try {
      await invoke(command, args);
    } catch (e) {
      toast.error(String(e));
    }
    peopleOrProjectsChanged();
    onChanged();
  };
  const save = async (speaker: Speaker) => {
    const name = typed[speaker.speaker]?.trim();
    if (name !== undefined && name !== (speaker.name ?? '')) {
      await run('name_speaker', { meetingId, speaker: speaker.speaker, person: name });
    }
    setTyped(({ [speaker.speaker]: _, ...rest }) => rest);
  };

  return (
    <details open={speakers.some((s) => !s.name)} className="rounded-lg border border-gray-200 p-3">
      <summary className="cursor-pointer font-medium text-gray-900">Who was speaking</summary>
      <datalist id="known-people">{people.map((p) => <option key={p.id} value={p.name} />)}</datalist>
      <ul className="mt-2 space-y-2">
        {speakers.map((s) => {
          const me = people.some((p) => p.id === s.person_id && p.is_me);
          return (
            <li key={s.speaker} className="flex items-center gap-2">
              <span className="w-20 shrink-0 text-xs text-gray-600">{s.speaker}</span>
              <input list="known-people" aria-label={`Name of ${s.speaker}`} placeholder="Name" maxLength={80}
                value={typed[s.speaker] ?? s.name ?? ''}
                onChange={(e) => setTyped((t) => ({ ...t, [s.speaker]: e.target.value }))}
                onBlur={() => void save(s)} onKeyDown={(e) => { if (e.key === 'Enter') e.currentTarget.blur(); }}
                className="min-w-0 flex-1 rounded border border-gray-300 px-2 py-1" />
              {s.person_id !== null && (
                <label className="flex items-center gap-1 text-xs text-gray-700">
                  <input type="checkbox" checked={me} onChange={() => void run('set_me', { id: me ? null : s.person_id })} /> Me
                </label>
              )}
            </li>
          );
        })}
      </ul>
    </details>
  );
}
