"use client";

import { ReactNode, useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { toast } from 'sonner';
import { Button } from './ui/button';
import { useSidebar } from './Sidebar/SidebarProvider';
import { usePolicy } from '@/lib/policy';

interface Entry { id: number; at: string; event: string; meeting_id: string; detail: string }
interface Log { entries: Entry[]; total: number; unbroken: boolean }
interface Update { current: string; latest: string; newer: boolean; url: string }

const LIMITS = [0, 30, 90, 180, 365, 1095];
const limitName = (days: number) => (days === 0 ? 'Until I delete them' : days % 365 === 0 ? `${days / 365} year${days > 365 ? 's' : ''}` : `${days} days`);

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="rounded-lg border border-gray-200 bg-white p-6 space-y-3">
      <h3 className="text-lg font-semibold text-gray-900">{title}</h3>
      {children}
    </section>
  );
}

function Confirm({ text, action, onYes, onNo }: { text: string; action: string; onYes: () => void; onNo: () => void }) {
  return (
    <div className="space-y-3 rounded-md border border-amber-300 bg-amber-50 p-4">
      <p>{text}</p>
      <div className="flex gap-2">
        <Button variant="destructive" onClick={onYes}>{action}</Button>
        <Button variant="outline" onClick={onNo}>Cancel</Button>
      </div>
    </div>
  );
}

const fail = (error: unknown) => { toast.error('That did not work', { description: String(error) }); };

