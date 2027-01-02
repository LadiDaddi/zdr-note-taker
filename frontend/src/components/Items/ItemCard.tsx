'use client';

import { useState } from 'react';
import { Check, ListTree, RotateCcw, Star, X } from 'lucide-react';
import { toast } from 'sonner';
import { invoke } from '@tauri-apps/api/core';
import { accepting, clock, dueLabel, Item, KINDS, kindOf, Person, saveItem, shortDate, Speaker, Change } from '@/lib/items';
import { optionLabel, Project } from '@/lib/projects';

interface ItemCardProps {
  item: Item;
  speakers?: Speaker[];
  people: Person[];
  projects: Project[];
  /** Name the meeting, for lists that span several. */
  showMeeting?: boolean;
  /** How deep this is under a larger item shown above it. */
  depth?: number;
  onChanged: () => void;
  onOpen: (item: Item) => void;
}

const field = 'max-w-full rounded border border-transparent bg-transparent px-1 py-0.5 text-xs hover:border-gray-300 focus:border-gray-400';

/** One tagged item. Suggestions show Accept and Dismiss; every field can be changed in place. */
export function ItemCard({ item, speakers = [], people, projects, showMeeting, depth = 0, onChanged, onOpen }: ItemCardProps) {
  const [text, setText] = useState<string | null>(null);
  const [pickingDate, setPickingDate] = useState(false);
  const [part, setPart] = useState<string | null>(null);
  const suggested = item.status === 'suggested';
  const done = item.status === 'done';
  const closable = item.kind !== 'decision' && item.kind !== 'fyi';
  const due = item.due ? dueLabel(item.due) : null;

  const change = async (change: Change) => {
    try {
      await saveItem(item, change);
    } catch (e) {
      toast.error(String(e));
    }
    onChanged();
  };
  const addPart = async () => {
    const typed = part?.trim();
    if (!typed) return setPart(null);
    try {
      await invoke('add_item_part', { parentId: item.id, text: typed });
      setPart(''); // Ready for the next one.
    } catch (e) {
      toast.error(String(e));
    }
    onChanged();
  };
  const dismiss = async () => {
    await change({ status: 'dismissed' });
    toast('Dismissed', { action: { label: 'Undo', onClick: () => void change({ status: item.status }) } });
  };
  const saveText = () => {
    if (text !== null && text.trim() && text.trim() !== item.text) void change(accepting(item, { text }));
    setText(null);
  };

  return (
    <li style={{ marginLeft: Math.min(depth, 5) * 16 }} className={`rounded-lg border p-3 text-sm ${suggested ? 'border-dashed border-gray-300 bg-gray-50' : 'border-gray-200 bg-white'}`}>
      <div className="flex items-center gap-2">
        <select
          aria-label="Type"
          value={item.kind}
          onChange={(e) => void change(accepting(item, { kind: e.target.value }))}
          className={`rounded px-1.5 py-0.5 text-xs font-medium ${kindOf(item.kind).color}`}
        >
          {KINDS.map((k) => <option key={k.id} value={k.id} className="bg-white text-gray-900">{k.label}</option>)}
        </select>
        {item.from_ai && (
          <span className="rounded border border-gray-300 px-1 text-xs text-gray-600" title="Suggested by the AI model on this computer from the transcript. Check it against the line.">
            {item.edited ? 'AI, edited' : 'AI'}
          </span>
        )}
        {item.important && <Star size={14} className="fill-amber-400 text-amber-500" aria-label="Marked important" />}
        {item.at !== null && (
          <button type="button" onClick={() => onOpen(item)} className="text-xs text-blue-700 hover:underline" title="Show this in the transcript">
            {clock(item.at)}
          </button>
        )}
        <div className="ml-auto flex items-center gap-1">
          {suggested && (
            <button type="button" onClick={() => void change({ status: 'accepted' })} aria-label="Accept" title="Accept"
              className="rounded bg-emerald-600 p-1 text-white hover:bg-emerald-700"><Check size={14} /></button>
          )}
          {!suggested && closable && (
            <button type="button" onClick={() => void change({ status: done ? 'accepted' : 'done' })}
              className="flex items-center gap-1 rounded border border-gray-300 px-1.5 py-0.5 text-xs text-gray-700 hover:bg-gray-100">
              {done ? <><RotateCcw size={12} /> Reopen</> : <><Check size={12} /> Done</>}
            </button>
          )}
          {!suggested && (
            <button type="button" onClick={() => setPart(part === null ? '' : null)} aria-label="Break down" title="Break down into smaller items"
              className="rounded p-1 text-gray-500 hover:bg-gray-200 hover:text-gray-900"><ListTree size={14} /></button>
          )}
          <button type="button" onClick={() => void dismiss()} aria-label="Dismiss" title="Dismiss"
            className="rounded p-1 text-gray-500 hover:bg-gray-200 hover:text-gray-900"><X size={14} /></button>
        </div>
      </div>

      {item.part_of && depth === 0 && <p className="mt-1 truncate text-xs text-gray-600" title={item.part_of}>Part of: {item.part_of}</p>}
      {text === null ? (
        <button type="button" onClick={() => setText(item.text)} title="Edit"
          className={`mt-1.5 block w-full break-words text-left text-gray-900 ${done ? 'line-through opacity-60' : ''}`}>{item.text}</button>
      ) : (
        <textarea
          autoFocus aria-label="Text" value={text} rows={3} maxLength={1000}
          onChange={(e) => setText(e.target.value)} onBlur={saveText}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); e.currentTarget.blur(); }
            if (e.key === 'Escape') setText(null);
          }}
          className="mt-1.5 w-full resize-none rounded border border-gray-300 p-1.5"
        />
      )}

      <div className="-ml-1 mt-1 flex flex-wrap items-center gap-x-1 text-gray-600">
        <select aria-label="Owner" value={item.owner_key} className={field}
          onChange={(e) => void change(accepting(item, { owner_key: e.target.value }))}>
          <option value="">No owner</option>
          {item.owner_key && !speakers.some((s) => `speaker:${s.speaker}` === item.owner_key)
            && !people.some((p) => `person:${p.id}` === item.owner_key) && <option value={item.owner_key}>{item.owner}</option>}
          {speakers.map((s) => <option key={s.speaker} value={`speaker:${s.speaker}`}>{s.name ?? s.speaker}</option>)}
          {people.filter((p) => !speakers.some((s) => s.person_id === p.id)).map((p) => (
            <option key={p.id} value={`person:${p.id}`}>{p.name}</option>
          ))}
        </select>
        {pickingDate ? (
          <input type="date" autoFocus aria-label="Due date" defaultValue={item.due ?? ''} className={field}
            onKeyDown={(e) => { if (e.key === 'Enter') e.currentTarget.blur(); if (e.key === 'Escape') setPickingDate(false); }}
            onBlur={(e) => {
              setPickingDate(false);
              if (e.target.value !== (item.due ?? '')) void change(accepting(item, { due: e.target.value || null }));
            }} />
        ) : (
          <button type="button" onClick={() => setPickingDate(true)} className={`${field} ${due?.late && !done ? 'font-semibold text-red-700' : ''}`}
            title={item.due_said ? `Said: "${item.due_said}"` : 'Set a due date'}>
            {due?.text ?? (item.due_said ? `Due "${item.due_said}"` : 'No due date')}
          </button>
        )}
        {projects.length > 0 && (
          <select aria-label="Project" value={item.project_id ?? ''} className={field}
            onChange={(e) => void change(accepting(item, { project_id: e.target.value ? Number(e.target.value) : null }))}>
            <option value="">{item.project_id === null || !item.meeting_id ? 'No project' : 'Same as meeting'}</option>
            {projects.map((p) => <option key={p.id} value={p.id}>{optionLabel(p)}</option>)}
          </select>
        )}
        {item.mentions >= 2 && <span className="px-1 text-xs">Came up {item.mentions} times</span>}
      </div>

      {part !== null && (
        <form className="mt-2 flex gap-2" onSubmit={(e) => { e.preventDefault(); void addPart(); }}>
          <input autoFocus aria-label="Smaller item" placeholder="Smaller item" value={part} maxLength={300} onChange={(e) => setPart(e.target.value)}
            onKeyDown={(e) => { if (e.key === 'Escape') setPart(null); }} className="min-w-0 flex-1 rounded border border-gray-300 bg-white px-2 py-1" />
          <button type="submit" disabled={!part.trim()} className="rounded bg-gray-900 px-2 text-white disabled:opacity-50">Add</button>
          <button type="button" onClick={() => setPart(null)} className="px-1 text-gray-600">Close</button>
        </form>
      )}

      {showMeeting && !item.meeting_id && (
        <p className="mt-1 truncate text-xs text-gray-500">{item.project && `${item.project}, `}added {shortDate(new Date(item.meeting_date))}</p>
      )}
      {showMeeting && item.meeting_id && (
        <button type="button" onClick={() => onOpen(item)} className="mt-1 block max-w-full truncate text-left text-xs text-gray-500 hover:underline">
          {item.project && `${item.project}, `}{item.meeting_title}, {shortDate(new Date(item.meeting_date))}
        </button>
      )}
    </li>
  );
}
