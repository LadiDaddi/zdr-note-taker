"use client";

import { useState } from 'react';
import { Trash2 } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { matches, type Settings } from '@/lib/dictation';

export function Dictionary({ settings, save }: { settings: Settings; save: (change: Partial<Settings>) => Promise<boolean> }) {
  const [write, setWrite] = useState('');
  const [heard, setHeard] = useState('');
  const [search, setSearch] = useState('');
  const words = settings.replacements;

  const add = async (event: React.FormEvent) => {
    event.preventDefault();
    const entry = { heard: heard.trim(), write: write.trim() };
    if (!entry.write) return;
    const others = words.filter((w) => w.heard.toLowerCase() !== entry.heard.toLowerCase() || (!entry.heard && w.write.toLowerCase() !== entry.write.toLowerCase()));
    if (await save({ replacements: [entry, ...others] })) {
      setWrite('');
      setHeard('');
    }
  };

  const shown = words.filter((w) => matches(`${w.write} ${w.heard}`, search));
  return (
    <div className="space-y-4 pt-2 text-sm text-gray-700">
      <form onSubmit={(e) => void add(e)} className="space-y-3 rounded-lg border border-gray-200 bg-white p-4">
        <div className="grid gap-3 sm:grid-cols-2">
          <label className="space-y-1"><span>Write it like this</span>
            <Input value={write} onChange={(e) => setWrite(e.target.value)} placeholder="GitHub" /></label>
          <label className="space-y-1"><span>When it hears (optional)</span>
            <Input value={heard} onChange={(e) => setHeard(e.target.value)} placeholder="get hub" /></label>
        </div>
        <p>
          A word alone fixes capitals and spacing. Everyday words such as IT or US also need the second box. If the app hears something else, dictate the word once and put what it typed in the second box.
          It can also be a shortcut: &quot;my sign-off&quot; for a whole sentence.
        </p>
        <Button type="submit" disabled={!write.trim()}>Add</Button>
      </form>
      {words.length > 8 && <Input type="search" aria-label="Search the dictionary" placeholder="Search" value={search} onChange={(e) => setSearch(e.target.value)} />}
      {words.length === 0 ? <p className="py-8 text-center">No words yet.</p> : (
        <ul className="divide-y divide-gray-100 rounded-lg border border-gray-200 bg-white">
          {shown.map((w) => (
            <li key={`${w.heard}\n${w.write}`} className="flex items-center gap-3 px-3 py-2">
              <p className="min-w-0 flex-1 break-words"><span className="font-medium text-gray-900">{w.write}</span>{w.heard && <span> for &quot;{w.heard}&quot;</span>}</p>
              <Button variant="ghost" size="icon" aria-label={`Remove ${w.write}`} onClick={() => void save({ replacements: words.filter((other) => other !== w) })}><Trash2 className="h-4 w-4" /></Button>
            </li>
          ))}
        </ul>
      )}
      <p>This list is saved on this computer, without encryption.</p>
    </div>
  );
}
