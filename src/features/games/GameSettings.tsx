import { useState } from 'react';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { DialogError } from '../../components/feedback';
import { Icon } from '../../components/layout/Icon';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { SensitiveInput, SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { formatDateTime } from '../memory/time';
import { gamesApi, type Collection, type Library } from './api';
import { steamRefreshedText } from './text';
import type { Perform } from './Games';

type Asking = { kind: 'steam' | 'disconnect' | 'clear' } | { kind: 'collection'; collection: Collection } | { kind: 'folder'; folder: string };

export function GameSettings({ library, busy, perform, say }: { library: Library; busy: boolean; perform: Perform; say: (text: string) => void }) {
  const [asking, setAsking] = useState<Asking>();
  const measuring = library.measuringSinceUtcMs !== null;
  const done = () => setAsking(undefined);

  return <>
    <section className="module-panel glass-surface" aria-labelledby="games-steam-title">
      <h2 id="games-steam-title">Conta Steam</h2>
      {library.steam ? <>
        <p>Horas e conquistas da sua conta, pela interface oficial da Steam. O SYNC só consulta quando você pede.</p>
        <div className="setting-row"><div><strong>Conta conectada</strong>
          <small>{library.steam.readAtUtcMs === null ? 'Ainda sem consulta' : `Última consulta em ${formatDateTime(library.steam.readAtUtcMs)}`}</small>
          <small>SteamID <SensitiveValue kind="identifier" label="SteamID" value={library.steam.account} /></small></div>
          <div className="device-actions">
            <button type="button" className="ui-button" disabled={busy} onClick={() => setAsking({ kind: 'disconnect' })}>Desconectar</button>
            <button type="button" className="ui-button" disabled={busy}
              onClick={() => void perform(async () => { say(steamRefreshedText(await gamesApi.refreshSteam())); })}><Icon name="sync" />Atualizar da Steam</button>
          </div></div>
      </> : <>
        <p>Mostra as horas e as conquistas da sua conta. Precisa de uma chave que a própria Steam entrega a você. Sem isso, os jogos instalados aparecem do mesmo jeito.</p>
        <div className="device-actions"><button type="button" className="ui-button" disabled={busy || library.recordsUnavailable} onClick={() => setAsking({ kind: 'steam' })}><Icon name="connect" />Conectar a Steam</button></div>
      </>}
    </section>

    <section className="module-panel glass-surface" aria-labelledby="games-measure-title">
      <h2 id="games-measure-title">Medição de tempo</h2>
      <div className="setting-row">
        <div><strong id="games-measure">Medir o tempo dos jogos neste computador</strong>
          <p id="games-measure-help">A cada 30 segundos, com o SYNC aberto, confere se um programa da pasta de um jogo está em execução. Guarda o jogo e a duração, só aqui.
            Não vê o que acontece no jogo. Atalhos sem pasta conhecida ficam de fora.</p></div>
        <button type="button" className="switch" role="switch" aria-checked={measuring} aria-labelledby="games-measure" aria-describedby="games-measure-help"
          disabled={busy || library.recordsUnavailable} onClick={() => void perform(() => gamesApi.setMeasuring(!measuring), measuring ? 'Medição desligada. Os registros continuam guardados.' : 'Medição ligada.')}><span /></button>
      </div>
      {library.totals.measuredSeconds > 0 && <div className="device-actions"><button type="button" className="ui-button" disabled={busy} onClick={() => setAsking({ kind: 'clear' })}>Apagar os tempos medidos</button></div>}
    </section>

    <section className="module-panel glass-surface" aria-labelledby="games-folders-title">
      <h2 id="games-folders-title">Pastas de jogos</h2>
      <p>Para jogos de fora das plataformas. O SYNC procura um programa em cada pasta dentro da escolhida.</p>
      {library.scanFolders.length > 0 && <ul className="game-folders">
        {library.scanFolders.map((folder, index) => <li key={folder}>
          <SensitiveValue kind="path" label={`Pasta de jogos ${index + 1}`} value={folder} />
          <button type="button" className="ui-button" disabled={busy} aria-label={`Retirar a pasta ${index + 1}`} onClick={() => setAsking({ kind: 'folder', folder })}>Retirar</button>
        </li>)}
      </ul>}
      <div className="device-actions"><button type="button" className="ui-button" disabled={busy} onClick={() => void perform(gamesApi.addFolder, 'Pasta adicionada à Biblioteca.')}>
        <Icon name="folder" />Escolher uma pasta</button></div>
    </section>

    {library.collections.length > 0 && <section className="module-panel glass-surface" aria-labelledby="games-collections-title">
      <h2 id="games-collections-title">Coleções</h2>
      <ul className="game-folders">{library.collections.map(collection => <Rename key={collection.id + collection.name} collection={collection} busy={busy} perform={perform}
        onRemove={() => setAsking({ kind: 'collection', collection })} />)}</ul>
    </section>}

    {asking?.kind === 'steam' && <SteamConnect busy={busy} perform={perform} onClose={done} />}
    {asking?.kind === 'disconnect' && <Confirm title="Desconectar a Steam?" action="Desconectar" busy={busy} onClose={done}
      description="A chave sai do cofre deste computador e as horas e conquistas guardadas aqui são apagadas. A sua conta Steam não muda. Para invalidar a chave, use a página da Steam."
      run={() => perform(gamesApi.disconnectSteam, 'Steam desconectada. A chave e os dados dela foram apagados daqui.')} />}
    {asking?.kind === 'clear' && <Confirm title="Apagar os tempos medidos?" action="Apagar" busy={busy} onClose={done}
      description="Todo o tempo que o SYNC mediu neste computador é apagado e não volta. As horas da Steam não mudam."
      run={() => perform(gamesApi.clearMeasured, 'Tempos medidos apagados.')} />}
    {asking?.kind === 'collection' && <Confirm title={`Remover a coleção ${maskedText(asking.collection.name)}?`} action="Remover" busy={busy} onClose={done}
      description="Os jogos continuam na Biblioteca." run={() => perform(() => gamesApi.removeCollection(asking.collection.id), 'Coleção removida.')} />}
    {asking?.kind === 'folder' && <Confirm title="Retirar esta pasta?" action="Retirar" busy={busy} onClose={done}
      description="Os jogos dela saem da Biblioteca. Os arquivos continuam onde estão." run={() => perform(() => gamesApi.removeFolder(asking.folder), 'Pasta retirada.')} />}
  </>;
}

function Confirm({ title, description, action, busy, run, onClose }: {
  title: string; description: string; action: string; busy: boolean; run: () => Promise<boolean>; onClose: () => void;
}) {
  return <Dialog title={title} description={description} busy={busy} onCancel={onClose}>
    {close => <><DialogError /><div className="sync-dialog-actions">
      <DialogDismiss className="ui-button" disabled={busy}>Cancelar</DialogDismiss>
      <button type="button" className="ui-button ui-button-primary" disabled={busy} onClick={async () => { if (await run()) close(onClose); }}>{action}</button>
    </div></>}
  </Dialog>;
}

function Rename({ collection, busy, perform, onRemove }: { collection: Collection; busy: boolean; perform: Perform; onRemove: () => void }) {
  const [name, setName] = useState<string>();
  const label = maskedText(collection.name);
  if (name === undefined) return <li><PrivateText value={collection.name} /><div className="device-actions">
    <button type="button" className="ui-button" disabled={busy} aria-label={`Renomear ${label}`} onClick={() => setName(collection.name)}><Icon name="edit" />Renomear</button>
    <button type="button" className="ui-button" disabled={busy} aria-label={`Remover ${label}`} onClick={onRemove}>Remover</button></div></li>;
  return <li><form className="inline-input" onSubmit={event => { event.preventDefault(); void perform(() => gamesApi.saveCollection(collection.id, name)).then(fine => { if (fine) setName(undefined); }); }}>
    <input autoFocus aria-label={`Novo nome de ${label}`} maxLength={60} value={name} disabled={busy} onChange={event => setName(event.target.value)} />
    <button type="submit" className="ui-button" disabled={busy || !name.trim()}>Salvar</button>
    <button type="button" className="ui-button" disabled={busy} onClick={() => setName(undefined)}>Cancelar</button>
  </form></li>;
}

function SteamConnect({ busy, perform, onClose }: { busy: boolean; perform: Perform; onClose: () => void }) {
  const [key, setKey] = useState('');
  const [account, setAccount] = useState('');
  const [consent, setConsent] = useState(false);
  return <Dialog className="steam-dialog" title="Conectar a Steam" busy={busy} onCancel={onClose}>
    {close => <form className="device-settings" onSubmit={async event => {
      event.preventDefault();
      if (await perform(() => gamesApi.connectSteam(key, account, consent), 'Steam conectada, com as horas da sua conta. Use Atualizar da Steam para buscar as conquistas.')) {
        setKey('');
        close(onClose);
      }
    }}>
      <DialogError />
      <ol className="steam-steps">
        <li>Abra a página da Steam, entre na sua conta e crie a chave. Se ela pedir um domínio, use um nome à sua escolha.
          <button type="button" className="ui-button" disabled={busy} onClick={() => void perform(gamesApi.steamKeyPage)}><Icon name="share" />Abrir a página da Steam</button></li>
        <li><SensitiveInput kind="secret" label="Chave da Steam" value={key} maxLength={64} disabled={busy} onChange={setKey} /></li>
        <li><SensitiveInput kind="identifier" label="SteamID ou endereço do seu perfil" value={account} maxLength={200} disabled={busy} onChange={setAccount} /></li>
      </ol>
      <h3>O que fica neste computador</h3>
      <ul className="steam-stored">
        <li>A chave, no cofre de senhas do sistema. Ela nunca volta para a tela nem vai para outro computador.</li>
        <li>O SteamID, as horas, a data da última partida e o total de conquistas de cada jogo.</li>
      </ul>
      <p className="module-note">A consulta vai direto deste computador para a Steam, só quando você pede. Desconectar apaga tudo isso daqui. O SYNC não tem ligação com a Valve, e os dados são mostrados como a Steam informa, sem garantia.</p>
      <label className="check-label"><input type="checkbox" checked={consent} disabled={busy} onChange={event => setConsent(event.target.checked)} />
        Permito que o SYNC consulte a minha conta Steam e guarde estes dados aqui.</label>
      <div className="sync-dialog-actions">
        <DialogDismiss className="ui-button" disabled={busy}>Cancelar</DialogDismiss>
        <button type="submit" className="ui-button ui-button-primary" disabled={busy || !consent || !key.trim() || !account.trim()}>{busy ? 'Consultando…' : 'Conectar'}</button>
      </div>
    </form>}
  </Dialog>;
}
