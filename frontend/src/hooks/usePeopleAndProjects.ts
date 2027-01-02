import { useCallback, useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import type { Person } from '@/lib/items';
import { Project, projectTree, StoredProject } from '@/lib/projects';

const CHANGED = 'people-or-projects-changed';

/** Tell every open list that a person or project was added, renamed or removed. */
export const peopleOrProjectsChanged = () => window.dispatchEvent(new Event(CHANGED));

/** Known people and projects, and which project each meeting is in. */
export function usePeopleAndProjects() {
  const [people, setPeople] = useState<Person[]>([]);
  const [projects, setProjects] = useState<Project[]>([]);
  const [meetingProjects, setMeetingProjects] = useState<Record<string, number>>({});

  const load = useCallback(async () => {
    try {
      const [p, j, m] = await Promise.all([
        invoke<Person[]>('get_people'),
        invoke<StoredProject[]>('get_projects'),
        invoke<Record<string, number>>('get_meeting_projects'),
      ]);
      setPeople(p ?? []);
      setProjects(projectTree(j ?? []));
      setMeetingProjects(m ?? {});
    } catch (e) {
      console.error('Could not load people and projects:', e);
    }
  }, []);

  useEffect(() => {
    void load();
    window.addEventListener(CHANGED, load);
    return () => window.removeEventListener(CHANGED, load);
  }, [load]);

  return { people, projects, meetingProjects };
}
