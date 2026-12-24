export type MemoryStatus = {
  database: { state: 'initializing' } | { state: 'available'; schemaVersion: number }
    | { state: 'unavailable'; reason: { code: string } };
  enabled: boolean;
  paused: boolean;
  collectionAvailable: boolean;
  requiredConsentVersion: number;
  collectors: CollectorStatus[];
  activeApplication: ActiveApplication | null;
};

export type CollectorKind = 'applications' | 'files' | 'downloads';
export type CollectorState = 'disabled' | 'awaitingConsent' | 'initializing' | 'recording' | 'idle' |
  'paused' | 'unavailable' | 'permissionRequired' | 'error' | 'noFolders';
export type CollectorStatus = { kind: CollectorKind; authorized: boolean; state: CollectorState; requiredConsentVersion: number };
export type ActiveApplication = {
  id: string;
  name: string;
  startedAtUtcMs: number;
  lastActivityAtUtcMs: number;
};
export type FileLocation = { path: string; exists: boolean };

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
export type MemoryView = 'contexts' | 'records' | 'timeline' | 'list' | 'summary';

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
  title: string | null;
  deviceId: string;
  projectId: string | null;
  projectName: string | null;
  fileKey: string | null;
  gitBranch: string | null;
  commitHash: string | null;
  committedAtUtcMs: number | null;
  previousGitBranch: string | null;
};

export type HistoryQuery = {
  fromUtcMs: number;
  toUtcMs: number;
  limit: number;
  after: HistoryCursor | null;
};

export type HistoryPage = { records: HistoryRecord[]; nextCursor: HistoryCursor | null };

export type MemoryFilter = {
  term: string;
  category: 'app' | 'file' | 'download' | 'git' | null;
  projectId: string | null;
  newestFirst?: boolean;
  includeOverlappingSessions?: boolean;
};

export type Project = {
  id: string;
  name: string;
  path: string;
  gitState: string;
  gitEnabled: boolean;
  gitMessages: boolean;
  editor: 'vscode' | null;
  branch: string | null;
  headHash: string | null;
  stagedFiles: number | null;
  lastActivityAtUtcMs: number | null;
  deviceId?: string;
  gitOkAtUtcMs?: number | null;
  worktreeCheckedAtUtcMs?: number | null;
  worktree?: GitWorktree | null;
};

export type ProjectSettings = Pick<Project, 'name' | 'gitEnabled' | 'gitMessages' | 'editor'> & {
  gitAccepted: boolean;
  gitConsentVersion: number;
};

export type GitCommit = { hash: string; committedAtUtcMs: number; subject: string | null };
export type GitWorktree = {
  staged: number; unstaged: number; untracked: number; removed: number; renamed: number; conflicted: number;
  /** Mesmo tamanho e outra data. O SYNC não lê o conteúdo para confirmar. */
  uncertain?: number;
  incomplete: boolean; ahead: number | null; behind: number | null;
};
export type ProjectGit = {
  state: string;
  branch: string | null;
  stagedFiles: number | null;
  commits: GitCommit[];
  checkedAtUtcMs: number;
  lastSuccessAtUtcMs?: number | null;
  worktree?: GitWorktree | null;
};

export type MemoryRank = { projectId: string | null; name: string; count: number; durationMs: number };
export type MemorySummary = {
  attentionSources?: number;
  pendingProjects?: { projectId: string; name: string; worktree: GitWorktree }[];
  records: number;
  sessions: number;
  files: number;
  commits: number;
  durationMs: number;
  apps: MemoryRank[];
  projects: MemoryRank[];
};

export type MemoryRecovery = {
  projects: Project[]; files: HistoryRecord[]; apps: HistoryRecord[]; latest: HistoryRecord | null;
  resume?: {
    id: string; projectId: string; deviceId: string; observedAtUtcMs: number; evidence: HistoryRecord[];
    actions: ('openFolder' | 'openEditor' | 'showGit' | 'showTimeline')[];
  } | null;
};
