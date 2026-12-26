import { Icon } from '../../components/layout/Icon';
import { pairedNames } from '../../core/connectivity';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import type { Peer } from '../connect/api';
import type { RemoteComputer } from '../controls/api';
import { formatDateTime } from '../memory/time';
import type { Offer } from './api';
import { continuations, gitFacts } from './text';
import './workspace.css';

/** O projeto em que a pessoa mexeu por último em outro computador, na Visão Geral. */
export function ContinueStrip({ offers, peers, computers, onOpen }: {
  offers?: readonly Offer[]; peers: readonly Peer[]; computers: readonly RemoteComputer[]; onOpen: (id: string) => void;
}) {
  const offer = continuations(offers ?? [])[0];
  if (!offer) return null;
  const { git, atUtcMs } = offer.context;
  const peer = pairedNames(computers, peers).get(offer.peer) ?? 'Dispositivo pareado';
  return <section className="workspace-strip glass-surface" aria-label="Continuar de outro computador">
    <Icon name="workspace" />
    <div><strong>Continuar <PrivateText value={offer.name} /></strong>
      <small>{peer}{atUtcMs > 0 && `, ${formatDateTime(atUtcMs)}`}{git?.branch && <> · <PrivateText value={git.branch} /></>}{git && !!git.pending && ` · ${gitFacts(git)[0]}`}</small></div>
    <button type="button" className="ui-button" onClick={() => onOpen(offer.id)}>Continuar aqui</button>
  </section>;
}
