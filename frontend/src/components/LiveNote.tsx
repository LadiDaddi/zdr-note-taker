'use client';

import { useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { toast } from 'sonner';

/** One line typed while recording. It is kept with the time, beside what was being said. */
export function LiveNote() {
  const [text, setText] = useState('');
  const [added, setAdded] = useState(false);
  const [saving, setSaving] = useState(false);
  const add = async () => {
    if (!text.trim() || saving) return;
    setSaving(true);
    try {
      await invoke('note_while_recording', { text });
      setText('');
      setAdded(true); // A message would cover the stop button.
    } catch (e) {
      toast.error(String(e));
    }
    setSaving(false);
  };
  return (
    <form className="mb-2 flex w-full max-w-md gap-2 rounded-full border border-gray-200 bg-white p-1.5 text-sm shadow-lg"
      onSubmit={(e) => { e.preventDefault(); void add(); }}>
      <input aria-label="Note" placeholder={added ? 'Added. Type another note' : 'Type a note'} value={text} maxLength={1000} onChange={(e) => setText(e.target.value)}
        className="min-w-0 flex-1 rounded-full bg-transparent px-3 py-1" />
      <button type="submit" disabled={!text.trim() || saving} className="rounded-full bg-gray-900 px-4 text-white disabled:opacity-50">Add</button>
    </form>
  );
}
