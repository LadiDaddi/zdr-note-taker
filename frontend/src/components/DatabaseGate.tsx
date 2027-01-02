"use client";

import { ReactNode, useCallback, useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';

/** Shows the app only when its database is open, or when there is none yet. */
export function DatabaseGate({ children }: { children: ReactNode }) {
  const [reason, setReason] = useState<string | null | undefined>(undefined);
  const [key, setKey] = useState('');
  const [busy, setBusy] = useState(false);
  const [confirming, setConfirming] = useState(false);

  const check = useCallback(async () => {
    try {
      setReason((await invoke<{ reason: string | null }>('get_database_lock')).reason);
    } catch (error) {
      setReason(String(error));
    }
  }, []);
  useEffect(() => { void check(); }, [check]);

  const run = async (command: string, args?: Record<string, unknown>) => {
    setBusy(true);
    try {
      await invoke(command, args);
      setReason(null);
    } catch (error) {
      setReason(String(error));
    }
    setBusy(false);
  };

  if (reason === undefined) return null;
  if (reason === null) return <>{children}</>;
  return (
    <main className="flex min-h-screen items-center justify-center bg-gray-50 p-6">
      <div className="w-full max-w-lg space-y-5 rounded-lg border border-gray-200 bg-white p-8 text-sm text-gray-700">
        <h1 className="text-xl font-semibold text-gray-900">Your meetings are locked</h1>
        <p role="alert">{reason}</p>
        <Button variant="outline" disabled={busy} onClick={() => run('unlock_database', { recoveryKey: null })}>Try again</Button>
        <form className="space-y-2" onSubmit={(e) => { e.preventDefault(); void run('unlock_database', { recoveryKey: key }); }}>
          <label htmlFor="recovery-key" className="font-medium text-gray-900">Recovery key</label>
          <Input id="recovery-key" value={key} onChange={(e) => setKey(e.target.value)} autoComplete="off" spellCheck={false} />
          <Button type="submit" disabled={busy || !key.trim()}>Unlock</Button>
        </form>
        {confirming ? (
          <div className="space-y-3 rounded-md border border-amber-300 bg-amber-50 p-4">
            <p>The app starts empty. The locked file is kept in the app&apos;s data folder, but only the recovery key can open it.</p>
            <div className="flex gap-2">
              <Button variant="destructive" disabled={busy} onClick={() => run('start_over')}>Start empty</Button>
              <Button variant="outline" onClick={() => setConfirming(false)}>Cancel</Button>
            </div>
          </div>
        ) : (
          <button type="button" className="text-gray-600 underline" onClick={() => setConfirming(true)}>I do not have the key</button>
        )}
      </div>
    </main>
  );
}
