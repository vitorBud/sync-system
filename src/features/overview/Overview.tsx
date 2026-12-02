import { useEffect, useState } from 'react';
import type { Device } from '../../core/devices';
import { native } from '../../platform/window';
import { readAutomationConfig, runAutomationRule, type AutomationRule } from '../automations/api';
import { useControlCenter } from '../controls/useControlCenter';
import type { GuideTopic } from '../guides/Guides';
import { getLightStatus, hasTuyaConnection, setLightPower, type LightStatus } from '../lighting/api';

type AppTab = 'overview' | 'devices' | 'games' | 'automations' | 'guides' | 'personal';

function isReady(status?: string) {
  return status === 'Online' || status === 'Ligado' || status === 'Destino salvo';
}

export function Overview({
  focus,
  onToggleFocus,
  onNavigate,
  onOpenGuide,
}: {
  focus: boolean;
  onToggleFocus: () => void;
  onNavigate: (tab: AppTab) => void;
  onOpenGuide: (topic: GuideTopic) => void;
}) {
  const { catalog, busy, controlCenter } = useControlCenter();
  const [light, setLight] = useState<LightStatus | null>(null);
  const [lightConfigured, setLightConfigured] = useState(false);
  const [rules, setRules] = useState<AutomationRule[]>([]);
  const [note, setNote] = useState('');
  const [selectedNode, setSelectedNode] = useState<'ps5' | 'pc' | 'switch' | 'led'>('ps5');

  useEffect(() => {
    void readAutomationConfig().then(c => setRules(c.rules)).catch(() => {});
    if (!native) return;
    void hasTuyaConnection().then(async ok => {
      setLightConfigured(ok);
      if (ok) setLight(await getLightStatus());
    }).catch(() => {});
  }, []);

  const devices = catalog?.devices ?? [];
  const byId = (id: Device['id']) => devices.find(d => d.id === id);
  const localPc = byId('local_pc');
  const gamerWake = byId('gamer_wake');
  const switchDev = byId('switch_streaming');
  const ps5 = byId('ps5');

  const ps5WakeCap = ps5?.capabilities.find(c => c.actionId === 'wake_ps5');
  const ps5Configured = Boolean(ps5WakeCap?.enabled);
  const ps5Rule = rules.find(r => r.id === 'preset-ps5') ?? rules[0];

  const telemetryItems = [
    { key: 'pc', label: 'Este PC', status: localPc?.status ?? 'Online', active: true, warn: false, tab: 'devices' as AppTab },
    { key: 'ps5', label: 'PS5', status: ps5?.status ?? 'Configurar', active: ps5?.status === 'Ligado', warn: !ps5Configured || ps5?.status === 'Em repouso', tab: 'devices' as AppTab },
    { key: 'switch', label: 'Switch', status: switchDev?.status ?? 'Offline', active: isReady(switchDev?.status), warn: !isReady(switchDev?.status), tab: 'devices' as AppTab },
    { key: 'wol', label: 'PC Gamer', status: gamerWake?.status ?? 'Configurar', active: isReady(gamerWake?.status), warn: !isReady(gamerWake?.status), tab: 'devices' as AppTab },
    { key: 'led', label: 'LED', status: light?.on ? 'Ligada' : lightConfigured ? 'Desligada' : 'Conectar', active: Boolean(light?.on), warn: !lightConfigured, tab: 'devices' as AppTab },
  ];

  async function runPs5Action() {
    if (ps5Configured) {
      setNote('Enviando sinal de despertar para o PS5…');
      await controlCenter.execute({ deviceId: 'ps5', actionId: 'wake_ps5' });
      setNote('Sinal enviado ao PS5.');
    } else {
      onOpenGuide('ps5');
    }
  }

  async function toggleLed() {
    if (!native || !lightConfigured) {
      onNavigate('devices');
      return;
    }
    try {
      const next = await setLightPower(!(light?.on ?? false));
      setLight(next);
    } catch (err) {
      setNote(String(err instanceof Error ? err.message : err));
    }
  }

  async function runQuickScene() {
    if (!ps5Rule || !native) {
      onNavigate('automations');
      return;
    }
    setNote(`Executando ${ps5Rule.name}…`);
    try {
      const res = await runAutomationRule(ps5Rule.id, false);
      setNote(res.summary || `${ps5Rule.name} executada.`);
    } catch (err) {
      setNote(String(err instanceof Error ? err.message : err));
    }
  }

  const readyCount = telemetryItems.filter(i => i.active).length;

  return <div className="overview-grid">
    {/* Hero Row */}
    <section className="hero-panel">
      <div className="hero-left">
        <h1 className="hero-title">VISÃO GERAL</h1>

        <div className="hero-status-list">
          <div className="hero-metric">
            <span className="metric-pct">{Math.round((readyCount / telemetryItems.length) * 100)}%</span>
            <span className="metric-text">ECOSSISTEMA ATIVO</span>
          </div>

          <button type="button" className="alert-pill" onClick={() => ps5Configured ? void runPs5Action() : onOpenGuide('ps5')}>
            <span className="alert-dot" />
            <span>{ps5Configured ? `PS5 · ${ps5?.status ?? 'Pronto'}` : 'PS5 NÃO CONECTADO'}</span>
            <strong>{ps5Configured ? 'Ligar' : 'Tutorial'}</strong>
          </button>

          <div className="hero-metric">
            <span className="metric-done">OK</span>
            <span className="metric-text">PC LOCAL &amp; JOGOS PRONTOS</span>
          </div>
        </div>

        <div className="hero-cta-row">
          <button type="button" className="glow-cta" disabled={busy !== null} onClick={() => void runQuickScene()}>
            {ps5Rule ? `▶ ${ps5Rule.name}` : 'Abrir Automações'}
          </button>
          <button type="button" className="soft-btn" disabled={busy !== null} onClick={() => void controlCenter.refresh()}>
            {busy === 'refresh' ? 'Atualizando…' : 'Atualizar'}
          </button>
        </div>
        {note && <p className="hero-note">{note}</p>}
      </div>

      {/* Interactive Setup Hub Illustration */}
      <div className="hero-visual">
        <div className="hub-stage">
          <svg viewBox="0 0 360 210" className="hub-svg" aria-hidden="true">
            <defs>
              <radialGradient id="hubGlow" cx="50%" cy="55%" r="50%">
                <stop offset="0%" stopColor="#4f86ff" stopOpacity="0.34" />
                <stop offset="100%" stopColor="#4f86ff" stopOpacity="0" />
              </radialGradient>
            </defs>
            <ellipse cx="180" cy="120" rx="145" ry="72" fill="url(#hubGlow)" />
            {/* Desk / Hub outline */}
            <path d="M90 120 L180 72 L270 120 L180 168 Z" fill="#1d2638" stroke="#4f86ff55" strokeWidth="1.5" />
            <path d="M90 120 L180 168 L180 182 L90 134 Z" fill="#151c2a" stroke="#ffffff14" strokeWidth="1" />
            <path d="M270 120 L180 168 L180 182 L270 134 Z" fill="#111724" stroke="#ffffff14" strokeWidth="1" />
            {/* Connection lines */}
            <line x1="180" y1="120" x2="105" y2="62" stroke="#4f86ff66" strokeWidth="1.5" strokeDasharray="4 4" />
            <line x1="180" y1="120" x2="268" y2="68" stroke="#4f86ff66" strokeWidth="1.5" strokeDasharray="4 4" />
            <line x1="180" y1="120" x2="255" y2="162" stroke="#e8873a66" strokeWidth="1.5" strokeDasharray="4 4" />
            <circle cx="180" cy="118" r="18" fill="#22314d" stroke="#5d8eff" strokeWidth="2" />
            <text x="180" y="122" textAnchor="middle" fill="#e8f0ff" fontSize="10" fontWeight="700">PC</text>
          </svg>

          <button type="button" className={'hotspot hs-pc' + (selectedNode === 'pc' ? ' selected' : '')}
            onClick={() => setSelectedNode('pc')}>
            <span>PC</span>
          </button>
          <button type="button" className={'hotspot hs-ps5' + (selectedNode === 'ps5' ? ' selected' : '') + (!ps5Configured ? ' warn' : '')}
            onClick={() => setSelectedNode('ps5')}>
            <span>PS5</span>
          </button>
          <button type="button" className={'hotspot hs-switch' + (selectedNode === 'switch' ? ' selected' : '')}
            onClick={() => setSelectedNode('switch')}>
            <span>SW</span>
          </button>
          <button type="button" className={'hotspot hs-led' + (selectedNode === 'led' ? ' selected' : '')}
            onClick={() => setSelectedNode('led')}>
            <span>LED</span>
          </button>
        </div>

        <div className="hotspot-caption">
          {selectedNode === 'ps5' && <>
            <strong>PlayStation 5 · {ps5?.status ?? 'A configurar'}</strong>
            <button type="button" className="text-link" onClick={() => ps5Configured ? void runPs5Action() : onOpenGuide('ps5')}>
              {ps5Configured ? 'Ligar agora →' : 'Como conectar →'}
            </button>
          </>}
          {selectedNode === 'pc' && <>
            <strong>Este Computador · Online</strong>
            <button type="button" className="text-link" onClick={() => onNavigate('games')}>Abrir jogos →</button>
          </>}
          {selectedNode === 'switch' && <>
            <strong>Switch / Sunshine · {switchDev?.status ?? 'Indisponível'}</strong>
            <button type="button" className="text-link" onClick={() => onOpenGuide('switch')}>Ver pareamento →</button>
          </>}
          {selectedNode === 'led' && <>
            <strong>LED Quarto · {light?.on ? 'Ligada' : lightConfigured ? 'Desligada' : 'Não conectada'}</strong>
            <button type="button" className="text-link" onClick={() => lightConfigured ? void toggleLed() : onOpenGuide('tuya')}>
              {lightConfigured ? (light?.on ? 'Desligar →' : 'Ligar →') : 'Conectar tomada →'}
            </button>
          </>}
        </div>
      </div>
    </section>

    {/* Bottom Bento Row (inspired by Car Electronics + Battery + Voltage + Assistant) */}
    <section className="bento-row">
      {/* Left Wide Card: Ecosystem Vertical Bars */}
      <div className="bento-card bento-wide">
        <div className="bento-head"><span>DISPOSITIVOS DO SETUP</span></div>
        <div className="telemetry-bars">
          {telemetryItems.map(item => (
            <button key={item.key} type="button" className="telemetry-col" onClick={() => onNavigate(item.tab)}>
              <div className={'bar-pill ' + (item.active ? 'is-on' : item.warn ? 'is-warn' : 'is-off')}>
                <span className="bar-fill" />
                <span className="bar-dot">{item.active ? '✓' : item.warn ? '!' : '•'}</span>
              </div>
              <strong>{item.label}</strong>
              <small className={item.warn && !item.active ? 'warn-text' : ''}>{item.status}</small>
            </button>
          ))}
        </div>
      </div>

      {/* Middle Card: PS5 Highlight */}
      <div className="bento-card bento-ps5">
        <div className="bento-head"><span>PLAYSTATION 5</span></div>
        <div className="big-stat">{ps5?.status === 'Ligado' ? 'ON' : ps5?.status === 'Em repouso' ? 'STANDBY' : 'SETUP'}</div>
        <p className="bento-sub">{ps5Configured ? 'Pronto para ligar pela rede' : 'Falta IP e credencial'}</p>
        <button type="button" className="soft-btn full" onClick={() => ps5Configured ? void runPs5Action() : onOpenGuide('ps5')}>
          {ps5Configured ? 'Ligar PS5' : 'Abrir passo a passo'}
        </button>
      </div>

      {/* Right Column: Quick Toggles + Assistant Guide */}
      <div className="bento-stack">
        <div className="bento-mini-row">
          <button type="button" className={'bento-card mini-toggle' + (light?.on ? ' is-on' : '')}
            onClick={() => void toggleLed()}>
            <span>LED QUARTO</span>
            <strong>{light?.on ? 'Ligada' : lightConfigured ? 'Off' : 'Conectar'}</strong>
          </button>
          <button type="button" className={'bento-card mini-toggle' + (focus ? ' is-on' : '')}
            onClick={onToggleFocus}>
            <span>MODO FOCO</span>
            <strong>{focus ? 'Ativo' : 'Livre'}</strong>
          </button>
        </div>

        <div className="bento-card assistant-card">
          <p>
            {!ps5Configured
              ? 'Conecte seu PS5 em 3 passos simples para ligá-lo direto por aqui.'
              : 'Tudo pronto! Use Biblioteca para abrir qualquer jogo do PC ou Automações para criar rotinas.'}
          </p>
          <div className="assistant-actions">
            <button type="button" className="text-link" onClick={() => onOpenGuide('ps5')}>Guia PS5</button>
            <button type="button" className="text-link" onClick={() => onNavigate('games')}>Ver Jogos</button>
          </div>
        </div>
      </div>
    </section>
  </div>;
}
