"use client";

import { Button } from '@/components/ui/button';
import { ButtonGroup } from '@/components/ui/button-group';
import { Copy, ListChecks, MessageCircle, NotebookPen } from 'lucide-react';
import { RecordMenu } from './RecordMenu';
import Analytics from '@/lib/analytics';


interface TranscriptButtonGroupProps {
  transcriptCount: number;
  onCopyTranscript: () => void;
  meetingId?: string;
  onAsk?: () => void;
  onItems?: () => void;
  onNotes?: () => void;
  itemCount?: number;
}


export function TranscriptButtonGroup({
  transcriptCount,
  onCopyTranscript,
  meetingId,
  onAsk,
  onItems,
  onNotes,
  itemCount = 0,
}: TranscriptButtonGroupProps) {
  return (
    <div className="flex items-center justify-center w-full gap-2">
      <ButtonGroup>
        <Button
          variant="outline"
          size="sm"
          className="px-2 @[22rem]:px-3"
          onClick={() => {
            Analytics.trackButtonClick('copy_transcript', 'meeting_details');
            onCopyTranscript();
          }}
          disabled={transcriptCount === 0}
          title={transcriptCount === 0 ? 'No transcript available' : 'Copy Transcript'}
        >
          <Copy />
          <span className="hidden @[22rem]:inline">Copy</span>
        </Button>
        {meetingId && <RecordMenu meetingId={meetingId} />}
      </ButtonGroup>
      {onItems && (
        <Button size="sm" onClick={onItems} disabled={transcriptCount === 0}>
          <ListChecks />
          Items{itemCount > 0 && ` (${itemCount})`}
        </Button>
      )}
      {onNotes && (
        <Button size="sm" onClick={onNotes} aria-label="Notes" title="Your own notes">
          <NotebookPen />
          <span className="hidden @[26rem]:inline">Notes</span>
        </Button>
      )}
      {onAsk && (
        <Button size="sm" onClick={onAsk} disabled={transcriptCount === 0}>
          <MessageCircle />
          Ask
        </Button>
      )}
    </div>
  );
}
