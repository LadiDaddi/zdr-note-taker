"use client";

import { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { Copy, Plus, Trash2 } from 'lucide-react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { matches, noteTitle, type Entry } from '@/lib/dictation';
import { usePolicy } from '@/lib/policy';

// Shared, so the page opened again right after leaving waits for the last save.
let queue: Promise<void> = Promise.resolve();
const fail = (error: unknown) => toast.error(String(error));

export default function Page() {
  const policy = usePolicy();
  const [notes, setNotes] = useState<Entry[] | null>(null);
  const [openId, setOpenId] = useState<number | null>(null);
  const [search, setSearch] = useState('');
  const [deleting, setDeleting] = useState(false);
  const [state, setState] = useState('saved');
  const unsaved = useRef(new Map<number, string>());
  const box = useRef<HTMLTextAreaElement>(null);
  const open = notes?.find((n) => n.id === openId) ?? null;

  // One save at a time, so an older text can never land after a newer one.
  const save = useCallback(() => {
    queue = queue.then(async () => {
      for (const [id, text] of [...unsaved.current]) {
        try {
          await invoke('save_scratch_note', { id, text });
          if (unsaved.current.get(id) === text) unsaved.current.delete(id);
          if (unsaved.current.size === 0) setState('saved');
        } catch (error) {
          setState(`Not saved: ${String(error)}`);
        }
      }
    });
    return queue;
  }, []);

  useEffect(() => {
    let left = false;
    queue.then(() => invoke<Entry[]>('get_scratch_notes')).then((found) => {
      if (left) return;
      setNotes(found);
      setOpenId(found[0]?.id ?? null);
    }).catch(fail);
    return () => {
      left = true;
      void save(); // Whatever is still waiting.
    };
  }, [save]);

  const text = open?.text;
  useEffect(() => {
    if (unsaved.current.size === 0) return;
    const timer = setTimeout(() => void save(), 600);
    return () => clearTimeout(timer);
  }, [text, save]);

  useEffect(() => {
    setDeleting(false);
    // At the end, where dictated text should go.
    box.current?.focus();
    box.current?.setSelectionRange(box.current.value.length, box.current.value.length);
  }, [openId]);

  const add = async () => {
    try {
      const note = await invoke<Entry>('add_scratch_note', { text: '' });
      setNotes((all) => [note, ...(all ?? [])]);
      setSearch('');
      setOpenId(note.id);
    } catch (error) {
      fail(error);
    }
  };
  const remove = async (id: number) => {
    setDeleting(false);
    unsaved.current.delete(id);
    await queue; // A save that already started.
    try {
      await invoke('delete_scratch_note', { id });
      const rest = (notes ?? []).filter((n) => n.id !== id);
      setNotes(rest);
      setOpenId(rest[0]?.id ?? null);
      setState('saved');
    } catch (error) {
      fail(error);
    }
  };

  if (!notes) return null;
  const problem = state !== 'saved' && state !== 'waiting';
  return (
    <div className="flex h-screen flex-col bg-gray-50 p-6 text-sm text-gray-700">
      <div className="mb-4 flex items-center justify-between gap-3">
        <h1 className="text-2xl font-bold text-gray-900">Scratchpad</h1>
        <Button size="sm" onClick={() => void add()}><Plus className="mr-2 h-4 w-4" />New note</Button>
      </div>
      {notes.length === 0 ? (
        <p className="py-12 text-center">A place to type or dictate before the text goes anywhere else. Notes are encrypted and stay on this computer.</p>
      ) : (
        <div className="flex min-h-0 flex-1 gap-4">
          <div className="flex w-56 shrink-0 flex-col gap-2">
            <Input type="search" aria-label="Search notes" placeholder="Search" value={search} onChange={(e) => setSearch(e.target.value)} />
            <ul className="min-h-0 flex-1 space-y-1 overflow-y-auto">
              {notes.filter((n) => matches(n.text, search)).map((n) => (
                <li key={n.id}>
                  <button type="button" aria-current={n.id === openId} onClick={() => setOpenId(n.id)}
                    className={`w-full rounded-md px-3 py-2 text-left ${n.id === openId ? 'bg-gray-200' : 'hover:bg-gray-100'}`}>
                    <span className="block truncate font-medium text-gray-900">{noteTitle(n.text)}</span>
                    <span className="block text-xs text-gray-600">{new Date(n.at).toLocaleDateString()}</span>
                  </button>
                </li>
              ))}
            </ul>
          </div>
          {open && (
            <div className="flex min-w-0 flex-1 flex-col gap-2">
              <textarea ref={box} key={open.id} aria-label="Note" placeholder="Type, or hold your dictation key and speak" value={open.text} onBlur={() => void save()}
                onChange={(e) => {
                  const text = e.target.value;
                  unsaved.current.set(open.id, text);
                  setState('waiting');
                  setNotes((all) => (all ?? []).map((n) => (n.id === open.id ? { ...n, text, at: new Date().toISOString() } : n)));
                }}
                className="min-h-0 flex-1 resize-none rounded-md border border-gray-300 bg-white p-4 text-base leading-relaxed text-gray-900" />
              <div className="flex flex-wrap items-center gap-2">
                <p role={problem ? 'alert' : undefined} className={`flex-1 text-xs ${problem ? 'text-red-600' : 'text-gray-600'}`}>
                  {problem ? state : state === 'waiting' ? 'Saving…' : 'Saved, encrypted. Names are not removed here.'}
                </p>
                <Button variant="outline" size="sm" disabled={!open.text} onClick={() => navigator.clipboard.writeText(open.text).then(() => toast.success('Copied'), fail)}><Copy className="mr-2 h-4 w-4" />Copy</Button>
                {!policy?.prevent_deletion && (deleting
                  ? <><Button variant="outline" size="sm" onClick={() => setDeleting(false)}>Cancel</Button><Button variant="destructive" size="sm" onClick={() => void remove(open.id)}>Delete this note</Button></>
                  : <Button variant="outline" size="sm" aria-label="Delete note" onClick={() => (open.text.trim() ? setDeleting(true) : void remove(open.id))}><Trash2 className="h-4 w-4" /></Button>)}
              </div>
            </div>
          )}
        </div>
      )}
    </div>
  );
}
