import { Icon } from '../../components/layout/Icon';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { formatSize } from '../connect/transferText';
import { formatDateTime } from '../memory/time';
import { workspaceApi, type Conflict, type Space } from './api';
import { decisions, files, planLines } from './text';
import type { Perform } from './Workspace';

const version = (bytes: number | null) => bytes === null ? 'excluído' : formatSize(bytes);

export function SpaceDecisions({ space, conflicts, nameOf, busy, perform }: {
  space: Space; conflicts?: readonly Conflict[]; nameOf: (peer: string) => string; busy: boolean; perform: Perform;
}) {
  if (!decisions(space)) return null;
  return <section className="module-panel glass-surface workspace-decisions" aria-labelledby="workspace-decisions-title">
    <h2 id="workspace-decisions-title">Esperando você</h2>

    {space.missing > 0 && <article>
      <h3>{files(space.missing)} {space.missing === 1 ? 'sumiu' : 'sumiram'} desta pasta de uma vez</h3>
      <p>A sincronização parou, e nada foi excluído nos outros computadores. Foi você?</p>
      <div className="device-actions">
        <button type="button" className="ui-button ui-button-primary" disabled={busy}
          onClick={() => void perform(() => workspaceApi.settleMissing(space.id, false), 'Os arquivos voltam dos outros computadores que ainda os têm.')}>Trazer de volta</button>
        <button type="button" className="ui-button ui-button-danger" disabled={busy}
          onClick={() => void perform(() => workspaceApi.settleMissing(space.id, true), 'Exclusões confirmadas. Nos outros computadores, os arquivos vão para a área recuperável.')}>Eu excluí mesmo</button>
      </div>
    </article>}

    {space.links.map(link => {
      if (!link.receives || !link.state) return null;
      const { state, peer } = link;
      if (state.kind === 'preview') return <article key={peer}>
        <h3>Prévia da primeira cópia de {nameOf(peer)}</h3>
        <ul className="workspace-plan">{planLines(state.plan).map(line => <li key={line}>{line}</li>)}</ul>
        <p>Nada foi copiado ainda. {state.plan.replace + state.plan.delete > 0 && 'O que for trocado ou sair daqui fica 30 dias na área recuperável.'}</p>
        <div className="device-actions"><button type="button" className="ui-button ui-button-primary" disabled={busy}
          onClick={() => void perform(() => workspaceApi.begin(space.id, peer), 'Primeira cópia iniciada.')}>Começar a receber</button></div>
      </article>;
      if (state.kind === 'deletions') return <article key={peer}>
        <h3>{files(state.count)} {state.count === 1 ? 'foi excluído' : 'foram excluídos'} de uma vez em {nameOf(peer)}</h3>
        <p>De {state.total.toLocaleString('pt-BR')} no total. Nada saiu daqui ainda. Se aceitar, eles vão para a área recuperável por 30 dias.</p>
        <div className="device-actions">
          <button type="button" className="ui-button ui-button-primary" disabled={busy}
            onClick={() => void perform(() => workspaceApi.settleDeletions(space.id, peer, state.set, false), 'Os arquivos ficam aqui.')}>Manter os arquivos</button>
          <button type="button" className="ui-button ui-button-danger" disabled={busy}
            onClick={() => void perform(() => workspaceApi.settleDeletions(space.id, peer, state.set, true), 'Exclusões aceitas. Os arquivos vão para a área recuperável.')}>Aceitar as exclusões</button>
        </div>
      </article>;
      return null;
    })}

    {space.conflicts > 0 && <article>
      <h3>{space.conflicts === 1 ? '1 arquivo mudou nos dois computadores' : `${space.conflicts.toLocaleString('pt-BR')} arquivos mudaram nos dois computadores`}</h3>
      <p>As duas versões estão guardadas. A que você não escolher fica 30 dias na área recuperável.</p>
      <ul className="workspace-rows">
        {conflicts?.map(item => <li key={item.id}>
          <div><strong><PrivateText value={item.path} /></strong>
            <small>Aqui: {version(item.hereBytes)} · {nameOf(item.peer)}: {version(item.thereBytes)} · {formatDateTime(item.atUtcMs)}</small></div>
          <div className="workspace-row-actions">
            {item.thereBytes !== null && <button type="button" className="icon-button" disabled={busy} title="Mostrar a outra versão na pasta" aria-label={`Mostrar a outra versão de ${maskedText(item.path)}`}
              onClick={() => void perform(() => workspaceApi.reveal(item.id))}><Icon name="eye" /></button>}
            <button type="button" className="ui-button" disabled={busy} aria-label={`Ficar com a versão daqui de ${maskedText(item.path)}`}
              onClick={() => void perform(() => workspaceApi.resolve(item.id, 'mine'), 'A versão daqui ficou.')}>A daqui</button>
            <button type="button" className="ui-button" disabled={busy} aria-label={`Ficar com a outra versão de ${maskedText(item.path)}`}
              onClick={() => void perform(() => workspaceApi.resolve(item.id, 'theirs'), 'A outra versão ficou.')}>A de lá</button>
            {item.hereBytes !== null && item.thereBytes !== null && <button type="button" className="ui-button" disabled={busy} aria-label={`Ficar com as duas versões de ${maskedText(item.path)}`}
              onClick={() => void perform(() => workspaceApi.resolve(item.id, 'both'), 'As duas versões ficaram, com nomes diferentes.')}>As duas</button>}
          </div>
        </li>)}
      </ul>
    </article>}
  </section>;
}
