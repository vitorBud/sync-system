export type IndexKind = 'files' | 'applications' | 'device' | 'games';
export type IndexSource = {
  id: string; kind: IndexKind; label: string; root: string | null;
  state: 'queued' | 'running' | 'ready' | 'partial' | 'paused' | 'cancelled' | 'unavailable';
  scanned: number; updatedAtUtcMs: number | null; reconciliationPending?: boolean;
};
export type IndexAction = 'refresh' | 'pause' | 'cancel' | 'revoke';
export type IndexEntity = {
  id: string; kind: IndexKind; sourceId: string; sourceLabel: string; name: string; extension: string | null;
  byteSize: number | null; createdAtUtcMs: number | null; modifiedAtUtcMs: number | null;
  discoveredAtUtcMs: number; observedAtUtcMs: number; available: boolean; deviceId: string;
  projectId: string | null; projectName: string | null; revision?: number;
  metadata: Record<string, string | number | null | GraphicsAdapter[] | LocalVolume[]>;
};
export type GraphicsAdapter = { name: string; dedicatedVideoBytes: number | null; unifiedMemory: boolean | null };
export type LocalVolume = { name: string; totalBytes: number; freeBytes: number; usedBytes: number };
export type IndexQuery = {
  term?: string; kind?: IndexKind; projectId?: string; deviceId?: string; offset?: number; limit?: number;
};
export type IndexPage = { entities: IndexEntity[]; nextOffset: number | null };
export type IndexDetail = {
  entity: IndexEntity; location: string | null; availability: 'available' | 'missing' | 'unavailable';
  relations: { id?: string; fromId: string; toId: string; kind: 'authorizedSource' | 'projectFile' | 'deviceEntity';
    nature: 'structural'; evidence: string; observedAtUtcMs: number; deviceId: string }[];
};
