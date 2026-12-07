export type MemoryStatus = {
  database: { state: 'initializing' } | { state: 'available'; schemaVersion: number }
    | { state: 'unavailable'; reason: { code: string } };
  enabled: boolean;
  paused: boolean;
  collectionAvailable: boolean;
  requiredConsentVersion: number;
};

export type MemoryPreferences = {
  enabled: boolean;
  paused: boolean;
  consentVersion: number | null;
  consentedAtUtcMs: number | null;
  retentionDays: number | null;
};

export type DeviceIdentity = { id: string; createdAtUtcMs: number };
export type RecordCounts = { activityEvents: number; usageSessions: number };
export type Exclusion = { kind: 'app' | 'folder'; value: string };
export type Retention = { mode: 'limited'; days: number } | { mode: 'unlimited' };
export type MemoryView = 'timeline' | 'list';

export type HistoryCursor = {
  id: string;
  kind: 'event' | 'session';
  startedAtUtcMs: number;
};

export type HistoryRecord = HistoryCursor & {
  endedAtUtcMs: number | null;
  category: string | null;
  recordType: string | null;
  source: string | null;
  localDevice: boolean;
};

export type HistoryQuery = {
  fromUtcMs: number;
  toUtcMs: number;
  limit: number;
  after: HistoryCursor | null;
};

export type HistoryPage = { records: HistoryRecord[]; nextCursor: HistoryCursor | null };
