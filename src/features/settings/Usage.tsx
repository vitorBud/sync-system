import { useState } from 'react';
import { invoke } from '../../platform/invoke.ts';
import { formatSize } from '../connect/transferText';
import { databaseText, processText, timingText, type UsageReport } from './usageText';

/** Só números e nomes fixos do SYNC. Nada aqui identifica pastas, computadores ou endereços. */
export function Usage() {
  const [report, setReport] = useState<UsageReport>();
  const [message, setMessage] = useState('');
  const [busy, setBusy] = useState(false);

  async function run(task: () => Promise<string>) {
    setBusy(true);
    setMessage('');
    try { setMessage(await task()); }
    catch (cause) { setMessage(typeof cause === 'string' ? cause : 'Não foi possível medir o uso agora.'); }
    finally { setBusy(false); }
  }
  async function read() {
    setReport(await invoke<UsageReport>('diagnostics_read'));
    return '';
  }
  async function compact() {
    const freed = await invoke<number>('diagnostics_compact');
    await read();
    return freed ? `${formatSize(freed)} voltaram para o disco.` : 'Os bancos já estavam compactos.';
  }
  async function save() {
    return await invoke<boolean>('diagnostics_export') ? 'Relatório salvo no local escolhido.' : '';
  }

  return <details className="module-panel glass-surface action-log" onToggle={event => {
    if (event.currentTarget.open) void run(read);
  }}>
    <summary className="module-summary">Uso do computador</summary>
    <p>Medido só neste computador e nunca enviado. O processador e a memória são do SYNC, sem a parte que desenha a interface.</p>
    {report ? <div className="logs-list" aria-busy={busy}>
      <div className="log-row"><strong>Este processo</strong>
        {processText(report).map(line => <small key={line}>{line}</small>)}</div>
      {report.databases.map(database => {
        const { title, detail } = databaseText(database);
        return <div key={database.name} className="log-row"><strong>{title}</strong><small>{detail}</small>
          {database.large && <small>Este banco passou de 1 GiB.{database.name === 'memory' && ' Para reduzir, diminua o tempo de retenção na Memória.'}</small>}</div>;
      })}
      {report.timings.map(timing => {
        const { title, detail } = timingText(timing);
        return <div key={timing.name} className="log-row"><strong>{title}</strong><small>{detail}</small></div>;
      })}
    </div> : busy && <p>Medindo por um segundo…</p>}
    <p role="status">{message}</p>
    <div className="action-log-buttons">
      <button className="ui-button" type="button" disabled={busy} onClick={() => void run(read)}>Medir de novo</button>
      <button className="ui-button" type="button" disabled={busy} onClick={() => void run(compact)}>Compactar bancos</button>
      <button className="ui-button" type="button" disabled={busy} onClick={() => void run(save)}>Exportar relatório</button>
    </div>
  </details>;
}
