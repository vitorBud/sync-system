import { invoke } from '../../platform/invoke.ts';
import { native } from '../../platform/window.ts';

export type Category = 'images' | 'videos' | 'audio' | 'documents' | 'archives' | 'installers' | 'applications' | 'projects' | 'games' | 'caches' | 'other';
export type Group = 'candidate' | 'review' | 'keep';
export type Skip = 'protected' | 'linked' | 'cloud' | 'permission' | 'otherDisk' | 'depth';
export type FolderProblem = 'unavailable' | 'protected' | 'linked' | 'notFixed' | 'outsideHome' | 'alreadyIncluded';
export type Refused = 'gone' | 'changed' | 'protected' | 'folderUnavailable' | 'lastCopy' | 'trashRefused' | 'stopped';
export type Reason = { kind: 'large' | 'game' | 'application' | 'inProject' | 'synced' | 'sharedBlocks' }
  | { kind: 'oldDownload' | 'installer' | 'partial' | 'idleProject' | 'temporary' | 'log'; days: number }
  | { kind: 'cache'; tool: string }
  | { kind: 'generated'; tool: string; idleDays: number }
  | { kind: 'twin'; copies: number; spare: boolean };

export type Sizes = Partial<Record<Category, number>>;
export type Space = { system: boolean; total: number; free: number };
export type Tally = { items: number; used: number; frees: number };
export type Tallies = Partial<Record<Group, Tally>>;
export type Point = { atUtcMs: number; bytes: number; sizes: Sizes };
export type Folder = {
  id: string; label: string; path: string; whole: boolean; otherDisk: boolean; problem: FolderProblem | null;
  analyzedAtUtcMs: number | null; growth: Point[];
};
export type Progress = { phase: 'reading' | 'comparing'; paused: boolean; files: number; bytes: number; compareTotal: number; compared: number };
export type Analysis = {
  atUtcMs: number; files: number; sizes: Sizes; skipped: Partial<Record<Skip, number>>; cloudFiles: number; cloudBytes: number; groups: Tallies;
};
export type Overview = { folders: Folder[]; disks: Space[]; running: { task: 'analysis' | 'sweep' | 'cleaning'; progress: Progress } | null; analysis: Analysis | null };
export type Entry = {
  id: number; name: string; place: string; folder: boolean; group: Group; reasons: Reason[]; used: number; frees: number;
  modifiedAtUtcMs: number; twin: number | null; cleanable: boolean;
};
/** O que só o sistema remove, ou só a pessoa esvazia. `null` quando não deu para medir. */
export type Remainder = { kind: 'trash' | 'oldWindows' | 'windowsUpdate'; bytes: number | null };
export type SweptItem = Entry & { safe: boolean };
export type Drive = {
  id: string; system: boolean; label: string | null; medium: 'ssd' | 'hdd' | null; backup: boolean; space: Space | null;
  result: { atUtcMs: number; readable: boolean; files: number; items: SweptItem[]; outside: Remainder[] } | null;
};
export type Verdict = { id: number; name: string; refused: Refused | null; frees: number };
export type Preview = { token: string | null; items: Entry[]; frees: number; refused: Verdict[] };
/** Uma pasta e o tamanho de tudo o que há nela. A primeira é a autorizada. */
export type Spot = { parent: number | null; name: string; bytes: number };
export type StoragePeer = { fingerprint: string; name: string; allowed: boolean; responding: boolean; supported: boolean | null };
export type Report = { analyzedAtUtcMs: number | null; disks: Space[]; sizes: Sizes; groups: Tallies };

/** Itens por página do backend. */
export const PAGE = 60;

export const storageApi = {
  overview: async () => native ? invoke<Overview>('storage_overview') : { folders: [], disks: [], running: null, analysis: null },
  addFolder: (whole: boolean) => invoke<boolean>('storage_add_folder', { whole }),
  removeFolder: (id: string) => invoke<void>('storage_remove_folder', { id }),
  forget: () => invoke<void>('storage_forget'),
  start: () => invoke<void>('storage_start'),
  drives: async () => native ? invoke<Drive[]>('storage_drives') : [],
  sweep: (drives: string[]) => invoke<void>('storage_sweep', { drives }),
  openTrash: () => invoke<void>('storage_open_trash'),
  openSystem: () => invoke<void>('storage_open_system'),
  pause: (paused: boolean) => invoke<void>('storage_pause', { paused }),
  cancel: () => invoke<void>('storage_cancel'),
  items: (group: Group, offset: number) => invoke<Entry[]>('storage_items', { group, offset }),
  map: (folder: string) => invoke<Spot[]>('storage_map', { folder }),
  reveal: (id: number) => invoke<void>('storage_reveal', { id }),
  preview: (ids: number[]) => invoke<Preview>('storage_preview', { ids }),
  clean: (token: string) => invoke<Verdict[]>('storage_clean', { token }),
  peers: async () => native ? invoke<StoragePeer[]>('storage_peers') : [],
  allow: (fingerprint: string, allowed: boolean) => invoke<void>('storage_allow', { fingerprint, allowed }),
  /** `null` quando o outro computador não permite. */
  ofPeer: (fingerprint: string) => invoke<Report | null>('storage_of_peer', { fingerprint }),
};

export function storageError(cause: unknown) {
  return typeof cause === 'string' && cause ? cause : 'O armazenamento não respondeu. Tente de novo.';
}
