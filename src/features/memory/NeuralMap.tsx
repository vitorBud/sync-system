import { Activity, useEffect, useId, useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode } from 'react';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { Icon } from '../../components/layout/Icon';
import { useMotionSettings } from '../../design-system/motion/MotionProvider';
import { memoryErrorMessage } from './api';
import { loadMapBranch, loadProjectBranch, type MapBranch } from './neuralMapData';
import { categoryForIndex, categoryForRecord, findNodePath, mapCategories, indexedNode, projectNode, recordNode, relationLabels, type MapCategory, type MapNode } from './neuralMapModel';
import { NeuralMapDetails } from './NeuralMapDetails';
import { SyncMind } from './SyncMind';
import type { HistoryRecord, MemoryFilter, Project } from './types';
import type { IndexEntity } from './indexTypes';
import { useConnect } from '../connect/useConnect';
import './neuralMap.css';

type Point = readonly [number, number];
type BranchState = { branch?: MapBranch; error?: string; sourceRevision: number };
const rootPoint: Point = [50, 48];
const focusedRoot: Point = [14, 50];
const parentPoint: Point = [54, 50];
const radial: Point[] = [[20, 23], [80, 23], [18, 49], [82, 49], [20, 75], [80, 75]];
const focusedRows = [7, 21, 35, 68, 86];
const pageSize = 4;
const emptyLabels: Record<MapCategory, string> = {
  projects: 'Nenhum projeto autorizado.',
  files: 'Nenhum arquivo registrado neste recorte.',
  apps: 'Nenhuma sessão registrada neste recorte.',
  activity: 'Nenhuma atividade registrada neste recorte.',
  devices: 'Nenhum dispositivo disponível.',
  games: 'Nenhum jogo na biblioteca.',
};

function pointStyle(point: Point, color?: string): CSSProperties {
  return { '--node-x': point[0] + '%', '--node-y': point[1] + '%', '--branch-color': color } as CSSProperties;
}

function Filament({ from, to, color, active, growing, relation, fromMind }: {
  from: Point; to: Point; color: string; active?: boolean; growing?: boolean; relation?: MapNode['relation']; fromMind?: boolean;
}) {
  const gradient = useId();
  const [x1, y1] = [from[0] * 10, from[1] * 5];
  const [x2, y2] = [to[0] * 10, to[1] * 5];
  const dx = x2 - x1;
  const dy = y2 - y1;
  const horizontal = Math.abs(dx) >= Math.abs(dy);
  const bend = Math.sign(dy) * 72;
  const c1 = horizontal ? [x1 + dx * .66, y1 - (dy === 0 ? 22 : 0)] : [x1 + bend, y1 + dy * .55];
  const c2 = horizontal ? [x2 - dx * .40, y2 + (dy === 0 ? 22 : 0)] : [x2 - bend * .65, y2 - dy * .35];
  const path = `M${x1},${y1} C${c1.join(',')} ${c2.join(',')} ${x2},${y2}`;
  const knotX = x1 * .027 + c1[0] * .189 + c2[0] * .441 + x2 * .343;
  const knotY = y1 * .027 + c1[1] * .189 + c2[1] * .441 + y2 * .343;
  const stroke = fromMind ? { stroke: `url(#${gradient})` } : undefined;
  return <g style={{ color }} data-active={active || undefined} data-growing={growing || undefined} data-relation={relation}>
    {fromMind && <defs><linearGradient id={gradient} gradientUnits="userSpaceOnUse" x1={x1} y1={y1} x2={x2} y2={y2}>
      <stop offset=".24" stopColor={color} stopOpacity="0" />
      <stop offset=".52" stopColor={color} stopOpacity=".42" />
      <stop offset=".82" stopColor={color} />
    </linearGradient></defs>}
    <path className="neural-filament-halo" d={path} style={stroke} vectorEffect="non-scaling-stroke" />
    <path className="neural-filament" d={path} style={stroke} pathLength="1" vectorEffect="non-scaling-stroke" />
    {active && <circle className="neural-filament-knot" cx={knotX} cy={knotY} r="2.7" />}
  </g>;
}

export type MapTarget = ({ record: HistoryRecord } | { project: Project } | { entity: IndexEntity }) & { origin?: HTMLElement };

