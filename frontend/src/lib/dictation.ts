import { useCallback, useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { toast } from 'sonner';

export interface Replacement { heard: string; write: string }
export type Style = 'formal' | 'casual' | 'very_casual' | 'excited';
export type Place = 'messages' | 'work' | 'email' | 'other';
export interface Settings {
  enabled: boolean;
  remove_fillers: boolean;
  replacements: Replacement[];
  styles: Record<Place, Style>;
  keep_days: number;
}
export interface Status { settings: Settings; wayland: boolean; unsupported: string | null; problem: string | null }
export interface Entry { id: number; at: string; text: string }

export function useDictation() {
  const [status, setStatus] = useState<Status | null>(null);
  const load = useCallback(async () => {
    try {
      setStatus(await invoke<Status>('get_dictation'));
    } catch (error) {
      toast.error('Could not load dictation settings', { description: String(error) });
    }
  }, []);
  useEffect(() => { void load(); }, [load]);

  const save = useCallback(async (change: Partial<Settings>): Promise<boolean> => {
    let saved = true;
    try {
      // Read again, so a change made on another page is not undone.
      const { settings } = await invoke<Status>('get_dictation');
      await invoke('set_dictation', { settings: { ...settings, ...change } });
    } catch (error) {
      saved = false;
      toast.error('Could not change dictation', { description: String(error) });
    }
    await load();
    return saved;
  }, [load]);
  return { status, save };
}

/** "Today", "Yesterday" or the date, newest first. */
export function byDay(entries: Entry[], now = new Date()): { day: string; entries: Entry[] }[] {
  const yesterday = new Date(now);
  yesterday.setDate(now.getDate() - 1);
  const days: { day: string; entries: Entry[] }[] = [];
  for (const entry of entries) {
    const at = new Date(entry.at);
    const day = at.toDateString() === now.toDateString() ? 'Today'
      : at.toDateString() === yesterday.toDateString() ? 'Yesterday'
        : at.toLocaleDateString(undefined, { weekday: 'long', month: 'long', day: 'numeric' });
    if (days.at(-1)?.day === day) days.at(-1)!.entries.push(entry);
    else days.push({ day, entries: [entry] });
  }
  return days;
}

export const matches = (text: string, search: string) =>
  search.toLowerCase().split(/\s+/).every((word) => text.toLowerCase().includes(word));

/** The first line that says something. */
export const noteTitle = (text: string) => text.split('\n').map((line) => line.replace(/^[#\s]+/, '').trim()).find(Boolean) ?? 'Empty note';
