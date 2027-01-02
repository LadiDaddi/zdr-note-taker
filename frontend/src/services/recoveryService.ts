/**
 * Keeps the text of a running recording in the encrypted database, so a crash does not lose it.
 * Versions before 0.15 kept it unencrypted in the webview's own storage.
 */

import { invoke } from '@tauri-apps/api/core';

// Database schema interfaces
export interface MeetingMetadata {
  meetingId: string;          // Primary key: "meeting-{timestamp}"
  title: string;              // Meeting title
  startTime: number;          // Unix timestamp (ms)
  lastUpdated: number;        // Unix timestamp (ms)
  transcriptCount: number;    // Number of transcript segments
  savedToSQLite: boolean;     // Flag: saved to backend DB
}

export interface StoredTranscript {
  id?: number;                // Auto-increment primary key
  meetingId: string;          // Foreign key to meetings store
  text: string;               // Transcript text
  timestamp: string;          // ISO 8601 timestamp
  confidence: number;         // Confidence score
  sequenceId: number;         // Sequence number for ordering
  storedAt: number;           // Unix timestamp when saved
  audio_start_time?: number;  // Recording-relative start time in seconds
  audio_end_time?: number;    // Recording-relative end time in seconds
  duration?: number;          // Duration in seconds
  speaker?: string;           // "Speaker 1", "Speaker 2"...
  [key: string]: any;         // Allow additional fields from TranscriptUpdate
}

const OLD_NAMES = ['zdr-note-taker-recovery', 'MeetilyRecoveryDB'];

const done = <T,>(request: IDBRequest<T>) => new Promise<T>((resolve, reject) => {
  request.onsuccess = () => resolve(request.result);
  request.onerror = () => reject(request.error);
});

/** Move unsaved text out of the old storage, then delete that storage. */
async function bringOldText(): Promise<void> {
  const known = await indexedDB.databases();
  for (const name of OLD_NAMES.filter((n) => known.some((d) => d.name === n))) {
    const old = await done(indexedDB.open(name));
    try {
      if (old.objectStoreNames.contains('meetings') && old.objectStoreNames.contains('transcripts')) {
        const from = old.transaction(['meetings', 'transcripts']);
        const [meetings, lines] = await Promise.all([
          done<MeetingMetadata[]>(from.objectStore('meetings').getAll()),
          done<StoredTranscript[]>(from.objectStore('transcripts').getAll()),
        ]);
        for (const meeting of meetings.filter((m) => !m.savedToSQLite)) {
          // Start again if an earlier try was interrupted halfway.
          await invoke('recovery_delete', { id: meeting.meetingId });
          await invoke('recovery_put', { id: meeting.meetingId, data: meeting });
          for (const { id: _, ...line } of lines.filter((l) => l.meetingId === meeting.meetingId)) {
            await invoke('recovery_add_line', { id: meeting.meetingId, data: line });
          }
        }
      }
    } finally {
      old.close();
    }
    await done(indexedDB.deleteDatabase(name));
  }
}

class RecoveryService {
  private ready: Promise<boolean> | null = null;
  /** Writes wait for each other, so counts and order stay right. */
  private last: Promise<unknown> = Promise.resolve();

  private inTurn<T>(work: () => Promise<T>): Promise<T> {
    const next = this.last.then(work, work);
    this.last = next.catch(() => {});
    return next;
  }

  /** False while there is no database yet, during the first setup. */
  init(): Promise<boolean> {
    this.ready ??= (async () => {
      if (await invoke<boolean>('check_first_launch')) {
        this.ready = null;
        return false;
      }
      await bringOldText().catch((error) => console.warn('Recovery text of an older version was not moved:', error));
      return true;
    })().catch((error) => {
      this.ready = null;
      throw error;
    });
    return this.ready;
  }

  async clearAll(): Promise<void> {
    if (await this.init()) await this.inTurn(() => invoke<void>('recovery_delete', { id: null }));
  }

  /** A failure here must not interrupt a recording. */
  async saveMeetingMetadata(metadata: MeetingMetadata): Promise<void> {
    try {
      if (await this.init()) {
        await this.inTurn(() => invoke<void>('recovery_put', { id: metadata.meetingId, data: metadata }));
      }
    } catch (error) {
      console.warn('Recovery data was not saved:', error);
    }
  }

  async getMeetingMetadata(meetingId: string): Promise<MeetingMetadata | null> {
    return (await this.list()).find((m) => m.meetingId === meetingId) ?? null;
  }

  /** Most recent first. */
  async getAllMeetings(): Promise<MeetingMetadata[]> {
    return (await this.list()).filter((m) => !m.savedToSQLite).sort((a, b) => b.lastUpdated - a.lastUpdated);
  }

  private async list(): Promise<MeetingMetadata[]> {
    try {
      return (await this.init()) ? await this.inTurn(() => invoke<MeetingMetadata[]>('recovery_list')) : [];
    } catch (error) {
      console.error('Recovery data was not read:', error);
      return [];
    }
  }

  /** The meeting is in the database, so its recovery text is not needed. */
  async markMeetingSaved(meetingId: string): Promise<void> {
    await this.deleteMeeting(meetingId).catch((error) => console.warn('Recovery data was not deleted:', error));
  }

  async deleteMeeting(meetingId: string): Promise<void> {
    if (await this.init()) await this.inTurn(() => invoke<void>('recovery_delete', { id: meetingId }));
  }

  async saveTranscript(meetingId: string, transcript: any): Promise<void> {
    try {
      if (!(await this.init())) return;
      const line = { ...transcript, meetingId, storedAt: Date.now() };
      await this.inTurn(() => invoke<void>('recovery_add_line', { id: meetingId, data: line }));
    } catch (error) {
      console.warn('Recovery text was not saved:', error);
    }
  }

  async getTranscripts(meetingId: string): Promise<StoredTranscript[]> {
    try {
      if (!(await this.init())) return [];
      const lines = await this.inTurn(() => invoke<StoredTranscript[]>('recovery_lines', { id: meetingId }));
      return lines.sort((a, b) => a.sequenceId - b.sequenceId);
    } catch (error) {
      console.error('Recovery text was not read:', error);
      return [];
    }
  }

  async deleteOldMeetings(daysOld: number): Promise<number> {
    const limit = Date.now() - daysOld * 24 * 60 * 60 * 1000;
    const old = (await this.list()).filter((m) => m.lastUpdated < limit);
    for (const meeting of old) await this.deleteMeeting(meeting.meetingId);
    return old.length;
  }
}

export const recoveryService = new RecoveryService();
