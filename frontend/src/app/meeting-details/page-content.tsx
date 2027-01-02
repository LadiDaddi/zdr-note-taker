"use client";
import { useCallback, useEffect, useMemo, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { useRouter } from 'next/navigation';
import { motion } from 'framer-motion';
import { X } from 'lucide-react';
import { toast } from 'sonner';
import { usePolicy } from '@/lib/policy';
import { ProjectPicker } from '@/components/Items/ProjectPicker';
import { AskPanel } from '@/components/MeetingDetails/AskPanel';
import { ItemsPanel } from '@/components/MeetingDetails/ItemsPanel';
import { NotesPanel } from '@/components/MeetingDetails/NotesPanel';
import { TranscriptPanel } from '@/components/MeetingDetails/TranscriptPanel';
import { useCopyOperations } from '@/hooks/meeting-details/useCopyOperations';
import { usePeopleAndProjects } from '@/hooks/usePeopleAndProjects';
import { Item, MeetingItems, meetingLink } from '@/lib/items';
import type { TranscriptSegmentData } from '@/types';

type Panel = 'items' | 'notes' | 'ask';

export default function PageContent({
  meeting,
  onRefetchTranscripts,
  segments = [],
  hasMore,
  isLoadingMore,
  totalCount,
  loadedCount,
  onLoadMore,
  onLoadAll,
  line,
  fromRecording = false,
}: {
  meeting: any;
  onRefetchTranscripts?: () => Promise<void>;
  segments?: TranscriptSegmentData[];
  hasMore?: boolean;
  isLoadingMore?: boolean;
  totalCount?: number;
  loadedCount?: number;
  onLoadMore?: () => void;
  onLoadAll?: () => Promise<void>;
  /** Transcript line to open at */
  line?: string | null;
  fromRecording?: boolean;
}) {
  const router = useRouter();
  const [data, setData] = useState<MeetingItems | null>(null);
  const { people, projects } = usePeopleAndProjects();
  const [panel, setPanel] = useState<Panel | null>(fromRecording ? 'items' : null);
  const policy = usePolicy();
  const [asked, setAsked] = useState(false);
  const [wanted, setWanted] = useState<{ id: string } | { seconds: number } | null>(line ? { id: line } : null);

  const refresh = useCallback(() => {
    invoke<MeetingItems>('get_meeting_items', { meetingId: meeting.id }).then(setData)
      .catch((e) => toast.error(String(e)));
  }, [meeting.id]);
  useEffect(refresh, [refresh]);

  const names = useMemo(
    () => Object.fromEntries((data?.speakers ?? []).flatMap((s) => (s.name ? [[s.speaker, s.name]] : []))),
    [data],
  );
  const { handleCopyTranscript } = useCopyOperations({ meeting, meetingTitle: meeting.title, names });

  // Lines load a page at a time, so one further down has to be fetched before it can be shown.
  useEffect(() => { if (line) setWanted({ id: line }); }, [line]);
  const loaded = wanted && ('id' in wanted
    ? segments.some((s) => s.id === wanted.id)
    : (segments[segments.length - 1]?.timestamp ?? -1) > wanted.seconds);
  useEffect(() => {
    if (wanted && !loaded && hasMore) void onLoadAll?.();
  }, [wanted, loaded, hasMore, onLoadAll]);
  const targetId = !wanted ? undefined : 'id' in wanted ? wanted.id
    : loaded || !hasMore ? (segments.findLast((s) => Math.floor(s.timestamp) <= wanted.seconds) ?? segments[0])?.id : undefined;
  // `wanted` is a new object for every click, so clicking the same time again jumps again.
  const target = useMemo(() => (wanted && targetId ? { id: targetId } : null), [wanted, targetId]);

  const show = (next: Panel) => {
    setPanel(next);
    if (next === 'ask') setAsked(true);
  };
  const tag = useCallback(async (lineId: string) => {
    try {
      await invoke('add_item', { lineId, kind: 'action' });
      setPanel('items');
    } catch (e) {
      toast.error(String(e));
    }
    refresh();
  }, [refresh]);

  const waiting = (data?.items.filter((i) => i.status === 'suggested').length ?? 0) + (data?.carried.length ?? 0);
  const tab = (id: Panel, label: string) => (
    <button type="button" role="tab" aria-selected={panel === id} onClick={() => show(id)}
      className={`rounded px-2 py-1 text-sm font-medium ${panel === id ? 'bg-gray-200 text-gray-900' : 'text-gray-600 hover:bg-gray-100'}`}>
      {label}
    </button>
  );

  return (
    <motion.div
      initial={{ opacity: 0, y: 20 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.3, ease: 'easeOut' }}
      className="flex flex-col h-screen min-w-0 bg-gray-50"
    >
      <div className="flex flex-1 min-w-0 overflow-hidden">
        <TranscriptPanel
          transcripts={meeting.transcripts}
          onCopyTranscript={handleCopyTranscript}
          isRecording={false}
          disableAutoScroll={true}
          usePagination={true}
          segments={segments}
          hasMore={hasMore}
          isLoadingMore={isLoadingMore}
          totalCount={totalCount}
          loadedCount={loadedCount}
          onLoadMore={onLoadMore}
          meetingId={meeting.id}
          onRefetchTranscripts={onRefetchTranscripts}
          onAsk={panel || policy?.disable_ai ? undefined : () => show('ask')}
          onItems={panel ? undefined : () => show('items')}
          onNotes={panel ? undefined : () => show('notes')}
          itemCount={waiting}
          names={names}
          target={target}
          onTag={tag}
        >
          <ProjectPicker meetingId={meeting.id} projectId={data?.project_id ?? null} projects={projects} onChanged={refresh} />
        </TranscriptPanel>
        {(panel || asked) && (
          <aside className={`${panel ? 'flex' : 'hidden'} h-full w-96 max-w-[55%] shrink-0 flex-col border-l border-gray-200 bg-white`}>
            <div className="flex items-center gap-1 border-b border-gray-200 p-3" role="tablist">
              {tab('items', 'Items')}
              {tab('notes', 'Notes')}
              {tab('ask', 'Ask')}
              <button type="button" onClick={() => setPanel(null)} aria-label="Close" className="ml-auto rounded p-1 text-gray-600 hover:bg-gray-100">
                <X size={18} />
              </button>
            </div>
            {panel === 'items' && (
              <ItemsPanel meetingId={meeting.id} data={data} people={people} projects={projects} autoStart={fromRecording}
                onChanged={refresh} onLine={(id) => setWanted({ id })}
                onElsewhere={(item: Item) => router.push(meetingLink(item.meeting_id, item.line_id))} />
            )}
            {panel === 'notes' && <NotesPanel meetingId={meeting.id} />}
            {/* Kept while hidden, so the conversation is still there on the way back. */}
            {asked && (
              <div className={`${panel === 'ask' ? 'flex' : 'hidden'} min-h-0 flex-1 flex-col`}>
                <AskPanel meetingId={meeting.id} shown={panel === 'ask'} onTime={(seconds) => setWanted({ seconds })} onLine={(id) => setWanted({ id })} onNote={() => setPanel('notes')} />
              </div>
            )}
          </aside>
        )}
      </div>
    </motion.div>
  );
}
