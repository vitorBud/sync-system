import { useState } from 'react';
import { deviceAvailability, rustdeskStatus, type ConnectionAttempt, type RemoteDevice } from '../../core/connectivity';
import type { Device } from '../../core/devices';
import { formatDateTime } from '../memory/time';
import type { RemoteState } from './api';

export function ConnectivityDetails({ device, remote, attempt, wake }: {
  device: RemoteDevice; remote?: RemoteState; attempt?: ConnectionAttempt; wake?: Device;
}) {
  const [copy, setCopy] = useState('');
  const peer = device.peer;
  const present = deviceAvailability(device, attempt);
  const evidence = peer?.state === 'online'
    ? 'O Connect confirmou comunicação pela rota da rede local.'
    : 'Sem confirmação de uma rota local até este dispositivo.';
  const checked = peer?.lastSeenAtUtcMs != null ? formatDateTime(peer.lastSeenAtUtcMs) : 'Sem registro';
  const methods = rustdeskStatus(device, remote);
  const wakeMessage = wake?.detail ?? 'Vincule o destino em Gerenciamento de energia para consultar o despertar local.';
  const lastError = attempt?.state === 'failed' ? attempt.message : peer?.sync?.receiveError ?? 'Sem erro registrado.';
  const facts = [
    ['Estado', present.label],
    ['Cadastro', device.computer ? 'Salvo neste SYNC.' : 'Dispositivo descoberto pelo Connect.'],
    ['Pareamento', peer ? 'Identidade pareada no Connect.' : 'Sem vínculo com um pareamento atual.'],
    ['Rede', evidence],
    ['Última comunicação do Connect', checked],
    ['Acesso remoto', methods],
    ['Wake-on-LAN', wakeMessage],
    ['Despertar fora da rede', 'Requer um equipamento ou roteador autorizado na rede doméstica.'],
    ['Última falha registrada', lastError],
  ];
  return <details className="device-diagnostics" onToggle={event => { if (!event.currentTarget.open) setCopy(''); }}>
    <summary className="module-summary">Diagnóstico de conectividade</summary>
    <dl className="memory-details">{facts.map(([name, value]) => <div key={name}><dt>{name}</dt><dd>{value}</dd></div>)}</dl>
    <details>
      <summary className="module-note">Detalhes técnicos</summary>
      <p>Connect · TLS autenticado em IPv4 local. RustDesk · rota e sessão confirmadas no cliente externo.</p>
      <p>Wake-on-LAN · UDP local. O SYNC não tem uma rota remota de despertar configurada.</p>
    </details>
    <div className="device-actions">
      <button type="button" className="ui-button" onClick={async () => {
        try {
          await navigator.clipboard.writeText(facts.map(([name, value]) => `${name} · ${value}`).join('\n'));
          setCopy('Diagnóstico copiado.');
        } catch { setCopy('Não foi possível copiar o diagnóstico.'); }
      }}>Copiar diagnóstico</button>
      {copy && <small role="status">{copy}</small>}
    </div>
  </details>;
}