export function DataSettings() {
  const policy = usePolicy();
  const { refetchMeetings } = useSidebar();
  const [inStore, setInStore] = useState<boolean | null>(null);
  const [recoveryKey, setRecoveryKey] = useState<string | null>(null);
  const [limit, setLimit] = useState<{ days: number; effective: number } | null>(null);
  const [asked, setAsked] = useState<{ days: number; count: number } | null>(null);
  const [leftovers, setLeftovers] = useState(0);
  const [deletingLeftovers, setDeletingLeftovers] = useState(false);
  const [deletingAll, setDeletingAll] = useState(false);
  const [log, setLog] = useState<Log | null>(null);
  const [update, setUpdate] = useState<Update | null>(null);

  const load = () => {
    invoke<{ key_in_system_store: boolean }>('get_protection').then((p) => setInStore(p.key_in_system_store)).catch(fail);
    invoke<{ days: number; effective: number }>('get_retention').then(setLimit).catch(fail);
    invoke<number>('count_leftovers').then(setLeftovers).catch(fail);
  };
  useEffect(load, []);

  const applyLimit = async (days: number) => {
    setAsked(null);
    await invoke('set_retention', { days }).catch(fail);
    load();
    await refetchMeetings();
  };
  const chooseLimit = async (days: number) => {
    try {
      const count = days ? await invoke<number>('count_expired', { days }) : 0;
      if (count) setAsked({ days, count });
      else await applyLimit(days);
    } catch (error) {
      fail(error);
    }
  };
  const deleteAll = async () => {
    setDeletingAll(false);
    try {
      await invoke('delete_everything');
      toast.success('Everything that is not on hold was deleted');
    } catch (error) {
      fail(error);
    }
    load();
    await refetchMeetings();
  };

  return (
    <div className="mt-6 space-y-6 text-sm text-gray-700">
      {policy?.managed && (
        <p role="status" className="rounded-md border border-blue-200 bg-blue-50 p-3">
          {policy.problem ? `Your organization's settings could not be read, so several features are off. ${policy.problem}` : 'Your organization manages some of these settings.'}
        </p>
      )}

      <Section title="Encryption">
        <p>
          Meetings are encrypted on this computer. {inStore === true && 'The key is kept in your account\'s key store.'}
          {inStore === false && 'No key store was found, so the key is in a file that only your account can read. That protects less. Turn on full-disk encryption as well.'}
        </p>
        <p>Without the recovery key, meetings cannot be opened after a reset of your account or on another computer.</p>
        {recoveryKey ? (
          <>
            <p className="select-all break-all rounded-md border border-gray-300 bg-gray-50 p-3 font-mono">{recoveryKey}</p>
            <p>Keep it in a password manager. Anyone with this key and a copy of the database can read your meetings.</p>
            <Button variant="outline" onClick={() => setRecoveryKey(null)}>Hide</Button>
          </>
        ) : (
          <Button variant="outline" onClick={() => invoke<string>('get_recovery_key').then(setRecoveryKey).catch(fail)}>Show recovery key</Button>
        )}
      </Section>

      <Section title="Keep meetings and notes for">
        <select aria-label="Keep meetings for" className="rounded-md border border-gray-300 bg-white px-3 py-2"
          value={limit?.days ?? 0} disabled={!limit || policy?.prevent_deletion} onChange={(e) => void chooseLimit(Number(e.target.value))}>
          {[...new Set([...LIMITS, limit?.days ?? 0])].sort((a, b) => a - b).map((days) => <option key={days} value={days}>{limitName(days)}</option>)}
        </select>
        {policy?.prevent_deletion && <p>Your organization does not allow meetings to be deleted.</p>}
        {!policy?.prevent_deletion && limit && limit.effective !== limit.days && <p>Your organization&apos;s limit applies: {limitName(limit.effective)}.</p>}
        {asked && (
          <Confirm action="Delete and set limit" onNo={() => setAsked(null)} onYes={() => void applyLimit(asked.days)}
            text={`${asked.count} ${asked.count === 1 ? 'meeting or scratchpad note is' : 'meetings and scratchpad notes are'} older than that and will be deleted now, with their Markdown files. This cannot be undone.`} />
        )}
        <p>Older meetings are deleted with their items and Markdown files. So are scratchpad notes you have not changed for that long, and older dictations. Meetings on hold stay. Items you typed without a meeting also stay.</p>
      </Section>

      {leftovers > 0 && (
        <Section title="Files from earlier versions">
          <p>{leftovers} unencrypted transcript {leftovers === 1 ? 'folder is' : 'folders are'} still on this computer, because the contents did not match a saved meeting.</p>
          {deletingLeftovers
            ? <Confirm text="This may be the only copy of those transcripts. It cannot be undone." action="Delete files" onNo={() => setDeletingLeftovers(false)}
                onYes={() => { setDeletingLeftovers(false); void invoke('delete_leftovers').catch(fail).finally(load); }} />
            : <Button variant="outline" disabled={policy?.prevent_deletion} onClick={() => setDeletingLeftovers(true)}>Delete them</Button>}
        </Section>
      )}

      <Section title="Activity log">
        <p>What was recorded, changed, saved and deleted, without any meeting text. It helps you look back. It is not proof against someone who controls this computer.</p>
        {log && (
          <>
            {!log.unbroken && <p role="alert" className="rounded-md border border-red-300 bg-red-50 p-3">The log was changed outside the app.</p>}
            <ul className="max-h-64 overflow-auto rounded-md border border-gray-200 divide-y divide-gray-100">
              {log.entries.map((e) => (
                <li key={e.id} className="px-3 py-2">
                  <span className="text-gray-500">{new Date(e.at).toLocaleString()}</span> {e.event.replaceAll('_', ' ')} {e.detail}
                </li>
              ))}
            </ul>
            {log.total > log.entries.length && <p>Showing the latest {log.entries.length} of {log.total}. Save the log to see all.</p>}
          </>
        )}
        <div className="flex gap-2">
          <Button variant="outline" onClick={() => (log ? setLog(null) : invoke<Log>('get_activity').then(setLog).catch(fail))}>{log ? 'Hide' : 'Show log'}</Button>
          <Button variant="outline" onClick={() => invoke<boolean>('export_activity').then((saved) => { if (saved) toast.success('Log saved'); }).catch(fail)}>Save log</Button>
        </div>
      </Section>

      {!policy?.disable_update_check && (
        <Section title="Updates">
          <p>The app looks for a new version only when you click this. It asks GitHub and sends nothing about your meetings.</p>
          {update && (
            <p role="status">
              {update.newer ? `Version ${update.latest} is available. You have ${update.current}. Get it at ${update.url}` : `You have the latest version, ${update.current}.`}
            </p>
          )}
          <Button variant="outline" onClick={() => invoke<Update>('check_for_update').then(setUpdate).catch(fail)}>Check for updates</Button>
        </Section>
      )}

      {!policy?.prevent_deletion && (
        <Section title="Delete everything">
          <p>Deletes all meetings, items, projects, scratchpad notes, saved dictations, recovery text and the Markdown files this app wrote. If a meeting is on hold, nothing is deleted.</p>
          {deletingAll
            ? <Confirm text="This cannot be undone. Backups and cloud copies made by other programs are not reached." action="Delete everything" onYes={() => void deleteAll()} onNo={() => setDeletingAll(false)} />
            : <Button variant="destructive" onClick={() => setDeletingAll(true)}>Delete everything</Button>}
        </Section>
      )}
    </div>
  );
}
