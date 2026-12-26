import { Icon } from '../../components/layout/Icon';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { formatDateTime } from '../memory/time';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import type { Offer, Space } from './api';
import { gitFacts, steps } from './text';

export function ContinueHere({ offers, spaces, nameOf, busy, onJoin, onOpen, onReopen, onAdopt }: {
  offers: readonly Offer[]; spaces: readonly Space[]; nameOf: (peer: string) => string; busy: boolean;
  onJoin: (offer: Offer) => void; onOpen: (id: string) => void; onReopen: (id: string) => void; onAdopt: (offer: Offer, url: string) => void;
}) {
  // Um só destaque. Com a pasta já escolhida, ele fica no cartão do projeto.
  const first = offers.find(offer => !spaces.some(space => space.id === offer.id));
  return <section className="workspace-continue" aria-labelledby="workspace-continue-title">
    <h2 id="workspace-continue-title">Continuar aqui</h2>
    <ul>
      {offers.map(offer => {
        const space = spaces.find(item => item.id === offer.id);
        const { git, recent, note } = offer.context;
        const left = steps(offer, space);
        const links = space ? offer.context.links.filter(link => !space.shelf.some(item => item.url === link.url)) : [];
        const peer = nameOf(offer.peer);
        return <li key={offer.id} className="module-panel glass-surface">
          <div className="workspace-continue-head">
            <div><h3><PrivateText value={offer.name} /></h3>
              <p>{offer.context.atUtcMs ? `${peer}, última mudança em ${formatDateTime(offer.context.atUtcMs)}` : peer}</p></div>
            {space ? <div className="device-actions">
              <button type="button" className="ui-button" disabled={busy} onClick={() => onOpen(space.id)}>Ver projeto</button>
              <button type="button" className="ui-button" disabled={busy}
                aria-label={`Reabrir a sessão de ${maskedText(space.name)}`} onClick={() => onReopen(space.id)}><Icon name="connect" />Reabrir sessão</button>
            </div> : <button type="button" className={'ui-button' + (offer === first ? ' ui-button-primary' : '')} disabled={busy}
              onClick={() => onJoin(offer)}><Icon name="folder" />Escolher pasta aqui</button>}
          </div>
          {!offer.responding && <p className="workspace-stale">Esse computador não responde agora. Isto é o que ele mostrou em {formatDateTime(offer.receivedAtUtcMs)}.</p>}
          <ul className="workspace-facts" aria-label="Como estava lá">
            {git && <li><Icon name="branch" />{git.branch ? <PrivateText value={git.branch} /> : 'Fora de uma branch'}</li>}
            {git && gitFacts(git).map(fact => <li key={fact}>{fact}</li>)}
          </ul>
          {note && <p className="workspace-note"><strong>O que falta:</strong> <PrivateText value={note} /></p>}
          {recent.length > 0 && <p className="workspace-recent"><strong>Últimos arquivos:</strong> <PrivateText value={recent.slice(0, 4).join(', ')} /></p>}
          {links.length > 0 && <div className="workspace-steps"><strong>Páginas que você usava lá</strong>
            <ul className="workspace-names">{links.map(link => <li key={link.url}><PrivateText value={link.label} />
              <SensitiveValue kind="endpoint" label={`Endereço de ${maskedText(link.label)}`} value={link.url} />
              <button type="button" className="ui-button" disabled={busy} aria-label={`Usar ${maskedText(link.label)} aqui`} onClick={() => onAdopt(offer, link.url)}>Usar aqui</button></li>)}</ul></div>}
          {left.length > 0 && <div className="workspace-steps"><strong>Para continuar aqui</strong>
            <ol>{left.map(step => <li key={step}>{step}</li>)}</ol></div>}
          {!space && <small>Já tem uma cópia do projeto neste computador? Escolha essa pasta. Se não tem, crie uma pasta vazia. Nada é copiado antes da prévia.</small>}
        </li>;
      })}
    </ul>
  </section>;
}
