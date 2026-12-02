import { useEffect, useState } from 'react';
import { native } from '../../platform/window';
import { connectRemoteComputer, readRemoteComputers, type RemoteState } from '../controls/api';
import type { GuideTopic } from '../guides/Guides';
import { readLocalSetup, saveLocalSetup, SetupIcon, SetupPicker, type Setup } from './LocalSetup';

const slots = [
  { x: 75, y: 62 },
  { x: 286, y: 62 },
  { x: 292, y: 147 },
];

type OverviewProps = {
  onNavigate: (tab: 'devices' | 'games') => void;
  onOpenGuide: (topic: GuideTopic) => void;
  onAddComputer: () => void;
};

export function Overview(props: OverviewProps) {
  const [setup, setSetup] = useState(readLocalSetup);
  const [editingSetup, setEditingSetup] = useState(false);

  if (!setup || editingSetup) {
    return <SetupPicker current={setup} onCancel={() => setEditingSetup(false)} onSelect={choice => {
      saveLocalSetup(choice);
      setSetup(choice);
      setEditingSetup(false);
    }} />;
  }

  return <SetupMap {...props} setup={setup} onEditSetup={() => setEditingSetup(true)} />;
}

function SetupMap({ onNavigate, onOpenGuide, onAddComputer, setup, onEditSetup }: OverviewProps & {
  setup: Setup;
  onEditSetup: () => void;
}) {
  const [remote, setRemote] = useState<RemoteState | null>(null);
  const [loading, setLoading] = useState(native);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [connecting, setConnecting] = useState(false);
  const [feedback, setFeedback] = useState<{ text: string; error?: boolean } | null>(null);

  useEffect(() => {
    if (!native) return;
    let mounted = true;
    readRemoteComputers()
      .then(value => { if (mounted) setRemote(value); })
      .catch(error => { if (mounted) setFeedback({ text: String(error), error: true }); })
      .finally(() => { if (mounted) setLoading(false); });
    return () => { mounted = false; };
  }, []);

  const computers = remote?.settings.computers.filter(computer => computer.id !== remote.localId) ?? [];
  const selected = computers.find(computer => computer.id === selectedId);
  const nodes = slots.slice(0, computers.length + 1).map((slot, index) => ({
    ...slot,
    computer: computers.at(index) ?? null,
  }));

  async function connect(id: string) {
    setConnecting(true);
    setFeedback(null);
    try {
      await connectRemoteComputer(id);
      setFeedback({ text: 'Continue a conexão na janela do RustDesk.' });
    } catch (error) {
      setFeedback({ text: String(error), error: true });
    } finally {
      setConnecting(false);
    }
  }

  return <div className="overview-grid">
    <section className="hero-panel">
      <div className="hero-left">
        <h1 className="hero-title">Seu setup</h1>
        <p className="hero-description">Conecte seus computadores e acesse os jogos deste computador pelo Sync.</p>
        <div className="hero-cta-row">
          <button type="button" className="glow-cta" onClick={() => onNavigate('devices')}>
            Gerenciar computadores
          </button>
          <button type="button" className="soft-btn" onClick={() => onOpenGuide('remote')}>
            Como conectar
          </button>
        </div>
        <button type="button" className="text-link setup-edit" onClick={onEditSetup}>Alterar dispositivo</button>
      </div>

      <div className="hero-visual">
        <div className="hub-stage" role="group" aria-label="Mapa dos computadores">
          <svg viewBox="0 0 360 210" className="hub-svg" aria-hidden="true">
            <defs>
              <radialGradient id="hub-glow" cx="50%" cy="55%" r="50%">
                <stop offset="0%" stopColor="#4f86ff" stopOpacity="0.42" />
                <stop offset="100%" stopColor="#4f86ff" stopOpacity="0" />
              </radialGradient>
              <linearGradient id="hub-deck" x2="1" y2="1">
                <stop stopColor="#2b3d63" />
                <stop offset="1" stopColor="#182238" />
              </linearGradient>
            </defs>
            <ellipse cx="180" cy="118" rx="168" ry="82" fill="url(#hub-glow)" />
            <path d="M82 118 180 66 278 118 180 171Z" fill="url(#hub-deck)" stroke="#719bff66" />
            <path d="M82 118 180 171 180 185 82 132Z" fill="#1a2438" stroke="#ffffff16" />
            <path d="M278 118 180 171 180 185 278 132Z" fill="#111a2b" stroke="#ffffff16" />
            <path d="M107 118 180 79 253 118 180 157Z" fill="none" stroke="#8cabff2c" />
            {nodes.map(({ x, y, computer }) => (
              <path key={computer?.id ?? 'add'} d={`M180 107 L${x} ${y}`} stroke={computer ? '#8badff' : '#8badff66'}
                fill="none" strokeWidth="1.4" strokeDasharray="4 5" />
            ))}
          </svg>
          <button type="button" className="hub-node hub-center" aria-label={setup.label + ", este computador"} aria-pressed={!selected}
            onClick={() => { setSelectedId(null); setFeedback(null); }}>
            <SetupIcon setup={setup} />
            <strong>{setup.label}</strong>
          </button>
          {nodes.map(({ x, y, computer }) => (
            <button key={computer?.id ?? 'add'} type="button"
              className={'hub-node' + (!computer ? ' hub-add' : '')}
              style={{ left: `${x / 3.6}%`, top: `${y / 2.1}%` }}
              aria-pressed={computer ? selected?.id === computer.id : undefined}
              aria-label={computer?.name ?? 'Adicionar computador'}
              onClick={() => {
                if (!computer) { onAddComputer(); return; }
                setSelectedId(computer.id);
                setFeedback(null);
              }}>
              {computer ? <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.6" aria-hidden="true">
                <path d="M5 6h14v10H5zm-3 14h20l-3-4H5z" strokeLinejoin="round" />
              </svg> : <span aria-hidden="true">+</span>}
              <strong>{computer?.name ?? 'Adicionar'}</strong>
            </button>
          ))}
        </div>
        <div className="hotspot-caption">
          <strong>{selected?.name ?? (loading ? 'Carregando computadores…' :
            computers.length === 0 ? 'Nenhum computador cadastrado' :
            computers.length === 1 ? '1 computador cadastrado' : computers.length + ' computadores cadastrados')}</strong>
          {selected && (remote?.clientInstalled
            ? <button type="button" className="text-link" disabled={connecting}
                onClick={() => void connect(selected.id)}>{connecting ? 'Abrindo…' : 'Conectar →'}</button>
            : <button type="button" className="text-link" onClick={() => onNavigate('devices')}>Configurar RustDesk →</button>)}
          {!selected && computers.length > slots.length && <button type="button" className="text-link"
            onClick={() => onNavigate('devices')}>Ver todos →</button>}
        </div>
        {feedback && <p className="control-feedback" role={feedback.error ? 'alert' : 'status'}>{feedback.text}</p>}
      </div>
    </section>

    <section className="bento-row" aria-label="Atalhos do setup">
      <article className="card overview-shortcut">
        <h2>Biblioteca de jogos</h2>
        <p>Abra seus jogos instalados, veja as capas e acesse seus favoritos.</p>
        <button type="button" className="text-link" onClick={() => onNavigate('games')}>Abrir biblioteca →</button>
      </article>
      <article className="card overview-shortcut">
        <h2>Acordar PC gamer</h2>
        <p>Configure o Wake-on-LAN para despertar o PC gamer de outro computador.</p>
        <button type="button" className="text-link" onClick={() => onNavigate('devices')}>Ver controles de energia →</button>
      </article>
    </section>
  </div>;
}
