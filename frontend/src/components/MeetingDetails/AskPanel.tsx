"use client";

import { useEffect, useMemo } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { AskBox } from '@/components/Items/AskBox';

const HINT = 'For example: What did we decide? What did I mark as important? How many times did we say budget? '
  + 'Your notes and items count too. Answers can be wrong, so click a time to check it against the transcript. '
  + 'The meeting is being read now, so the first answer comes sooner. A long meeting can still take minutes. '
  + 'Questions and answers are not saved.';

/** Questions about one meeting. */
export function AskPanel({ meetingId, shown, onTime, onLine, onNote }: {
  meetingId: string;
  shown: boolean;
  onTime: (seconds: number) => void;
  onLine: (lineId: string) => void;
  onNote: () => void;
}) {
  const args = useMemo(() => ({ meetingId }), [meetingId]);
  // Read the meeting while the user is still typing the question.
  useEffect(() => {
    if (!shown) return;
    invoke('prepare_meeting', { meetingId }).catch((e) => console.warn('Could not read ahead:', e));
    return () => void invoke('stop_preparing');
  }, [meetingId, shown]);
  return (
    <AskBox command="ask_meeting" args={args} hint={HINT} waiting="Reading the meeting…"
      onTime={onTime} onSource={(source) => (source.line_id ? onLine(source.line_id) : onNote())} />
  );
}
