'use client';

import { useCallback, useEffect, useRef, useState } from 'react';
import { Channel, invoke } from '@tauri-apps/api/core';
import { Button } from '@/components/ui/button';
import { Answer, Source } from './Answer';
import { ModelGate } from './ModelGate';

interface Exchange {
  question: string;
  answer: string;
  sources: Source[];
  error?: string;
}

type Reply = { sources: Source[] } | { text: string };

/** Questions answered on this computer. Nothing here is saved. */
export function AskBox({ command, args, hint, waiting, onTime, onSource }: {
  command: 'ask_meeting' | 'ask_all_meetings';
  args: Record<string, unknown>;
  hint: string;
  waiting: string;
  onTime?: (seconds: number) => void;
  onSource: (source: Source) => void;
}) {
  const [question, setQuestion] = useState('');
  const [exchanges, setExchanges] = useState<Exchange[]>([]);
  const [busy, setBusy] = useState(false);
  const asking = useRef(false);
  const end = useRef<HTMLDivElement>(null);

  // Leaving stops this answer, but not items being found for a meeting.
  useEffect(() => () => {
    if (asking.current) void invoke('stop_asking');
  }, []);

  useEffect(() => {
    end.current?.scrollIntoView({ block: 'end' });
  }, [exchanges]);

  const ask = useCallback(async () => {
    const asked = question.trim();
    if (!asked || asking.current) return;
    asking.current = true;
    setBusy(true);
    setQuestion('');
    const history = exchanges.filter((x) => x.answer && !x.error).map((x) => ({ question: x.question, answer: x.answer }));
    setExchanges((all) => [...all, { question: asked, answer: '', sources: [] }]);
    const update = (change: (last: Exchange) => Exchange) =>
      setExchanges((all) => [...all.slice(0, -1), change(all[all.length - 1])]);
    const onReply = new Channel<Reply>();
    onReply.onmessage = (reply) => update((last) =>
      'sources' in reply ? { ...last, sources: reply.sources } : { ...last, answer: reply.text });
    try {
      await invoke(command, { ...args, question: asked, history, onReply });
    } catch (e) {
      update((last) => ({ ...last, error: String(e) }));
    }
    asking.current = false;
    setBusy(false);
  }, [question, command, args, exchanges]);

  return (
    <ModelGate>
      <div className="flex-1 space-y-4 overflow-y-auto p-4 text-sm" aria-live="polite">
        {exchanges.length === 0 && <p className="text-gray-500">{hint}</p>}
        {exchanges.map((exchange, index) => (
          <div key={index} className="space-y-1">
            <p className="font-medium text-gray-900">{exchange.question}</p>
            {exchange.answer && (
              <Answer text={exchange.answer} sources={exchange.sources} onTime={onTime} onSource={onSource} />
            )}
            {command === 'ask_meeting' && exchange.sources.length > 0 && (
              <p className="text-xs text-gray-500">
                This meeting is too long to read whole, so this uses its {exchange.sources.length} closest passages and can miss things.
              </p>
            )}
            {exchange.error && <p role="alert" className="text-red-600">{exchange.error}</p>}
            {busy && index === exchanges.length - 1 && !exchange.answer && <p className="text-gray-500">{waiting}</p>}
          </div>
        ))}
        <div ref={end} />
      </div>
      <div className="space-y-2 border-t border-gray-200 p-4">
        <textarea
          value={question}
          onChange={(e) => setQuestion(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && !e.shiftKey) {
              e.preventDefault();
              void ask();
            }
          }}
          rows={2}
          maxLength={2000}
          aria-label="Your question"
          placeholder="Your question"
          className="w-full resize-none rounded-md border border-gray-300 p-2 text-sm"
        />
        {busy ? (
          <Button variant="outline" onClick={() => void invoke('stop_asking')}>Stop</Button>
        ) : (
          <Button onClick={() => void ask()} disabled={!question.trim()}>Ask</Button>
        )}
      </div>
    </ModelGate>
  );
}
