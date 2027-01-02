"use client";

import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { toast } from 'sonner';
import { Button } from './ui/button';
import { Switch } from './ui/switch';
import { useSidebar } from './Sidebar/SidebarProvider';
import { SafetyModelsDownload } from './SafetyModelsDownload';
import { DataSettings } from './DataSettings';
import { usePolicy } from '@/lib/policy';
import { useSafetyModels } from '@/hooks/useSafetyModels';
import { recoveryService } from '@/services/recoveryService';

interface CleanupReport {
  meetings: number;
  changed: number;
  file_problems: string[];
}

export function PrivacySettings() {
  const models = useSafetyModels();
  const policy = usePolicy();
  const { refetchMeetings } = useSidebar();
  const [removal, setRemoval] = useState(true);
  const [confirming, setConfirming] = useState(false);
  const [progress, setProgress] = useState<{ done: number; total: number } | null>(null);
  const [result, setResult] = useState<string | null>(null);

  useEffect(() => {
    invoke<boolean>('get_name_removal').then(setRemoval).catch(() => {});
    const unlisten = listen<{ done: number; total: number }>('cleanup-progress', (event) => setProgress(event.payload));
    return () => { void unlisten.then((stop) => stop()); };
  }, []);

  const changeRemoval = async (on: boolean) => {
    try {
      await invoke('set_name_removal', { on });
    } catch (error) {
      toast.error('Could not change this setting', { description: String(error) });
    }
    setRemoval(await invoke<boolean>('get_name_removal'));
  };

  const clean = async () => {
    setConfirming(false);
    setResult(null);
    setProgress({ done: 0, total: 0 });
    try {
      const report = await invoke<CleanupReport>('clean_saved_meetings');
      await recoveryService.clearAll();
      await refetchMeetings();
      setResult(
        `Checked ${report.meetings} meetings and changed ${report.changed}.` +
        (report.file_problems.length ? ` Files for ${report.file_problems.length} could not be fully cleaned. Close any open notes and run it again.` : '')
      );
    } catch (error) {
      toast.error('Could not clean saved meetings', { description: String(error) });
    }
    setProgress(null);
  };

  return (
    <div className="space-y-6 text-sm text-gray-700">
      <section className="rounded-lg border border-gray-200 bg-white p-6 space-y-3">
        <h3 className="text-lg font-semibold text-gray-900">Speaker and privacy models</h3>
        <p>Both run on this computer. Recording and importing are blocked until they are ready.</p>
        {models.status?.ready
          ? <p className="font-medium text-green-700">Ready</p>
          : <SafetyModelsDownload models={models} />}
      </section>

      <section className="rounded-lg border border-gray-200 bg-white p-6 space-y-3">
        <div className="flex items-center justify-between gap-4">
          <h3 className="text-lg font-semibold text-gray-900">Remove names and numbers from meetings</h3>
          <Switch aria-label="Remove names and numbers from meetings" checked={removal} disabled={policy?.require_name_removal} onCheckedChange={changeRemoval} />
        </div>
        {!removal && (
          <p role="status" className="rounded-md border border-amber-300 bg-amber-50 p-3">
            Off. New meetings are saved exactly as spoken, including names, phone numbers and account numbers.
          </p>
        )}
        <p>
          Detected names, emails, phone numbers, street addresses, birth dates, and ID, card and account numbers are
          replaced with labels such as [Name] before text is shown or saved. This does not apply to dictation.
        </p>
        <p>
          Common conditions and medicines are replaced when they are said about a person, such as &quot;she has diabetes&quot;.
          Many other health details are not detected.
        </p>
        <p>
          Kept: ordinary dates, cities, organizations and web addresses. Detection misses some personal information,
          so review notes before sharing them.
        </p>
      </section>

      <section className="rounded-lg border border-gray-200 bg-white p-6 space-y-3">
        <h3 className="text-lg font-semibold text-gray-900">Clean older meetings</h3>
        <p>Removes detected personal information and old AI summaries from meetings saved by earlier versions.</p>
        {confirming ? (
          <div className="space-y-3 rounded-md border border-amber-300 bg-amber-50 p-4">
            <p>
              This permanently changes saved meetings and deletes unsaved recovery data. It cannot be undone. Check
              first whether your organization must keep the originals.
            </p>
            <div className="flex gap-2">
              <Button variant="destructive" onClick={clean}>Clean permanently</Button>
              <Button variant="outline" onClick={() => setConfirming(false)}>Cancel</Button>
            </div>
          </div>
        ) : (
          <Button variant="outline" disabled={!removal || !models.status?.ready || progress !== null} onClick={() => setConfirming(true)}>
            {progress ? `Cleaning ${progress.done} of ${progress.total}` : 'Clean saved meetings'}
          </Button>
        )}
        {result && <p role="status">{result}</p>}
      </section>

      <DataSettings />
    </div>
  );
}
