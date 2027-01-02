"use client";

import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { Download, Lock, LockOpen } from 'lucide-react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { usePolicy } from '@/lib/policy';

/** Keep a meeting from being deleted, and save it as a record. */
export function RecordMenu({ meetingId }: { meetingId: string }) {
  const policy = usePolicy();
  const [held, setHeld] = useState(false);

  useEffect(() => {
    invoke<boolean>('get_hold', { meetingId }).then(setHeld).catch((e) => toast.error(String(e)));
  }, [meetingId]);

  const hold = async () => {
    try {
      await invoke('set_hold', { meetingId, on: !held });
      setHeld(!held);
      toast.success(held ? 'This meeting can be deleted again' : 'This meeting cannot be deleted until you release it');
    } catch (error) {
      toast.error('Could not change the hold', { description: String(error) });
    }
  };

  const save = async () => {
    try {
      if (await invoke<boolean>('export_record', { meetingId })) {
        toast.success('Record saved', { description: 'That file is not encrypted.' });
      }
    } catch (error) {
      toast.error('Could not save the record', { description: String(error) });
    }
  };

  const Icon = held ? Lock : LockOpen;
  return (
    <>
      <Button size="sm" variant="outline" className="px-2" onClick={hold} aria-pressed={held}
        aria-label={held ? 'Release hold' : 'Hold this meeting'}
        title={held ? 'On hold: it cannot be deleted. Click to release.' : 'Hold: keep this meeting from being deleted'}>
        <Icon className={held ? 'text-amber-700' : ''} />
      </Button>
      {!policy?.disable_export && (
        <Button size="sm" variant="outline" className="px-2" onClick={save} aria-label="Save record" title="Save the transcript, items and history as a file">
          <Download />
        </Button>
      )}
    </>
  );
}
