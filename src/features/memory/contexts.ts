import type { HistoryRecord } from './types.ts';

const projectGap = 20 * 60 * 1000;
const nearbyGap = 8 * 60 * 1000;
const applicationGap = 2 * 60 * 1000;

export type ActivityContext = {
  id: string;
  title: string;
  projectId: string | null;
  confidence: 'confirmed' | 'suggested' | 'unassigned';
  grouping: 'project' | 'time' | 'single';
  deviceId: string;
  from: number;
  to: number;
  entries: { record: HistoryRecord; suggested: boolean }[];
};

const end = (record: HistoryRecord) => record.endedAtUtcMs ?? record.startedAtUtcMs;
const recordOrder = (a: HistoryRecord, b: HistoryRecord) =>
  a.startedAtUtcMs - b.startedAtUtcMs || a.kind.localeCompare(b.kind) || a.id.localeCompare(b.id);

function startContext(record: HistoryRecord): ActivityContext {
  return {
    id: record.kind + ':' + record.id,
    title: record.projectName ?? record.title ?? 'Atividade registrada',
    projectId: record.projectId,
    confidence: record.projectId ? 'confirmed' : 'unassigned',
    grouping: record.projectId ? 'project' : 'single',
    deviceId: record.deviceId,
    from: record.startedAtUtcMs,
    to: end(record),
    entries: [{ record, suggested: false }],
  };
}

function attach(context: ActivityContext, record: HistoryRecord, suggested = false) {
  context.entries.push({ record, suggested });
  context.from = Math.min(context.from, record.startedAtUtcMs);
  context.to = Math.max(context.to, end(record));
}

function fromDevice(records: HistoryRecord[], cutoff: number) {
  const projects: ActivityContext[] = [];
  for (const record of records) {
    if (!record.projectId) continue;
    const previous = projects.at(-1);
    if (previous?.projectId === record.projectId && record.startedAtUtcMs - previous.to <= projectGap) {
      attach(previous, record);
    } else {
      projects.push(startContext(record));
    }
  }

  // Candidate intervals are fixed before attaching applications so suggestions cannot create new evidence.
  const intervals = projects.map(context => ({ context, from: context.from, to: context.to }));
  const unassigned: ActivityContext[] = [];
  let previous: ActivityContext | undefined;
  for (const record of records) {
    if (record.projectId) {
      previous = undefined;
      continue;
    }
    const isApp = record.kind === 'session' && record.category === 'app' && !!record.title;
    const candidates = isApp && record.startedAtUtcMs - nearbyGap >= cutoff ? intervals.filter(interval =>
      record.startedAtUtcMs <= interval.to + nearbyGap && end(record) >= interval.from - nearbyGap) : [];
    if (candidates.length === 1) {
      attach(candidates[0].context, record, true);
      previous = undefined;
      continue;
    }
    if (isApp && previous && previous.entries[0].record.category === 'app' &&
        record.startedAtUtcMs - previous.to <= applicationGap) {
      const sameApp = previous.title === record.title;
      attach(previous, record);
      previous.grouping = 'time';
      previous.confidence = sameApp ? 'suggested' : 'unassigned';
      if (!sameApp) previous.title = 'Aplicativos em sequência';
    } else {
      previous = startContext(record);
      unassigned.push(previous);
    }
  }
  return [...projects, ...unassigned];
}

export function activityContexts(records: readonly HistoryRecord[], complete = true) {
  const devices = new Map<string, HistoryRecord[]>();
  const independent = new Map(records.map(record => [recordKey(record), record]));
  const ordered = [...independent.values()].sort(recordOrder);
  for (const record of ordered) {
    const device = devices.get(record.deviceId);
    if (device) device.push(record);
    else devices.set(record.deviceId, [record]);
  }
  const cutoff = complete ? Number.NEGATIVE_INFINITY : ordered[0]?.startedAtUtcMs ?? Number.POSITIVE_INFINITY;
  return [...devices.values()].flatMap(records => fromDevice(records, cutoff))
    .map(context => ({ ...context, entries: context.entries.sort((a, b) => recordOrder(a.record, b.record)) }))
    .sort((a, b) => b.from - a.from || a.id.localeCompare(b.id));
}

const recordKey = (record: HistoryRecord) => record.deviceId + ':' + record.kind + ':' + record.id;

/** Um contexto que ganha registros continua sendo o mesmo: aberto, selecionado e com foco. */
export function keepContextIds(previous: readonly ActivityContext[], next: ActivityContext[]) {
  const known = new Set(previous.map(context => context.id));
  const owners = new Map(previous.flatMap(context => context.entries.map(entry => [recordKey(entry.record), context.id] as const)));
  const used = new Set(next.filter(context => known.has(context.id)).map(context => context.id));
  return next.map(context => {
    if (known.has(context.id)) return context;
    const id = context.entries.map(entry => owners.get(recordKey(entry.record))).find(id => id && !used.has(id));
    if (!id) return context;
    used.add(id);
    return { ...context, id };
  });
}

const fileChanges = new Set(['file_modified', 'file_changed', 'file_created', 'file_renamed', 'file_moved']);

export function contextCounts(context: ActivityContext) {
  const records = context.entries.map(entry => entry.record);
  return {
    apps: [...new Set(records.filter(record => record.category === 'app').flatMap(record => record.title ?? []))],
    files: new Set(records.filter(record => fileChanges.has(record.recordType ?? '')).flatMap(record => record.fileKey ?? [])).size,
    commits: new Set(records.flatMap(record => record.commitHash ?? [])).size,
  };
}
