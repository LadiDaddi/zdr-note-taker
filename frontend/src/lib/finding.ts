import { useSyncExternalStore } from 'react';
import { Channel, invoke } from '@tauri-apps/api/core';

export interface Finding {
  meetingId: string;
  done: number;
  total: number;
}

// Kept outside any page, so finding items goes on, and stays visible, while the user looks elsewhere.
let current: Finding | null = null;
const listeners = new Set<() => void>();

function set(next: Finding | null) {
  current = next;
  listeners.forEach((listener) => listener());
}

const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => void listeners.delete(listener);
};

export const useFinding = () => useSyncExternalStore(subscribe, () => current, () => null);

/** Suggest items for a meeting. Does nothing while another meeting is being read. */
export async function findItems(meetingId: string) {
  if (current) return;
  set({ meetingId, done: 0, total: 0 });
  const onProgress = new Channel<[number, number]>();
  onProgress.onmessage = ([done, total]) => { if (current) set({ meetingId, done, total }); };
  try {
    await invoke('tag_meeting', { meetingId, onProgress });
  } finally {
    set(null);
  }
}
