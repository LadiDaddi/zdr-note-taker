'use client';

import { Suspense, useCallback, useEffect, useMemo, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { useRouter, useSearchParams } from 'next/navigation';
import { toast } from 'sonner';
import { AddItem } from '@/components/Items/AddItem';
import { AskBox } from '@/components/Items/AskBox';
import { OutlineView } from '@/components/Items/OutlineView';
import { ItemCard } from '@/components/Items/ItemCard';
import { PeopleAndProjects } from '@/components/Items/PeopleAndProjects';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { usePeopleAndProjects } from '@/hooks/usePeopleAndProjects';
import { Item, KINDS, meetingLink, Person } from '@/lib/items';
import { branch, optionLabel, Project } from '@/lib/projects';
import { usePolicy } from '@/lib/policy';

const ASK_HINT = 'For example: What did we decide about the budget? The answer comes from the closest passages in the '
  + 'meetings you ask about, so it can be wrong or miss some. Click a date to check it. Questions and answers are not saved.';
const TABS = [['open', 'Open'], ['decisions', 'Decisions'], ['outline', 'Outline'], ['ask', 'Ask'], ['brief', 'Brief'], ['people', 'People and projects']];

// A note typed without a meeting stays under Open until it is dismissed.
const OPEN_KINDS = KINDS.map((k) => k.id).filter((k) => k !== 'decision');
const DECISION = ['decision'];

export default function Page() {
  return <Suspense><ItemsPage /></Suspense>;
}

function ItemsPage() {
  const router = useRouter();
  const { people, projects } = usePeopleAndProjects();
  const wanted = useSearchParams();
  const noAi = Boolean(usePolicy()?.disable_ai);
  const [tab, setTab] = useState('open');
  const [project, setProject] = useState<number | null>(null);
  // "Ask about ..." in the sidebar, also when this page is already open.
  useEffect(() => {
    if (wanted.get('tab')) setTab(wanted.get('tab')!);
    if (wanted.get('project')) setProject(Number(wanted.get('project')));
  }, [wanted]);
  const picked = projects.some((p) => p.id === project) ? project : null;
  const open = useCallback((item: { meeting_id: string; line_id: string | null }) =>
    item.meeting_id ? router.push(meetingLink(item.meeting_id, item.line_id)) : setTab('open'), [router]);
  const askArgs = useMemo(() => ({ projectId: picked }), [picked]);

  return (
    <div className="flex h-screen flex-col bg-gray-50">
      <Tabs value={tab} onValueChange={setTab} className="mx-auto flex min-h-0 w-full max-w-3xl flex-1 flex-col p-6">
        <h1 className="mb-4 text-2xl font-bold text-gray-900">Items</h1>
        <div className="flex flex-wrap items-center gap-3">
          <TabsList className="h-auto flex-wrap justify-start">
            {TABS.filter(([value]) => value !== 'ask' || !noAi).map(([value, label]) => <TabsTrigger key={value} value={value}>{label}</TabsTrigger>)}
          </TabsList>
          {tab !== 'people' && projects.length > 0 && (
            <select aria-label="Project" value={picked ?? ''} onChange={(e) => setProject(e.target.value ? Number(e.target.value) : null)}
              className="max-w-48 rounded border border-gray-300 bg-white px-2 py-1.5 text-sm">
              <option value="">{tab === 'brief' ? 'No project' : 'All projects'}</option>
              {projects.map((p) => <option key={p.id} value={p.id}>{optionLabel(p)}</option>)}
            </select>
          )}
        </div>
        <TabsContent value="open" className="min-h-0 flex-1 overflow-y-auto">
          <List command="get_open_items" kinds={OPEN_KINDS} project={picked} people={people} projects={projects} onOpen={open}
            empty="Nothing open. Items you add here or accept in a meeting show up here, most pressing first."
            note={people.some((p) => p.is_me) ? undefined : 'To put your own items first, say which person is you under People and projects.'} />
        </TabsContent>
        <TabsContent value="decisions" className="min-h-0 flex-1 overflow-y-auto">
          <List command="get_decisions" kinds={DECISION} project={picked} people={people} projects={projects} onOpen={open} search
            empty="No decisions yet. Add one here, or accept one in a meeting." />
        </TabsContent>
        <TabsContent value="outline" className="min-h-0 flex-1 overflow-y-auto">
          <OutlineView project={picked} projects={projects} onOpen={open} />
        </TabsContent>
        <TabsContent value="ask" className="min-h-0 flex-1 data-[state=active]:flex data-[state=active]:flex-col">
          {noAi ? <p className="text-sm text-gray-600">Your organization turned off AI answers.</p> : <AskBox command="ask_all_meetings" args={askArgs} hint={ASK_HINT} waiting="Searching your meetings…" onSource={open} />}
        </TabsContent>
        <TabsContent value="brief" className="min-h-0 flex-1 overflow-y-auto">
          <BriefView project={picked} people={people} projects={projects} onOpen={open} />
        </TabsContent>
        <TabsContent value="people" className="min-h-0 flex-1 overflow-y-auto">
          <PeopleAndProjects people={people} projects={projects} />
        </TabsContent>
      </Tabs>
    </div>
  );
}

interface ListProps {
  project: number | null;
  people: Person[];
  projects: Project[];
  onOpen: (item: Item) => void;
}

function Cards({ items, onChanged, people, projects, onOpen }: Omit<ListProps, 'project'> & { items: Item[]; onChanged: () => void }) {
  return (
    <ul className="space-y-2">
      {items.map((i) => (
        <ItemCard key={i.id} item={i} people={people} projects={projects} showMeeting onChanged={onChanged} onOpen={onOpen} />
      ))}
    </ul>
  );
}

function List({ command, kinds, empty, note, search, ...rest }: ListProps & {
  command: 'get_open_items' | 'get_decisions';
  kinds: string[];
  empty: string;
  note?: string;
  search?: boolean;
}) {
  const [items, setItems] = useState<Item[] | null>(null);
  const [words, setWords] = useState('');
  const load = useCallback(() => {
    invoke<Item[]>(command).then(setItems).catch((e) => toast.error(String(e)));
  }, [command]);
  useEffect(load, [load]);

  if (!items) return null;
  const wanted = words.toLowerCase().split(/\s+/).filter(Boolean);
  const inside = rest.project === null ? null : branch(rest.projects, rest.project);
  const shown = items.filter((i) => (!inside || (i.project_id !== null && inside.has(i.project_id)))
    && wanted.every((w) => `${i.text} ${i.owner ?? ''} ${i.meeting_title} ${i.project ?? ''}`.toLowerCase().includes(w)));
  return (
    <div className="space-y-3 pt-2">
      <AddItem kinds={kinds} projectId={rest.project} onAdded={load} />
      {search && items.length > 0 && (
        <input type="search" value={words} onChange={(e) => setWords(e.target.value)} aria-label="Search decisions" placeholder="Search decisions"
          className="w-full rounded-md border border-gray-300 bg-white px-3 py-2 text-sm" />
      )}
      {note && shown.length > 0 && <p className="text-sm text-gray-600">{note}</p>}
      {shown.length === 0
        ? <p className="py-8 text-center text-sm text-gray-600">{items.length === 0 ? empty : 'Nothing matches.'}</p>
        : <Cards items={shown} onChanged={load} {...rest} />}
    </div>
  );
}

function BriefView({ project, people, projects, onOpen }: ListProps) {
  const [chosen, setChosen] = useState<number[]>([]);
  const [brief, setBrief] = useState<{ open: Item[]; decisions: Item[] } | null>(null);
  const load = useCallback(() => {
    if (chosen.length === 0 && project === null) return setBrief(null);
    invoke<{ open: Item[]; decisions: Item[] }>('get_brief', { people: chosen, projectId: project })
      .then(setBrief).catch((e) => toast.error(String(e)));
  }, [chosen, project]);
  useEffect(load, [load]);
  const others = people.filter((p) => !p.is_me);

  const section = (title: string, items: Item[]) => (
    <section>
      <h2 className="mb-2 text-sm font-semibold text-gray-900">{title}</h2>
      {items.length === 0 ? <p className="text-sm text-gray-600">None.</p>
        : <Cards items={items} onChanged={load} people={people} projects={projects} onOpen={onOpen} />}
    </section>
  );
  return (
    <div className="space-y-5 pt-2">
      <div>
        <p className="mb-2 text-sm text-gray-700">
          {others.length > 0 ? 'Who are you about to meet?' : 'Name the speakers in a meeting first, or pick a project.'}
        </p>
        <div className="flex flex-wrap gap-2">
          {others.map((p) => {
            const on = chosen.includes(p.id);
            return (
              <button type="button" key={p.id} aria-pressed={on}
                onClick={() => setChosen(on ? chosen.filter((id) => id !== p.id) : [...chosen, p.id])}
                className={`rounded-full border px-3 py-1 text-sm ${on ? 'border-gray-900 bg-gray-900 text-white' : 'border-gray-300 bg-white text-gray-800 hover:bg-gray-100'}`}>
                {p.name}
              </button>
            );
          })}
        </div>
      </div>
      {brief && section('Still open', brief.open)}
      {brief && section('Latest decisions', brief.decisions)}
    </div>
  );
}
