'use client';

import { ReactNode, useCallback, useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { Button } from '@/components/ui/button';

interface ModelStatus {
  ready: boolean;
  missing_mb: number;
}

/** Shows its contents once the Granite model is on this computer, and offers the download until then. */
export function ModelGate({ children }: { children: ReactNode }) {
  const [status, setStatus] = useState<ModelStatus | null>(null);
  const [percent, setPercent] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(() => {
    invoke<ModelStatus>('answer_model_status').then(setStatus).catch((e) => setError(String(e)));
  }, []);

  useEffect(() => {
    refresh();
    const unlisten = listen<number>('answer-model-progress', (event) => setPercent(event.payload));
    return () => void unlisten.then((stop) => stop());
  }, [refresh]);

  const download = async () => {
    setError(null);
    setPercent(0);
    try {
      await invoke('answer_model_download');
    } catch (e) {
      setError(String(e));
    }
    setPercent(null);
    refresh();
  };

  if (!status || status.ready) return <>{children}</>;
  return (
    <div className="space-y-3 p-4 text-sm text-gray-700">
      <p>This needs one more model, IBM Granite. It downloads once and runs on this computer.</p>
      <p>It uses about 4.5 to 6 GB of memory while working.</p>
      <Button onClick={() => void download()} disabled={percent !== null}>
        {percent !== null ? `Downloading ${percent}%` : `Download ${status.missing_mb} MB`}
      </Button>
      {error && <p role="alert" className="text-red-600">{error}</p>}
    </div>
  );
}
