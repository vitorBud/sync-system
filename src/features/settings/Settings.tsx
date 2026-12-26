import { useEffect, useState } from 'react';
import { useMotionSettings } from '../../design-system/motion/MotionProvider';
import { motionModes } from '../../design-system/motion/preferences';
import { macTitlebar, native } from '../../platform/window';
import { loginItemStatus, setLoginItem, type LoginItemStatus } from './loginItem';
import { useConnect } from '../connect/useConnect';
import { About } from './About';
import { ActionLog } from './ActionLog';
import { LanguageSetting } from './LanguageSetting';
import { NotificationSettings } from './NotificationSettings';
import { Usage } from './Usage';

function runtimeLabel() {
  const agent = navigator.userAgent;
  if (/Windows/.test(agent)) return native ? 'Windows · WebView2' : 'Windows · navegador';
  if (/Macintosh/.test(agent)) return native ? 'macOS · WKWebView' : 'macOS · navegador';
  if (/Linux/.test(agent)) return native ? 'Linux · WebKitGTK' : 'Linux · navegador';
  return native ? 'Desktop · motor não identificado' : 'Navegador';
}

export function LoginItemSetting() {
  const [status, setStatus] = useState<LoginItemStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState('');
  const system = macTitlebar ? 'macOS' : 'Windows';

  useEffect(() => {
    let alive = true;
    loginItemStatus().then(next => { if (alive) setStatus(next); }).catch(() => { if (alive) setStatus({ supported: false, enabled: false }); });
    return () => { alive = false; };
  }, []);

  async function toggle() {
    if (!status) return;
    setBusy(true);
    setMessage('');
    try {
      const next = await setLoginItem(!status.enabled);
      setStatus(next);
      setMessage(next.enabled ? `O Sync System vai abrir minimizado quando você entrar no ${system}.` : `O Sync System não abre mais com o ${system}.`);
    } catch (error) {
      setMessage(String(error instanceof Error ? error.message : error));
    } finally {
      setBusy(false);
    }
  }

  const unsupported = status !== null && !status.supported;
  return <div className="module-panel glass-surface preference-line">
    <div>
      <h2 id="login-item-title">Iniciar com o {system}</h2>
      <p id="login-item-help">{unsupported
        ? macTitlebar ? 'Instale o Sync System em Aplicativos para usar esta opção.' : 'Indisponível neste sistema.'
        : 'Abre o Sync System minimizado ao entrar na sua conta, para manter o Connect e as automações ativos.'}</p>
      {message && <p role="status">{message}</p>}
    </div>
    <button className="switch" type="button" role="switch" aria-checked={status?.enabled ?? false}
      aria-labelledby="login-item-title" aria-describedby="login-item-help"
      disabled={!status || unsupported || busy} onClick={() => void toggle()}>
      <span />
    </button>
  </div>;
}

export function Settings({ onOpenDevices, onOpenSetup }: { onOpenDevices: () => void; onOpenSetup: () => void }) {
  const { status } = useConnect();
  const { preference, mode, systemReduced, window, setPreference, orb } = useMotionSettings();
  const [report, setReport] = useState('');
  const options = preference === 'off' ? [...motionModes, { value: 'off', label: 'Desativado (preferência anterior)' } as const] : motionModes;

  function refreshDiagnostics() {
    const sample = orb.current;
    const engine = /(?:Chrome|Chromium|Edg)\/([0-9.]+)/.exec(navigator.userAgent);
    const webKit = /AppleWebKit\/([0-9.]+)/.exec(navigator.userAgent);
    setReport([
      runtimeLabel(),
      engine ? 'Chromium informado · ' + engine[1] : webKit ? 'WebKit informado · ' + webKit[1] : '',
      `Modo escolhido · ${preference}`,
      `Modo efetivo · ${mode}`,
      `Redução de movimento do sistema · ${systemReduced ? 'ativa' : 'inativa'}`,
      `Janela · ${window.visible ? 'visível' : 'oculta'} · ${window.source}`,
      `Foco · ${window.focused ? 'sim' : 'não'}`,
      `Documento · ${document.visibilityState}`,
      `Canvas · ${sample?.context ?? 'sem amostra'}`,
      `SyncOrb · ${sample?.state ?? 'sem amostra'}`,
      sample ? `Última posição da esfera · ${sample.inView ? 'na área visível' : 'fora da área visível'}` : '',
      sample ? `Qualidade · ${sample.quality} · ${sample.particles} fios da malha · ${sample.size} CSS px · escala ${sample.pixelRatio}` : '',
      sample?.fps === undefined ? '' : `Última amostra · ${sample.fps} FPS do canvas · ${sample.frameMs} ms entre callbacks · ${sample.paintMs} ms por desenho`,
      `Observadores · Resize ${typeof ResizeObserver === 'function'} · Intersection ${typeof IntersectionObserver === 'function'}`,
      `Web Animations · ${typeof HTMLElement.prototype.animate === 'function'}`,
    ].filter(Boolean).join('\n'));
  }

  return <section className="module preferences-view" aria-labelledby="preferences-title">
    <header className="module-header"><h1 id="preferences-title">Configurações</h1></header>
    {native && <div className="module-panel glass-surface"><LanguageSetting /></div>}
    <div className="module-panel glass-surface preference-line">
      <div>
        <h2><label htmlFor="sync-motion">Movimento da interface</label></h2>
        <p id="sync-motion-help">Controla a esfera e as transições. Depois de 20 segundos sem uso, os efeitos de fundo descansam para poupar energia, menos no modo Completo. O movimento reduzido do sistema tem prioridade.</p>
        {systemReduced && <p role="status">O sistema está solicitando movimento reduzido.</p>}
      </div>
      <select className="orb-motion-select" id="sync-motion" value={preference} aria-describedby="sync-motion-help"
        onChange={event => {
          const selected = options.find(option => option.value === event.target.value);
          if (selected) setPreference(selected.value);
        }}>
        {options.map(option => <option key={option.value} value={option.value}>{option.label}</option>)}
      </select>
    </div>
    <details className="module-panel glass-surface motion-diagnostics" onToggle={event => {
      if (event.currentTarget.open) refreshDiagnostics();
    }}>
      <summary className="module-summary">Diagnóstico de movimento</summary>
      <p>Abra a Visão Geral durante alguns segundos para gerar uma amostra da esfera.</p>
      <pre aria-label="Diagnóstico local">{report}</pre>
      <button className="ui-button" type="button" onClick={refreshDiagnostics}>Atualizar diagnóstico</button>
    </details>
    {native && <div className="module-panel glass-surface preference-line">
      <div><h2>Configuração inicial</h2><p>Nome, Connect, pareamento, pastas e início com o sistema, em cinco passos.</p></div>
      <button className="ui-button" type="button" onClick={onOpenSetup}>Abrir configuração</button>
    </div>}
    {native && <LoginItemSetting />}
    {native && <NotificationSettings />}
    {native && <div className="module-panel glass-surface preference-line">
      <div><h2>Fora de casa</h2>
        <p>{status?.internet?.enabled ? 'Conexão pela internet ligada. ' : ''}{status?.privateListenerReady ? 'Recebimento pela rede privada ativo.' : status?.privateListener
          ? 'Aguardando disponibilidade do endereço privado.' : 'A internet e a rede privada são configuradas em Dispositivos.'}</p></div>
      <button className="ui-button" type="button" onClick={onOpenDevices}>Abrir Dispositivos</button>
    </div>}
    {native && <ActionLog />}
    {native && <Usage />}
    {native && <About />}
  </section>;
}
