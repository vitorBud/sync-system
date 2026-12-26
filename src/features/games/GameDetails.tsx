import { useId, useState } from 'react';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { DialogError } from '../../components/feedback';
import { Icon } from '../../components/layout/Icon';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { formatSize } from '../connect/transferText';
import { formatDateTime } from '../memory/time';
import { gamesApi, type Library, type Title } from './api';
import { GameArtwork } from './GameArtwork';
import { achievementsText, activityText, count, durationText, sourceNames } from './text';
import type { Perform } from './Games';

export function GameDetails({ title, library, busy, perform, nameOf, onPlay, onPlayThere, onClose }: {
  title: Title; library: Library; busy: boolean; perform: Perform; nameOf: (fingerprint: string) => string;
  onPlay: (id: string) => void; onPlayThere: (fingerprint: string) => void; onClose: () => void;
}) {
  const id = useId();
  const [collection, setCollection] = useState('');
  const name = maskedText(title.name);
  const apart = title.copies.some(copy => copy.apart);
  const separable = title.copies.length + title.elsewhere.length > 1;
  const first = title.copies[0];

  return <Dialog className="game-dialog" title={<PrivateText value={title.name} />} busy={busy} onCancel={onClose}>
    {close => <>
      <DialogError />
      <div className="game-dialog-top">
        <GameArtwork game={title} />
        <dl className="game-facts">
          <div><dt>Última atividade</dt><dd>{title.lastActivity ? activityText(title.lastActivity) : 'Desconhecida'}</dd></div>
          <div data-from="steam"><dt>Steam informa</dt>
            <dd>{title.steam ? durationText(title.steam.minutes * 60) : library.steam ? 'Este jogo não está na sua conta' : 'Conta não conectada'}</dd></div>
          {title.steam && <div data-from="steam"><dt>Conquistas na Steam</dt><dd>{achievementsText(title.steam)}</dd></div>}
          <div data-from="measured"><dt>Medido pelo SYNC neste computador</dt>
            <dd>{title.measured ? `${durationText(title.measured.seconds)} em ${count(title.measured.sessions, 'vez', 'vezes')}`
              : library.measuringSinceUtcMs === null ? 'Medição desligada' : 'Nada medido ainda'}</dd></div>
        </dl>
      </div>

      <h3 id={id + 'copies'}>Onde está instalado</h3>
      <ul className="game-copies" aria-labelledby={id + 'copies'}>
        {title.copies.map(copy => <li key={copy.id}>
          <div><strong>{sourceNames[copy.source]}</strong>
            <small>Este computador{copy.running && ' · aberto agora'}</small>
            <small>{copy.sizeBytes === null ? 'A plataforma não informa o espaço'
              : `${formatSize(copy.sizeBytes)}, ${copy.sizeMeasuredAtUtcMs === null ? 'segundo a plataforma' : `medido em ${formatDateTime(copy.sizeMeasuredAtUtcMs)}`}`}</small></div>
          <div className="device-actions">
            {copy.measurable && (copy.sizeBytes === null || copy.sizeMeasuredAtUtcMs !== null) && <button type="button" className="ui-button" disabled={busy}
              aria-label={`Medir o espaço da cópia ${sourceNames[copy.source]}`} onClick={() => void perform(() => gamesApi.measureSize(copy.id))}>
              <Icon name="storage" />{copy.sizeBytes === null ? 'Medir espaço' : 'Medir de novo'}</button>}
            {(separable || copy.apart) && <button type="button" className="ui-button" disabled={busy}
              aria-label={`${copy.apart ? 'Juntar pelo nome' : 'Separar'} a cópia ${sourceNames[copy.source]}`}
              onClick={() => close(() => { onClose(); void perform(() => gamesApi.setApart(copy.id, !copy.apart),
                copy.apart ? 'A cópia voltou a se juntar pelo nome.' : 'A cópia virou um jogo separado.'); })}>{copy.apart ? 'Juntar pelo nome' : 'Separar'}</button>}
            {copy.source === 'manual' && <button type="button" className="ui-button" disabled={busy}
              onClick={() => close(() => { onClose(); void perform(() => gamesApi.removeGame(copy.id), 'Jogo retirado da Biblioteca. O arquivo continua no lugar.'); })}>Retirar</button>}
            {title.copies.length > 1 && <button type="button" className="ui-button" disabled={busy}
              aria-label={`Jogar ${name} pela cópia ${sourceNames[copy.source]}`} onClick={() => onPlay(copy.id)}>Jogar</button>}
          </div>
        </li>)}
        {title.elsewhere.map((copy, index) => <li key={copy.fingerprint + copy.source + index}>
          <div><strong>{sourceNames[copy.source]}</strong><small>{nameOf(copy.fingerprint)}</small>
            <small>{copy.sizeBytes === null ? 'Espaço não informado' : `${formatSize(copy.sizeBytes)}, segundo esse computador`}</small></div>
          <div className="device-actions"><button type="button" className="ui-button" disabled={busy}
            onClick={() => close(() => { onClose(); onPlayThere(copy.fingerprint); })}><Icon name="power" />Jogar lá</button></div>
        </li>)}
      </ul>
      {separable && !apart && <p className="module-note">Cópias com o mesmo nome aparecem juntas. Se não forem o mesmo jogo, use Separar.</p>}

      {!library.recordsUnavailable && <>
        <h3 id={id + 'collections'}>Coleções</h3>
        <div className="game-collections" role="group" aria-labelledby={id + 'collections'}>
          {library.collections.map(item => <label className="check-label" key={item.id}>
            <input type="checkbox" checked={title.collections.includes(item.id)} disabled={busy}
              onChange={event => void perform(() => gamesApi.collect(item.id, title.key, event.target.checked))} />
            <PrivateText value={item.name} /></label>)}
          <form className="inline-input" onSubmit={event => {
            event.preventDefault();
            void perform(async () => {
              await gamesApi.collect(await gamesApi.saveCollection(null, collection), title.key, true);
              setCollection('');
            });
          }}>
            <input aria-label="Nome da nova coleção" placeholder="Nova coleção" maxLength={60} value={collection} disabled={busy}
              onChange={event => setCollection(event.target.value)} />
            <button type="submit" className="ui-button" disabled={busy || !collection.trim()}><Icon name="add" />Criar e adicionar</button>
          </form>
        </div>
      </>}

      <div className="sync-dialog-actions">
        <DialogDismiss className="ui-button" disabled={busy}>Fechar</DialogDismiss>
        <button type="button" className="ui-button" disabled={busy} aria-pressed={title.favorite}
          onClick={() => void perform(() => gamesApi.favorite(title.key, !title.favorite))}>{title.favorite ? '★ Favorito' : '☆ Favoritar'}</button>
        {first && <button type="button" className="ui-button ui-button-primary" disabled={busy} onClick={() => onPlay(first.id)}>
          Jogar{title.copies.length > 1 && ` pela ${sourceNames[first.source]}`}</button>}
      </div>
    </>}
  </Dialog>;
}
