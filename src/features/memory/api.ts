import { invoke } from '@tauri-apps/api/core';
import type {
  DeviceIdentity, Exclusion, HistoryPage, HistoryQuery, MemoryPreferences, MemoryStatus, RecordCounts, Retention,
} from './types.ts';

export function createMemoryApi(call: typeof invoke = invoke) {
  return {
    status: () => call<MemoryStatus>('memory_status'),
    identity: () => call<DeviceIdentity>('memory_identity'),
    preferences: () => call<MemoryPreferences>('memory_preferences'),
    counts: () => call<RecordCounts>('memory_counts'),
    history: (query: HistoryQuery) => call<HistoryPage>('memory_history', { query }),
    enable: (consentVersion: number) =>
      call<MemoryPreferences>('memory_enable', { accepted: true, consentVersion }),
    disable: () => call<MemoryPreferences>('memory_disable'),
    setPaused: (paused: boolean) => call<MemoryPreferences>('memory_set_paused', { paused }),
    setRetention: (retention: Retention) => call<MemoryPreferences>('memory_set_retention', { retention }),
    exclusions: () => call<Exclusion[]>('memory_exclusions'),
    addExclusion: (exclusion: Exclusion) => call<Exclusion>('memory_add_exclusion', { exclusion }),
    removeExclusion: (exclusion: Exclusion) => call<boolean>('memory_remove_exclusion', { exclusion }),
    clearHistory: (confirmed: true) => call<RecordCounts>('memory_clear_history', { confirmed }),
    retry: () => call<MemoryStatus>('memory_retry'),
  };
}

export const memoryApi = createMemoryApi();

export function memoryErrorMessage(error: unknown, fallback: string) {
  const code = error && typeof error === 'object' && 'code' in error ? error.code : undefined;
  switch (code) {
    case 'storageUnavailable': return 'O armazenamento local da Memória está indisponível.';
    case 'unsupportedSchema': return 'Este banco requer uma versão mais recente do SYNC.';
    case 'invalidSchema': return 'O esquema do banco da Memória é incompatível.';
    case 'invalidConsent': return 'A versão do consentimento mudou. Reabra a Memória e tente novamente.';
    case 'invalidRetention': return 'Escolha um prazo de retenção disponível.';
    case 'invalidExclusion': return 'Use o nome de um aplicativo ou o caminho absoluto de uma pasta, conforme o tipo.';
    case 'duplicateExclusion': return 'Esta exclusão já foi cadastrada.';
    case 'memoryDisabled': return 'Ative a memória para alterar a pausa.';
    case 'confirmationRequired': return 'Confirme a limpeza antes de continuar.';
    case 'invalidHistoryQuery': return 'Não foi possível consultar este período.';
    default: return fallback;
  }
}
