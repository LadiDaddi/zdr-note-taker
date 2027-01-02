'use client';

import { clock, references } from '@/lib/items';

export interface Source { number: number; meeting_id: string; title: string; project?: string | null; date: string; line_id: string; at: number | null }

/** Answer text with its times and passage numbers as buttons. A number with no passage stays text. */
export function Answer({ text, sources, onTime, onSource }: {
  text: string;
  sources: Source[];
  onTime?: (seconds: number) => void;
  onSource: (source: Source) => void;
}) {
  const link = 'mx-0.5 rounded bg-blue-50 px-1 text-xs text-blue-700 hover:bg-blue-100';
  return (
    <p className="whitespace-pre-wrap text-gray-700">
      {references(text).map((part, i) => {
        if ('text' in part) return <span key={i}>{part.text}</span>;
        if ('time' in part) {
          return onTime
            ? <button type="button" key={i} className={link} onClick={() => onTime(part.time)}>{clock(part.time)}</button>
            : <span key={i}>[{clock(part.time)}]</span>;
        }
        const source = sources.find((s) => s.number === part.passage);
        return source ? (
          <button type="button" key={i} className={link} onClick={() => onSource(source)} title={source.project ? `${source.project}: ${source.title}` : source.title}>
            {source.date}{source.at !== null && ` ${clock(source.at)}`}
          </button>
        ) : <span key={i}>[{part.passage}]</span>;
      })}
    </p>
  );
}
