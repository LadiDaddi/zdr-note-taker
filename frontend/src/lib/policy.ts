import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';

/** What the organization decided. The app enforces it; the interface only explains it. */
export interface Policy {
  managed: boolean;
  problem: string | null;
  disable_recording: boolean;
  disable_system_audio: boolean;
  disable_dictation: boolean;
  disable_dictation_history: boolean;
  disable_ai: boolean;
  disable_import: boolean;
  disable_export: boolean;
  disable_update_check: boolean;
  require_name_removal: boolean;
  require_acknowledgment: boolean;
  acknowledgment_text: string;
  notes_folder: string;
  retention_days: number;
  prevent_deletion: boolean;
}

let loading: Promise<Policy> | null = null;
export const getPolicy = () => (loading ??= invoke<Policy>('get_policy'));

export function usePolicy(): Policy | null {
  const [policy, setPolicy] = useState<Policy | null>(null);
  useEffect(() => { getPolicy().then(setPolicy).catch((e) => console.error('Policy was not read:', e)); }, []);
  return policy;
}

const DEFAULT_TEXT = 'Everyone in this meeting knows that it is being transcribed, and any consent that is needed was given.';

type Ask = (text: string) => Promise<boolean>;
let ask: Ask | null = null;
/** The dialog registers itself here. */
export const answerWith = (dialog: Ask | null) => { ask = dialog; };

/** Before a recording, if the organization asks for it. */
export async function acknowledged(): Promise<void> {
  const policy = await getPolicy();
  if (!policy.require_acknowledgment || policy.disable_recording) return;
  if (!ask || !(await ask(policy.acknowledgment_text || DEFAULT_TEXT))) throw new Error('Recording was not started.');
  await invoke('acknowledge_recording');
}
