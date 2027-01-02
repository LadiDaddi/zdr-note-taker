"use client";

import { useRouter } from 'next/navigation';
import { invoke } from '@tauri-apps/api/core';
import { toast } from 'sonner';
import { Button } from './ui/button';
import { Switch } from './ui/switch';
import { usePolicy } from '@/lib/policy';
import { Textarea } from './ui/textarea';
import { usePlatform } from '@/hooks/usePlatform';
import { useDictation } from '@/lib/dictation';

export function DictationSettings() {
  const policy = usePolicy();
  const platform = usePlatform();
  const router = useRouter();
  const { status, save } = useDictation();

  if (!status) return null;
  const { settings } = status;
  const key = platform === 'macos' ? 'right Command' : 'right Alt';

  const copyLast = async () => {
    const text = await invoke<string | null>('get_last_dictation');
    if (!text) return toast.info('Nothing dictated in the last 10 minutes');
    await navigator.clipboard.writeText(text);
    toast.success('Copied');
  };

  const card = 'rounded-lg border border-gray-200 bg-white p-6 space-y-3';
  return (
    <div className="space-y-6 text-sm text-gray-700">
      {status.unsupported && <p role="alert">{status.unsupported}</p>}
      <section className={card}>
        <div className="flex items-center justify-between gap-4">
          <h3 className="text-lg font-semibold text-gray-900">Dictate into any app</h3>
          <Switch aria-label="Dictation" checked={settings.enabled && !policy?.disable_dictation} disabled={!!status.unsupported || policy?.disable_dictation} onCheckedChange={(enabled) => save({ enabled })} />
        </div>
        {status.wayland ? (
          <p>
            Your desktop provides the keys. On Omarchy, hold right Alt and speak, or press Alt + Space to start and again to
            finish. Setup is in the README under Omarchy.
          </p>
        ) : (
          <ul className="list-disc space-y-1 pl-5">
            <li>Click where you want the text. Hold <strong>{key}</strong>, speak, and let go.</li>
            <li>To talk hands-free, double-tap {key}. Tap it once to finish. Esc cancels.</li>
          </ul>
        )}
        <p>Each dictation can last 5 minutes.</p>
        {platform === 'macos' && <p>macOS asks once for Accessibility access, so the app can type for you. Allow it, then try again.</p>}
        {status.problem && <p role="alert" className="text-red-700">{status.problem}</p>}
        <p>
          Your voice is never saved. The text is saved only if you turn that on under History. Names are not removed from dictation. It uses the microphone picked
          under Recordings, and pauses while a meeting is being recorded.
        </p>
      </section>

      <section className={card}>
        <h3 className="text-lg font-semibold text-gray-900">Try it</h3>
        <Textarea aria-label="Practice box" placeholder="Click here, then dictate" rows={3} />
        <p>If text did not land where you wanted, you can copy it for 10 minutes. This copy is kept in memory only.</p>
        <Button variant="outline" onClick={copyLast}>Copy last dictation</Button>
      </section>

      <section className={card}>
        <div className="flex items-center justify-between gap-4">
          <h3 className="text-lg font-semibold text-gray-900">Leave out “um” and “uh”</h3>
          <Switch aria-label="Leave out um and uh" checked={settings.remove_fillers} onCheckedChange={(remove_fillers) => save({ remove_fillers })} />
        </div>
      </section>

      <section className={card}>
        <h3 className="text-lg font-semibold text-gray-900">Style, dictionary and history</h3>
        <Button variant="outline" onClick={() => router.push('/dictation')}>Open Dictation</Button>
      </section>
    </div>
  );
}
