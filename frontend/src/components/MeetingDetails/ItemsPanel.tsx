"use client";

import { useCallback, useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { Copy, Mail, Sparkles } from 'lucide-react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { AddItem } from '@/components/Items/AddItem';
import { ItemCard } from '@/components/Items/ItemCard';
import { ModelGate } from '@/components/Items/ModelGate';
import { SpeakerNames } from '@/components/Items/SpeakerNames';
import { findItems, useFinding } from '@/lib/finding';
import { carriedLabel, Item, MeetingItems, Person } from '@/lib/items';
import { nestItems, Project } from '@/lib/projects';
import { usePolicy } from '@/lib/policy';

/** What came up in this meeting, and what is still open from earlier ones. */
export function ItemsPanel({ meetingId, data, people, projects, autoStart, onChanged, onLine, onElsewhere }: {
  meetingId: string;
  data: MeetingItems | null;
  people: Person[];
  projects: Project[];
  autoStart: boolean;
  onChanged: () => void;
  onLine: (lineId: string) => void;
  onElsewhere: (item: Item) => void;
}) {
  const finding = useFinding();
  const policy = usePolicy();
  const [error, setError] = useState<string | null>(null);
  const here = finding?.meetingId === meetingId;

  const find = useCallback(() => {
    setError(null);
    findItems(meetingId).catch((e) => setError(String(e)));
  }, [meetingId]);

  // Suggestions are saved together at the end, so refresh when a run finishes.
  const running = Boolean(here);
  useEffect(() => { onChanged(); }, [running, onChanged]);

  const start = autoStart && policy?.disable_ai === false && data?.tagged === false;
  // Straight after a recording, suggestions start by themselves if the model is already here.
  useEffect(() => {
    if (!start) return;
    invoke<{ ready: boolean }>('answer_model_status').then((s) => { if (s.ready) find(); }).catch(() => {});
    // Once per visit, not on every refresh.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [start]);

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(await invoke<string>('get_recap', { meetingId }));
      toast.success('Recap copied');
    } catch (e) {
      toast.error(String(e));
    }
  };
  const email = async () => {
    try {
      const text = await invoke<string>('get_recap', { meetingId });
      if (!(await invoke<boolean>('draft_recap_email', { meetingId }))) {
        await navigator.clipboard.writeText(text);
        toast('The recap is too long to fill in automatically', { description: 'It is copied. Paste it into the draft.' });
      }
    } catch (e) {
      toast.error(String(e));
    }
  };

  const items = data?.items ?? [];
  const suggested = items.filter((i) => i.status === 'suggested');
  const confirmed = items.filter((i) => i.status !== 'suggested');
  const card = (item: Item, elsewhere = false, depth = 0) => (
    <ItemCard key={item.id} item={item} speakers={elsewhere ? [] : data?.speakers} people={people} projects={projects}
      showMeeting={elsewhere} depth={depth} onChanged={onChanged}
      onOpen={(i) => (elsewhere ? i.meeting_id && onElsewhere(i) : i.line_id && onLine(i.line_id))} />
  );
  const heading = 'mb-2 text-xs font-semibold uppercase tracking-wide text-gray-500';

  return (
    <div className="flex-1 space-y-5 overflow-y-auto p-4 text-sm">
      <AddItem meetingId={meetingId} onAdded={onChanged} />
      {data && data.carried.length > 0 && (
        <details open={suggested.length === 0} className="rounded-lg border border-amber-300 bg-amber-50 p-3">
          <summary className="cursor-pointer font-medium text-amber-900">{carriedLabel(data.carried)}</summary>
          <ul className="mt-2 space-y-2">{data.carried.map((i) => card(i, true))}</ul>
        </details>
      )}

      {suggested.length > 0 && (
        <section>
          <h3 className={heading}>Suggested: accept or fix</h3>
          <ul className="space-y-2">{suggested.map((i) => card(i))}</ul>
        </section>
      )}
      <SpeakerNames meetingId={meetingId} speakers={data?.speakers ?? []} people={people} onChanged={onChanged} />

      {confirmed.length > 0 && (
        <section>
          <h3 className={heading}>Confirmed</h3>
          <ul className="space-y-2">{nestItems(confirmed).map(({ item, depth }) => card(item, false, depth))}</ul>
          {!policy?.disable_export && <div className="mt-3 flex flex-wrap gap-2">
            <Button size="sm" variant="outline" onClick={() => void copy()}><Copy /> Copy recap</Button>
            <Button size="sm" variant="outline" onClick={() => void email()}><Mail /> Draft email</Button>
          </div>}
        </section>
      )}

      {here ? (
        <div className="space-y-2">
          <p className="text-gray-600" aria-live="polite">
            {finding.total > 0 ? `Reading the meeting, ${Math.round((100 * finding.done) / finding.total)}% done…` : 'Starting the model…'}
          </p>
          <Button size="sm" variant="outline" onClick={() => void invoke('stop_asking')}>Stop</Button>
        </div>
      ) : policy?.disable_ai ? (
        <p className="text-gray-600">Your organization turned off AI suggestions. You can still add items yourself.</p>
      ) : (
        <ModelGate>
          <div className="space-y-2">
            {data && !data.tagged && items.length === 0 && (
              <p className="text-gray-600">
                Finds actions, decisions, follow-ups, open questions, risks, commitments and FYIs. Nothing counts until you
                accept it. A long meeting can take several minutes.
              </p>
            )}
            {data?.tagged && items.length === 0 && <p className="text-gray-600">Nothing found in this meeting.</p>}
            {finding && <p className="text-gray-600">Another meeting is being read. This one can start after it.</p>}
            <Button size="sm" disabled={!!finding} variant={data?.tagged ? 'outline' : 'default'} onClick={() => find()}>
              <Sparkles /> {data?.tagged ? 'Find again' : 'Find items'}
            </Button>
          </div>
        </ModelGate>
      )}
      {error && <p role="alert" className="text-red-600">{error}</p>}
      <p className="text-xs text-gray-500">To turn a transcript line into an item, use the + beside it.</p>
    </div>
  );
}
