import { formatSize } from '../connect/transferText.ts';

export type UsageDatabase = {
  name: string; bytes: number; freeBytes: number; copiesBytes: number; rows: Record<string, number>; large: boolean;
};
export type UsageTiming = { name: string; count: number; lastMs: number; averageMs: number; longestMs: number };
export type UsageReport = {
  version: string; system: string; architecture: string; uptimeSecs: number;
  cpuPercent: number | null; cpuSecs: number | null; memoryBytes: number | null;
  paired: number; responding: number; databases: UsageDatabase[]; timings: UsageTiming[];
};

const databases: Record<string, string> = { memory: 'Memória', connect: 'Connect', activity: 'Registro de ações' };
const rows: Record<string, string> = {
  events: 'eventos', sessions: 'sessões de uso', indexed: 'itens na busca', folders: 'pastas na busca', projects: 'projetos',
  received: 'itens recebidos', shared: 'itens compartilhados', changes: 'mudanças guardadas',
  transfers: 'transferências', deliveries: 'envios', actions: 'ações',
};
const timings: Record<string, string> = {
  sync: 'Receber mudanças de um computador', share: 'Preparar a lista compartilhada',
  folderScan: 'Ler uma pasta autorizada', gitRead: 'Consultar um projeto Git',
};
const number = (value: number, digits = 0) => value.toLocaleString('pt-BR', { maximumFractionDigits: digits });

export function formatSpan(ms: number) {
  if (ms < 1000) return `${number(ms)} ms`;
  if (ms < 60_000) return `${number(ms / 1000, 1)} s`;
  const minutes = Math.floor(ms / 60_000);
  return minutes < 60 ? `${minutes} min` : `${number(Math.floor(minutes / 60))} h ${minutes % 60} min`;
}

export function databaseText({ name, bytes, freeBytes, copiesBytes, rows: counts }: UsageDatabase) {
  return {
    title: `${databases[name] ?? 'Outro banco'} · ${formatSize(bytes)}`,
    detail: [
      ...Object.entries(counts).filter(([, count]) => count > 0).map(([key, count]) => `${number(count)} ${rows[key] ?? 'registros'}`),
      freeBytes ? `${formatSize(freeBytes)} sem uso` : '',
      copiesBytes ? `${formatSize(copiesBytes)} em cópias de segurança` : '',
    ].filter(Boolean).join(' · ') || 'Nenhum registro',
  };
}

export function timingText({ name, count, lastMs, averageMs, longestMs }: UsageTiming) {
  return {
    title: timings[name] ?? 'Outra medição',
    detail: `Última ${formatSpan(lastMs)} · média ${formatSpan(averageMs)} · maior ${formatSpan(longestMs)} · ${number(count)} ${count === 1 ? 'vez' : 'vezes'}`,
  };
}

export function processText({ cpuPercent, cpuSecs, memoryBytes, uptimeSecs, paired, responding }: UsageReport) {
  return [
    `Processador agora · ${cpuPercent === null ? 'não medido' : `${number(cpuPercent, 1)}% de um núcleo`}`,
    `Processador desde a abertura · ${cpuSecs === null ? 'não medido' : `${formatSpan(cpuSecs * 1000)} em ${formatSpan(uptimeSecs * 1000)}`}`,
    `Memória em uso · ${memoryBytes === null ? 'não medida' : formatSize(memoryBytes)}`,
    `Computadores · ${number(responding)} de ${number(paired)} respondendo`,
  ];
}