export function NeuralMap({ available, revision, indexRevision, sourceRevision, target, searchRequest, searchPanel, searchOpen,
  onRecord, onProject, onNavigate, onManage, onExplore, onGit, activeId }: {
  available: boolean; revision: number; indexRevision: number; sourceRevision: number; target?: MapTarget;
  searchRequest: number; searchPanel: ReactNode; searchOpen: boolean;
  onRecord: (record: HistoryRecord) => void; onProject: (project: Project) => void;
  onNavigate: (page: 'devices' | 'games') => void; onManage: () => void;
  onExplore: (category: MapCategory, filter?: MemoryFilter['category']) => void;
  onGit: (project: Project) => void; activeId?: string;
}) {
  const { status: connectStatus } = useConnect();
  const [selectedCategory, setCategory] = useState<MapCategory>();
  const [branches, setBranches] = useState<Partial<Record<MapCategory, BranchState>>>({});
  const [attempt, setAttempt] = useState(0);
  const [trail, setTrail] = useState<string[]>([]);
  const [panel, setPanel] = useState(false);
  const [externalSelection, setExternal] = useState<{ target: MapTarget; sourceRevision: number }>();
  const [projectBranch, setProjectBranch] = useState<{ id: string; value: MapBranch; sourceRevision: number }>();
  const [page, setPage] = useState(0);
  const [filter, setFilter] = useState('');
  const [list, setList] = useState(false);
  const shell = useRef<HTMLElement>(null);
  const lastTarget = useRef<MapTarget>(undefined);
  const lastSearchRequest = useRef(0);
  const appliedSourceRevision = useRef(sourceRevision);
  const restoreFocus = useRef(false);
  const returnTo = useRef<HTMLElement>(undefined);
  const focusedNode = useRef<string>(undefined);
  const nodeButtons = useRef(new Map<string, HTMLButtonElement>());
  function trackNode(id: string, button: HTMLButtonElement | null) {
    if (button) nodeButtons.current.set(id, button);
    else nodeButtons.current.delete(id);
  }
  const { mode, window } = useMotionSettings();
  const external = externalSelection?.sourceRevision === sourceRevision ? externalSelection.target : undefined;
  const category = external ? ('record' in external ? categoryForRecord(external.record)
    : 'entity' in external ? categoryForIndex(external.entity.kind) : 'projects') : selectedCategory;
  const connectedDevices = category === 'devices'
    ? connectStatus?.peers.map(peer => peer.fingerprint + ':' + peer.state + ':' + peer.name).join('|') : undefined;

  useEffect(() => {
    if (!category) return;
    let current = true;
    void loadMapBranch(category, available).then(branch => {
      if (current) setBranches(previous => ({ ...previous, [category]: { branch, sourceRevision } }));
    }).catch(error => {
      if (current) setBranches(previous => ({ ...previous,
        [category]: { error: memoryErrorMessage(error, 'Fonte temporariamente indisponível.'), sourceRevision },
      }));
    });
    return () => { current = false; };
  }, [available, attempt, category, sourceRevision, revision, indexRevision, connectedDevices]);

  useEffect(() => {
    if (!target || target === lastTarget.current) return;
    lastTarget.current = target;
    setExternal({ target, sourceRevision });
    setPanel(true);
    restoreFocus.current = true;
  }, [target, sourceRevision]);

  useEffect(() => {
    if (searchRequest === lastSearchRequest.current) return;
    lastSearchRequest.current = searchRequest;
    setExternal(undefined);
    setPanel(false);
  }, [searchRequest]);

  useEffect(() => {
    if (appliedSourceRevision.current === sourceRevision) return;
    appliedSourceRevision.current = sourceRevision;
    if (externalSelection) setPanel(false);
    setExternal(undefined);
  }, [sourceRevision]);

  const cached = category ? branches[category] : undefined;
  const branch = cached?.sourceRevision === sourceRevision ? cached : undefined;
  const currentCategory = mapCategories.find(item => item.id === category);
  const sourceNodes = branch?.branch?.nodes ?? [];
  const externalNode = external && ('record' in external ? recordNode(external.record)
    : 'entity' in external ? indexedNode(external.entity) : projectNode(external.project));
  const locatedPath = externalNode ? findNodePath(sourceNodes, externalNode.id) : undefined;
  const firstNodes = externalNode && !locatedPath && !sourceNodes.some(node => node.id === externalNode.id)
    ? [externalNode, ...sourceNodes] : sourceNodes;
  const activeTrail = locatedPath ?? (externalNode ? [externalNode.id] : trail);
  const selectedProject = firstNodes.find(node => node.id === activeTrail[0] && node.kind === 'project');
  const project = selectedProject?.kind === 'project' ? selectedProject.project : undefined;
  const projectId = project?.id;
  const projectGitEnabled = project?.gitEnabled;
  useEffect(() => {
    if (!projectId) return;
    let current = true;
    void loadProjectBranch(projectId, Boolean(projectGitEnabled)).then(value => {
      if (current) setProjectBranch({ id: projectId, value, sourceRevision });
    });
    return () => { current = false; };
  }, [projectId, projectGitEnabled, sourceRevision, indexRevision]);

  const path: MapNode[] = [];
  let nodes = firstNodes;
  let parent: MapNode | undefined;
  for (const id of activeTrail) {
    const node = nodes.find(item => item.id === id);
    if (!node) break;
    path.push(node);
    if (node.kind === 'project') {
      nodes = projectBranch?.id === projectId && projectBranch?.sourceRevision === sourceRevision ? projectBranch?.value.nodes ?? [] : [];
      parent = node;
    } else if ('children' in node) {
      nodes = node.children;
      parent = node;
    }
  }
  const selected = path.at(-1);
  const shownDetails = panel ? selected : undefined;
  const showSearch = searchOpen && !shownDetails;
  const categoryColor = currentCategory?.color ?? '#b6aaf8';
  const labels = external ? '' : filter.trim().toLocaleLowerCase();
  const matches = nodes.filter(node => node.label.toLocaleLowerCase().includes(labels));
  const lastPage = Math.max(0, Math.ceil(matches.length / pageSize) - 1);
  const matchedIndex = external ? matches.findIndex(node => node.id === selected?.id) : -1;
  const currentPage = external ? Math.max(0, Math.floor(matchedIndex / pageSize)) : Math.min(page, lastPage);
  const visible = matches.slice(currentPage * pageSize, (currentPage + 1) * pageSize);
  const statusNote = parent?.kind === 'project' && projectBranch?.id === projectId
    ? projectBranch?.value.note : !parent ? branch?.branch?.note : undefined;
  const root = category ? focusedRoot : rootPoint;
  const categoryIndex = mapCategories.findIndex(item => item.id === category);
  const categoryPoints: Point[] = category ? mapCategories.map((_, index) => index === categoryIndex
    ? [34, 50] : [33, focusedRows[index > categoryIndex ? index - 1 : index]]) : radial;
  const selectedPoint = categoryPoints[categoryIndex];
  const childPoints: Point[] = visible.map((_, index) => [81, 50 + (index - (visible.length - 1) / 2) * 21]);

  function selectCategory(id?: MapCategory) {
    setCategory(id);
    setTrail([]);
    setPage(0);
    setFilter('');
    setPanel(false);
    setExternal(undefined);
  }

  function selectNode(node: MapNode) {
    if (shownDetails?.id === node.id) {
      shell.current?.querySelector<HTMLElement>('.neural-details')?.focus();
      return;
    }
    const ancestors = parent ? path.slice(0, path.indexOf(parent) + 1).map(item => item.id) : [];
    const expands = node.kind === 'project' || 'children' in node;
    setCategory(category);
    setTrail([...ancestors, node.id]);
    setExternal(undefined);
    setPanel(true);
    if (expands || external) { setPage(expands ? 0 : currentPage); setFilter(''); }
    focusedNode.current = node.id;
    restoreFocus.current = true;
  }

  function backTo(index: number) {
    setCategory(category);
    setTrail(path.slice(0, index + 1).map(item => item.id));
    setExternal(undefined);
    setPanel(false);
    setPage(0);
    setFilter('');
    restoreFocus.current = true;
  }

  useLayoutEffect(() => {
    if (!restoreFocus.current) return;
    restoreFocus.current = false;
    const element = shell.current;
    const origin = returnTo.current;
    returnTo.current = undefined;
    if (origin?.getClientRects().length) {
      origin.focus({ preventScroll: true });
      origin.scrollIntoView({ block: 'nearest' });
      return;
    }
    const original = focusedNode.current ? nodeButtons.current.get(focusedNode.current) : undefined;
    const destination = (shownDetails && element?.querySelector<HTMLElement>('.neural-details')) || original ||
      (showSearch && element?.querySelector<HTMLElement>('.memory-search-panel')) ||
      element?.querySelector<HTMLElement>('[data-map-parent]') || element?.querySelector<HTMLElement>('[data-map-category][aria-pressed="true"]') ||
      element?.querySelector<HTMLElement>('[data-map-category]');
    destination?.focus({ preventScroll: true });
    if (shownDetails) destination?.scrollIntoView({ block: 'nearest' });
  });

  function closeDetails() {
    returnTo.current = external?.origin;
    setExternal(undefined);
    setPanel(false);
    restoreFocus.current = true;
  }

  function openParent() {
    if (!parent) return;
    setCategory(category);
    setTrail(path.slice(0, path.indexOf(parent) + 1).map(node => node.id));
    setExternal(undefined);
    setPanel(true);
    focusedNode.current = parent.id;
    restoreFocus.current = true;
  }

  function childButton(node: MapNode, point?: Point) {
    return <button key={node.id} type="button" className="neural-node neural-child"
      style={point ? pointStyle(point, categoryColor) : undefined}
      aria-pressed={shownDetails?.id === node.id} data-relation={node.relation} ref={button => trackNode(node.id, button)}
      onClick={() => selectNode(node)}>
      <Icon name={node.icon} /><span>{maskedText(node.label)}</span>
    </button>;
  }

  return <section className="neural-map" ref={shell} aria-labelledby="neural-map-title"
    data-motion-active={window.visible && mode !== 'economy' && mode !== 'reduced' && mode !== 'off' || undefined}
    onKeyDown={event => {
      if (event.key === 'Escape' && shownDetails) { event.preventDefault(); closeDetails(); }
    }}>
    <header className="neural-map-header">
      <div>
        <h2 id="neural-map-title">Explore sua memória</h2>
      </div>
      <button type="button" className="ui-button memory-quiet-action" aria-pressed={list} onClick={() => setList(value => !value)}>
        <Icon name={list ? 'map' : 'list'} /> {list ? 'Visualizar mapa' : 'Visualizar lista'}
      </button>
    </header>
    {category && <div className="neural-map-tools">
      <nav aria-label="Caminho no mapa" className="neural-breadcrumb">
        <button type="button" className="ui-button memory-quiet-action" onClick={() => selectCategory()}>Mapa</button>
        <Icon name="chevron" />
        <button type="button" className="ui-button memory-quiet-action" aria-current={!path.length ? 'location' : undefined}
          onClick={() => selectCategory(category)}>{currentCategory?.label}</button>
        {path.map((node, index) => <span key={node.id}>
          <Icon name="chevron" /><button type="button" className="ui-button memory-quiet-action"
            aria-current={index === path.length - 1 ? 'location' : undefined} onClick={() => backTo(index)}>{maskedText(node.label)}</button>
        </span>)}
      </nav>
      {nodes.length > 4 && !external && <label className="neural-node-filter"><Icon name="search" />
        <input type="search" aria-label="Filtrar nós deste ramo" placeholder="Filtrar neste ramo" value={filter}
          onChange={event => { setFilter(event.target.value); setPage(0); }} />
      </label>}
    </div>}
    <div className="neural-map-layout" data-details={Boolean(shownDetails) || undefined} data-search={showSearch || undefined}>
      <div>
        <div className="neural-diagram" data-expanded={Boolean(category) || undefined} data-list={list || undefined}>
          {!list && <svg aria-hidden="true" focusable="false" viewBox="0 0 1000 500" preserveAspectRatio="none" className="neural-filaments">
            {mapCategories.map((item, index) => <Filament key={item.id} from={root} to={categoryPoints[index]}
              color={item.color} active={!category || item.id === category} fromMind />)}
            {selectedPoint && parent && <Filament from={selectedPoint} to={parentPoint} color={categoryColor} active growing
              relation={parent.relation} />}
            {selectedPoint && visible.map((node, index) => <Filament key={node.id} from={parent ? parentPoint : selectedPoint}
              to={childPoints[index]} color={categoryColor} active growing relation={node.relation} />)}
          </svg>}
          <div className="neural-mind" style={pointStyle(root)}>
            <SyncMind />
            {category && !list && <button className="neural-mind-reset" type="button" title="Recolher ramificações"
              aria-label="Recolher ramificações" onClick={() => {
                selectCategory();
                shell.current?.querySelector<HTMLButtonElement>(`[data-map-category="${category}"]`)?.focus({ preventScroll: true });
              }} />}
          </div>
          {mapCategories.map((item, index) => {
            const cached = branches[item.id];
            const source = cached?.sourceRevision === sourceRevision ? cached : undefined;
            const count = source?.branch?.nodes.length ?? 0;
            const hints: Record<MapCategory, string> = {
              projects: count + (count === 1 ? ' autorizado' : ' autorizados'),
              files: count + (count === 1 ? ' tipo' : ' tipos'),
              apps: count + (count === 1 ? ' aplicativo' : ' aplicativos'),
              activity: count + (count === 1 ? ' grupo' : ' grupos'),
              devices: count + (count === 1 ? ' dispositivo' : ' dispositivos'),
              games: count + (count === 1 ? ' jogo' : ' jogos'),
            };
            const hint = source?.error || (count ? hints[item.id] :
              source?.branch?.note ?? (source?.branch ? 'Sem registros' : category === item.id ? 'Consultando…' : ''));
            return <button key={item.id} type="button" className="neural-node neural-category"
              style={pointStyle(categoryPoints[index], item.color)} data-map-category={item.id} data-has-content={count > 0 || undefined}
              title={hint ? item.label + ' · ' + hint : item.label} aria-pressed={category === item.id}
              onClick={() => selectCategory(item.id === category ? undefined : item.id)}>
              <Icon name={item.icon} /><span>{item.label}</span>{hint && <small>{hint}</small>}
            </button>;
          })}
          {parent && !list && <button type="button" className="neural-node neural-parent" data-map-parent ref={button => trackNode(parent.id, button)}
            style={pointStyle(parentPoint, categoryColor)} onClick={openParent}>
            <Icon name={parent.icon} /><span>{maskedText(parent.label)}</span>
          </button>}
          {list ? <div className="neural-list-results">{visible.map(node => childButton(node))}</div>
            : visible.map((node, index) => childButton(node, childPoints[index]))}
        </div>
        {category && <footer className="neural-map-footer">
          <div aria-live="polite">
            {branch?.error ? <p>{branch.error} <button type="button" className="ui-button memory-quiet-action"
              onClick={() => setAttempt(value => value + 1)}>Tentar novamente</button></p>
              : !branch || parent?.kind === 'project' &&
                (projectBranch?.id !== projectId || projectBranch?.sourceRevision !== sourceRevision) ? <p className="motion-loading">Consultando fontes…</p>
              : statusNote ? <p>{statusNote}</p>
              : !matches.length && <p>{labels ? 'Nenhum nó corresponde ao filtro.' : parent ? 'Não há registros neste ramo.' : emptyLabels[category]}</p>}
          </div>
          {lastPage > 0 && !external && <div className="neural-pages">
            <button type="button" className="icon-button" aria-label="Nós anteriores" disabled={currentPage === 0}
              onClick={() => setPage(currentPage - 1)}><Icon name="chevron" /></button>
            <span>{currentPage + 1} / {lastPage + 1}</span>
            <button type="button" className="icon-button" aria-label="Próximos nós" disabled={currentPage === lastPage}
              onClick={() => setPage(currentPage + 1)}><Icon name="chevron" /></button>
          </div>}
          {category === 'projects' ? shownDetails?.kind !== 'project' && <button type="button" className="ui-button memory-quiet-action" disabled={!available}
            onClick={onManage}>Gerenciar projetos</button>
            : category === 'devices' || category === 'games' ? !shownDetails && <button type="button" className="ui-button memory-quiet-action"
              onClick={() => onNavigate(category)}>{category === 'devices' ? 'Abrir Dispositivos' : 'Abrir Biblioteca'}</button>
            : <button type="button" className="ui-button memory-quiet-action" disabled={!available}
              onClick={() => onExplore(category, parent?.id === 'download' ? 'download' : undefined)}>Ver mais registros</button>}
        </footer>}
      </div>
      {shownDetails && <NeuralMapDetails key={shownDetails.id} node={shownDetails} onClose={closeDetails}
        onRecord={onRecord} onProject={onProject} onNavigate={onNavigate} onManage={onManage} onGit={onGit} activeId={activeId} revision={sourceRevision + indexRevision} />}
      <Activity mode={showSearch ? 'visible' : 'hidden'}>{searchPanel}</Activity>
    </div>
  </section>;
}
