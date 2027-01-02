"use client";

import type { Place, Settings, Style } from '@/lib/dictation';

const PLACES: [Place, string, string][] = [
  ['messages', 'Personal messages', 'WhatsApp, Signal, Telegram, Discord, Messages'],
  ['work', 'Work messages', 'Teams, Slack, Zoom, Webex'],
  ['email', 'Email', 'Outlook, Apple Mail, Thunderbird, Gmail'],
  ['other', 'Everything else', 'Word, notes, browsers and all other apps'],
];
const STYLES: [Style, string, string][] = [
  ['formal', 'Formal', 'So, are you free Friday? I can book the room.'],
  ['casual', 'Casual', 'So are you free Friday? I can book the room'],
  ['very_casual', 'Very casual', 'so are you free friday? i can book the room'],
  ['excited', 'Excited', 'So, are you free Friday? I can book the room!'],
];

export function Styles({ settings, save, wayland, mac }: { settings: Settings; save: (change: Partial<Settings>) => Promise<boolean>; wayland: boolean; mac: boolean }) {
  return (
    <div className="space-y-6 pt-2 text-sm text-gray-700">
      <p>A style changes capital letters and punctuation, never your words. Your dictionary&apos;s spelling always wins. Made for English.</p>
      {wayland && <p role="status">Your desktop does not tell the app which window is active, so only &quot;Everything else&quot; applies.</p>}
      {mac && <p role="status">Websites in a browser count as &quot;Everything else&quot; on a Mac.</p>}
      {PLACES.filter(([place]) => !wayland || place === 'other').map(([place, name, apps]) => (
        <fieldset key={place}>
          <legend className="font-semibold text-gray-900">{name}</legend>
          <p className="mb-2">{apps}</p>
          <div className="grid gap-2 sm:grid-cols-2">
            {STYLES.map(([style, label, example]) => {
              const on = settings.styles[place] === style;
              return (
                <label key={style} className={`cursor-pointer rounded-lg border bg-white p-3 focus-within:ring-2 focus-within:ring-gray-400 ${on ? 'border-gray-900 ring-1 ring-gray-900' : 'border-gray-200 hover:border-gray-400'}`}>
                  <input type="radio" name={place} className="sr-only" checked={on} onChange={() => void save({ styles: { ...settings.styles, [place]: style } })} />
                  <span className="block font-medium text-gray-900">{label}</span>
                  <span className="block text-gray-600">{example}</span>
                </label>
              );
            })}
          </div>
        </fieldset>
      ))}
    </div>
  );
}
