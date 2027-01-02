"use client";

import { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';

// Shared, so notes opened again right after leaving wait for the last save.
let queue: Promise<void> = Promise.resolve();

/** The user's own notes about a meeting. Saved while typing, and written into the Markdown file. */
export function NotesPanel({ meetingId }: { meetingId: string }) {
  const [text, setText] = useState<string | null>(null);
  const [state, setState] = useState<'saved' | 'waiting' | string>('saved');
  const unsaved = useRef<string | null>(null);

  // One save at a time, so an older text can never land after a newer one.
  const save = useCallback(() => {
    queue = queue.then(async () => {
      const typed = unsaved.current;
      if (typed === null) return;
      try {
        await invoke('save_typed_notes', { meetingId, text: typed });
        if (unsaved.current === typed) {
          unsaved.current = null;
          setState('saved');
        }
      } catch (e) {
        setState(`Not saved: ${String(e)}`);
      }
    });
  }, [meetingId]);

  useEffect(() => {
    let left = false;
    queue.then(() => invoke<string>('get_typed_notes', { meetingId })).then((saved) => { if (!left) setText(saved); }).catch((e) => setState(`Could not open the notes: ${String(e)}`));
    return () => {
      left = true;
      save(); // Whatever is still waiting.
    };
  }, [meetingId, save]);

  useEffect(() => {
    if (unsaved.current === null) return;
    const timer = setTimeout(save, 800);
    return () => clearTimeout(timer);
  }, [text, save]);

  const problem = state !== 'saved' && state !== 'waiting';
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-2 p-4 text-sm">
      <textarea aria-label="Your notes" placeholder="Type anything about this meeting" value={text ?? ''} disabled={text === null} onBlur={save}
        onChange={(e) => {
          unsaved.current = e.target.value;
          setText(e.target.value);
          setState('waiting');
        }}
        className="min-h-0 flex-1 resize-none rounded-md border border-gray-300 p-3 leading-relaxed" />
      <p role={problem ? 'alert' : undefined} className={`text-xs ${problem ? 'text-red-600' : 'text-gray-600'}`}>
        {problem ? state : state === 'waiting' ? 'Saving…' : 'Saved with this meeting. Ask can use these notes.'}
      </p>
    </div>
  );
}
