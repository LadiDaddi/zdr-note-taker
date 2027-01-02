"use client";

import { useCallback, useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { FolderOpen } from 'lucide-react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { Switch } from '@/components/ui/switch';
import { usePolicy } from '@/lib/policy';

interface NotesSetting {
  enabled: boolean;
  folder: string;
  synced: string | null;
  problem: string | null;
}

export function NotesFolderSetting() {
  const policy = usePolicy();
  const [setting, setSetting] = useState<NotesSetting | null>(null);
  const [confirming, setConfirming] = useState(false);

  const load = useCallback(() => {
    invoke<NotesSetting>('get_notes_setting').then(setSetting)
      .catch((error) => toast.error('Could not load the notes folder', { description: String(error) }));
  }, []);
  useEffect(load, [load]);

  const run = async (command: string, args?: Record<string, unknown>) => {
    try {
      return await invoke<unknown>(command, args);
    } catch (error) {
      toast.error('That did not work', { description: String(error) });
      return undefined;
    } finally {
      load();
    }
  };

  const change = async (toPrivate: boolean) => {
    const moved = await run('change_notes_folder', { private: toPrivate });
    if (typeof moved === 'number') toast.success('Notes folder changed', { description: `${moved} notes moved.` });
  };

  const remove = async () => {
    setConfirming(false);
    if (await run('delete_note_files') !== undefined) toast.success('Markdown files deleted');
  };

  if (!setting) return null;
  const fixed = Boolean(policy?.notes_folder);
  const off = Boolean(policy?.disable_export);
  return (
    <div className="p-4 border rounded-lg bg-gray-50 text-sm text-gray-600 space-y-3">
      <div className="flex items-center justify-between gap-4">
        <div className="font-medium text-gray-900">Save Markdown notes</div>
        <Switch aria-label="Save Markdown notes" checked={setting.enabled && !off} disabled={off} onCheckedChange={(on) => run('set_notes_enabled', { on })} />
      </div>
      <p>
        {off ? 'Your organization turned this off.' : 'Each meeting is also saved as one .md file. These files are not encrypted, so other programs such as Obsidian can read them.'}
      </p>
      {setting.synced && (
        <p role="status" className="rounded-md border border-amber-300 bg-amber-50 p-3 text-gray-700">
          {setting.synced} copies this folder to the cloud, including your notes.
        </p>
      )}
      {setting.problem && !off && <p role="alert" className="rounded-md border border-red-300 bg-red-50 p-3 text-gray-700">{setting.problem}</p>}
      <div className="text-xs break-all font-mono">{setting.folder}</div>
      <div className="flex flex-wrap gap-2">
        {!fixed && !off && <Button variant="outline" size="sm" onClick={() => change(false)}>Change folder</Button>}
        {!fixed && !off && setting.synced && <Button variant="outline" size="sm" onClick={() => change(true)}>Move to a private folder</Button>}
        <Button variant="outline" size="sm" onClick={() => run('open_notes_folder')}><FolderOpen />Open folder</Button>
        {!policy?.prevent_deletion && !confirming && <Button variant="outline" size="sm" onClick={() => setConfirming(true)}>Delete all Markdown files</Button>}
      </div>
      {confirming && (
        <div className="space-y-3 rounded-md border border-amber-300 bg-amber-50 p-4 text-gray-700">
          <p>This deletes the files this app wrote, with anything you added to them, and turns Markdown notes off. Meetings stay in the app. Copies elsewhere, such as in a cloud service, stay.</p>
          <div className="flex gap-2">
            <Button variant="destructive" size="sm" onClick={remove}>Delete files</Button>
            <Button variant="outline" size="sm" onClick={() => setConfirming(false)}>Cancel</Button>
          </div>
        </div>
      )}
    </div>
  );
}
