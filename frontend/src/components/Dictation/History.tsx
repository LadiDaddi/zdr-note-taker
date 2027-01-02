"use client";

import { useCallback, useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { Copy, NotebookPen, Trash2 } from 'lucide-react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { byDay, matches, type Entry, type Settings } from '@/lib/dictation';
import { usePolicy } from '@/lib/policy';

const KEEP: [number, string][] = [[0, 'Do not keep'], [1, 'Today only'], [7, '7 days'], [30, '30 days']];
const fail = (error: unknown) => toast.error(String(error));

export function History({ settings, save }: { settings: Settings; save: (change: Partial<Settings>) => Promise<boolean> }) {
  const policy = usePolicy();
  const [entries, setEntries] = useState<Entry[]>([]);
  const [search, setSearch] = useState('');
  const [asked, setAsked] = useState<number | 'all' | null>(null);
  const load = useCallback(() => { invoke<Entry[]>('get_dictations').then(setEntries).catch(fail); }, []);
  useEffect(() => {
    load();
    const saved = listen('dictation-saved', load);
    return () => { void saved.then((stop) => stop()); };
  }, [load]);

  const off = policy?.disable_dictation_history;
  const keep = async (days: number) => {
    setAsked(null);
    await save({ keep_days: days });
    load();
  };
  const remove = async (id: number | null) => {
    setAsked(null);
    await invoke('delete_dictations', { id }).catch(fail);
    load();
  };
  const copy = (text: string) => navigator.clipboard.writeText(text).then(() => toast.success('Copied'), fail);
  const toScratchpad = (text: string) => invoke('add_scratch_note', { text }).then(() => toast.success('Added to the scratchpad'), fail);

  const shown = byDay(entries.filter((e) => matches(e.text, search)));
  return (
    <div className="space-y-4 pt-2 text-sm text-gray-700">
      <div className="flex flex-wrap items-center gap-3">
        <label className="flex items-center gap-2">
          Keep dictated text
          <select className="rounded-md border border-gray-300 bg-white px-2 py-1.5" value={settings.keep_days} disabled={off}
            onChange={(e) => {
              const days = Number(e.target.value);
              if (days < settings.keep_days && entries.length > 0 && !policy?.prevent_deletion) setAsked(days);
              else void keep(days);
            }}>
            {KEEP.map(([days, label]) => <option key={days} value={days}>{label}</option>)}
          </select>
        </label>
        {entries.length > 0 && !policy?.prevent_deletion && <Button variant="outline" size="sm" onClick={() => setAsked('all')}>Delete all</Button>}
      </div>
      {asked !== null && (
        <div role="alertdialog" aria-label="Delete dictations" className="flex flex-wrap items-center gap-2 rounded-md border border-red-200 bg-red-50 p-3">
          <p className="flex-1">{asked === 'all' ? 'Delete all saved dictations?' : asked === 0 ? 'This deletes all saved dictations.' : 'This deletes older dictations now.'} This cannot be undone.</p>
          <Button variant="outline" size="sm" onClick={() => setAsked(null)}>Cancel</Button>
          <Button variant="destructive" size="sm" onClick={() => void (asked === 'all' ? remove(null) : keep(asked))}>Delete</Button>
        </div>
      )}
      {off && <p>Your organization turned off saved dictations.</p>}
      {settings.keep_days === 0 && !off && (
        <p>Nothing is saved now. Pick a time above to see what you dictated here. It is encrypted, stays on this computer, and names are not removed.</p>
      )}
      {entries.length > 0 && <Input type="search" aria-label="Search dictations" placeholder="Search" value={search} onChange={(e) => setSearch(e.target.value)} />}
      {settings.keep_days > 0 && shown.length === 0 && <p className="py-8 text-center">{entries.length ? 'Nothing matches.' : 'What you dictate from now on shows up here.'}</p>}
      {shown.map(({ day, entries }) => (
        <section key={day}>
          <h2 className="mb-2 font-semibold text-gray-900">{day}</h2>
          <ul className="divide-y divide-gray-100 rounded-lg border border-gray-200 bg-white">
            {entries.map((e) => (
              <li key={e.id} className="flex items-start gap-3 p-3">
                <time className="w-20 shrink-0 text-gray-500" dateTime={e.at}>{new Date(e.at).toLocaleTimeString(undefined, { hour: 'numeric', minute: '2-digit' })}</time>
                <p className="min-w-0 flex-1 whitespace-pre-wrap break-words text-gray-900">{e.text}</p>
                <div className="flex shrink-0 gap-1">
                  <Button variant="ghost" size="icon" aria-label="Copy" title="Copy" onClick={() => void copy(e.text)}><Copy className="h-4 w-4" /></Button>
                  <Button variant="ghost" size="icon" aria-label="Add to scratchpad" title="Add to scratchpad" onClick={() => void toScratchpad(e.text)}><NotebookPen className="h-4 w-4" /></Button>
                  {!policy?.prevent_deletion && <Button variant="ghost" size="icon" aria-label="Delete" title="Delete" onClick={() => void remove(e.id)}><Trash2 className="h-4 w-4" /></Button>}
                </div>
              </li>
            ))}
          </ul>
        </section>
      ))}
    </div>
  );
}
