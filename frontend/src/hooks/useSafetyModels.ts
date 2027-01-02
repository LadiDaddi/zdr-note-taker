import { useCallback, useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

export interface SafetyModelsStatus {
  ready: boolean;
  total_mb: number;
  missing_mb: number;
}

/** The speaker and privacy models. Recording and import need both. */
export function useSafetyModels() {
  const [status, setStatus] = useState<SafetyModelsStatus | null>(null);
  const [percent, setPercent] = useState(0);
  const [downloading, setDownloading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    try {
      setStatus(await invoke<SafetyModelsStatus>('safety_models_status'));
    } catch (e) {
      setError(String(e));
    }
  }, []);

  useEffect(() => {
    void refresh();
    const unlisten = listen<number>('safety-models-progress', (event) => setPercent(event.payload));
    return () => { void unlisten.then((stop) => stop()); };
  }, [refresh]);

  const download = useCallback(async () => {
    setDownloading(true);
    setError(null);
    setPercent(0);
    try {
      await invoke('safety_models_download');
    } catch (e) {
      setError(String(e));
    }
    setDownloading(false);
    await refresh();
  }, [refresh]);

  return { status, percent, downloading, error, download };
}
