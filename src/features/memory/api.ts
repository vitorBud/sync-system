import { invoke } from '../../platform/invoke.ts';
import type { Folder, FolderUse, IndexAction, IndexDetail, IndexKind, IndexPage, IndexQuery, IndexSource } from './indexTypes.ts';
import type {
  DeviceIdentity, Exclusion, HistoryPage, HistoryQuery, MemoryPreferences, MemoryStatus, RecordCounts, Retention,
  CollectorKind, FileLocation,
  MemoryFilter, MemoryRecovery, MemorySummary, Project, ProjectGit, ProjectSettings,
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
    setCollector: (kind: CollectorKind, enabled: boolean, consentVersion: number) =>
      call<MemoryStatus>('memory_set_collector', { kind, enabled, accepted: enabled, consentVersion }),
    folders: () => call<Folder[]>('memory_folders'),
    chooseFolder: (uses: FolderUse[], otherDisk: boolean) =>
      call<Folder[] | null>('memory_choose_folder', { uses, otherDisk, accepted: true, consentVersion: 1 }),
    setFolderUse: (folderId: string, folderUse: FolderUse, enabled: boolean) =>
      call<Folder[]>('memory_set_folder_use', { folderId, folderUse, enabled, accepted: enabled, consentVersion: 1 }),
    removeFolder: (folderId: string) => call<Folder[]>('memory_remove_folder', { folderId }),
    recordLocation: (recordId: string) => call<FileLocation | null>('memory_record_location', { recordId }),
    search: (query: HistoryQuery, filter: MemoryFilter) => call<HistoryPage>('memory_search', { query, filter }),
    summary: (query: HistoryQuery, filter: MemoryFilter) => call<MemorySummary>('memory_summary', { query, filter }),
    recovery: () => call<MemoryRecovery>('memory_recovery'),
    projects: () => call<Project[]>('memory_projects'),
    chooseProject: () => call<Project | null>('memory_choose_project'),
    saveProject: (projectId: string, settings: ProjectSettings) => call<Project>('memory_save_project', { projectId, settings }),
    revokeProject: (projectId: string, deleteGitHistory = false) =>
      call<void>('memory_revoke_project', { projectId, deleteGitHistory }),
    projectGit: (projectId: string, includeWorktree = true) =>
      call<ProjectGit>('memory_project_git', { projectId, includeWorktree }),
    refreshProjectGit: (projectId: string) => call<ProjectGit>('memory_refresh_project_git', { projectId }),
    openProject: (projectId: string, action: 'openFolder' | 'openEditor') => call<void>('memory_open_project', { projectId, action }),
    revealFile: (recordId: string) => call<void>('memory_reveal_file', { recordId }),
    indexSources: () => call<IndexSource[]>('memory_index_sources'),
    authorizeIndex: (kind: Exclude<IndexKind, 'files'>) => call<IndexSource>('memory_index_authorize', { kind, accepted: true, consentVersion: 1 }),
    indexAction: (sourceId: string, action: IndexAction) => call<IndexSource[]>('memory_index_action', { sourceId, action }),
    indexSearch: (query: IndexQuery) => call<IndexPage>('memory_index_search', { query }),
    indexDetail: (entityId: string) => call<IndexDetail>('memory_index_detail', { entityId }),
    revealIndexedFile: (entityId: string) => call<void>('memory_index_reveal', { entityId }),
  };
}

export const memoryApi = createMemoryApi();

export function memoryErrorMessage(error: unknown, fallback: string) {
  const code = error && typeof error === 'object' && 'code' in error ? error.code : undefined;
  switch (code) {
    case 'storageUnavailable': return 'O armazenamento local da Memória está indisponível.';
    case 'unsupportedSchema': return 'Este banco requer uma versão mais recente do SYNC. Atualize o SYNC ou restaure uma cópia de segurança.';
    case 'backupFailed': return 'O SYNC não conseguiu guardar uma cópia de segurança antes de atualizar a Memória. Nada foi alterado. Libere espaço no disco e tente novamente.';
    case 'invalidSchema': return 'O esquema do banco da Memória é incompatível.';
    case 'invalidConsent': return 'A versão do consentimento mudou. Reabra a Memória e tente novamente.';
    case 'invalidRetention': return 'Escolha um prazo de retenção disponível.';
    case 'invalidExclusion': return 'Use o nome de um aplicativo ou o caminho absoluto de uma pasta, conforme o tipo.';
    case 'duplicateExclusion': return 'Esta exclusão já foi cadastrada.';
    case 'memoryDisabled': return 'Ative a memória para alterar a pausa.';
    case 'confirmationRequired': return 'Confirme a limpeza antes de continuar.';
    case 'invalidHistoryQuery': return 'Não foi possível consultar este período.';
    case 'invalidIndexQuery': return 'Confira os filtros da consulta ao índice.';
    case 'indexSourceLimit': return 'Você pode autorizar até 24 pastas para o índice.';
    case 'indexSourceUnavailable': return 'Esta fonte ou informação deixou de estar disponível.';
    case 'invalidProject': return 'Confira o nome, a pasta autorizada e a raiz do repositório Git.';
    case 'projectLimit': return 'Você pode autorizar até 24 projetos.';
    case 'projectActionUnavailable': return 'A ação está indisponível. Confira a autorização, o arquivo ou a instalação do editor.';
    case 'invalidFolder': return 'Esta pasta não pode ser usada. Escolha outra pasta deste computador.';
    case 'folderRoot': return 'Esta pasta é ampla demais. Escolha uma pasta dentro dela, como Documentos.';
    case 'folderProtected': return 'O SYNC não lê pastas ocultas, do sistema, de programas ou com nome de senha e chave. Escolha outra pasta.';
    case 'folderLinked': return 'Esta pasta é um atalho ou está redirecionada. Escolha a pasta original.';
    case 'folderExcluded': return 'Esta pasta está nas suas exclusões. Remova a exclusão para usá-la.';
    case 'folderOutsideHome': return 'No disco do sistema, só valem pastas dentro da sua pasta de usuário.';
    case 'folderOtherDisk': return 'Esta pasta fica em outro disco. Marque a opção de outro disco e escolha de novo.';
    case 'folderNotFixed': return 'Pendrives, cartões, imagens de disco e pastas de rede não podem ser usados. Escolha uma pasta de um disco fixo.';
    case 'folderLimit': return 'Você pode autorizar até 24 pastas.';
    case 'folderOverlap': return 'Esta pasta já está coberta por uma autorização ou contém uma pasta autorizada.';
    case 'folderUnavailable': return 'A pasta não foi encontrada. Confira se o disco está conectado e se ela não mudou de lugar.';
    case 'folderPermissionRequired': return 'O sistema não deu ao SYNC acesso a esta pasta. Libere em Privacidade, nos ajustes do sistema.';
    case 'collectorUnavailable': return 'Este coletor está indisponível nesta plataforma.';
    default: return fallback;
  }
}
