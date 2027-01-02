'use client';

import { useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { toast } from 'sonner';
import { KINDS } from '@/lib/items';

/** Type an item yourself. It needs no meeting and counts at once. */
export function AddItem({ kinds, meetingId = null, projectId = null, onAdded }: {
  /** The types to offer. All of them if left out. */
  kinds?: string[];
  meetingId?: string | null;
  projectId?: number | null;
  onAdded: () => void;
}) {
  const offered = KINDS.filter((k) => !kinds || kinds.includes(k.id));
  const [kind, setKind] = useState<string>(offered[0].id);
  const [text, setText] = useState('');
  const [saving, setSaving] = useState(false);

  const add = async () => {
    if (!text.trim() || saving) return;
    setSaving(true);
    try {
      await invoke('add_typed_item', { kind, text, meetingId, projectId });
      setText(''); // Ready for the next one.
      onAdded();
    } catch (e) {
      toast.error(String(e));
    }
    setSaving(false);
  };

  return (
    <form className="flex gap-2 text-sm" onSubmit={(e) => { e.preventDefault(); void add(); }}>
      {offered.length > 1 && (
        <select aria-label="Type of the new item" value={kind} onChange={(e) => setKind(e.target.value)}
          className="shrink-0 rounded-md border border-gray-300 bg-white px-2 py-1.5">
          {offered.map((k) => <option key={k.id} value={k.id}>{k.label}</option>)}
        </select>
      )}
      <input aria-label="New item" placeholder={offered.length > 1 ? 'Add an item' : `Add: ${offered[0].label.toLowerCase()}`} value={text} maxLength={1000}
        onChange={(e) => setText(e.target.value)} className="min-w-0 flex-1 rounded-md border border-gray-300 bg-white px-3 py-1.5" />
      <button type="submit" disabled={!text.trim() || saving} className="rounded-md bg-gray-900 px-3 text-white disabled:opacity-50">Add</button>
    </form>
  );
}
