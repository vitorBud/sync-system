import { useState } from 'react';
import { native } from '../../platform/window';
import { openTuyaGuide } from '../lighting/api';

export type GuideTopic = 'ps5' | 'tuya' | 'switch' | 'wol' | 'games';

interface GuideDefinition {
  id: GuideTopic;
  title: string;
  subtitle: string;
  badge: string;
  requirements: string[];
  steps: { title: string; detail: string }[];
  tip: string;
  targetTab: 'devices' | 'games' | 'automations';
  ctaLabel: string;
}

const guides: GuideDefinition[] = [
  {
    id: 'ps5',
    title: 'PlayStation 5',
    subtitle: 'Ligar pela rede (porta 9302) e abrir PS Remote Play',
    badge: 'PS5 · UDP 9302',
    requirements: [
      'PC e PS5 na mesma rede local (preferencialmente via cabo ou Wi-Fi 5GHz).',
      'PS5 em Modo de Repouso (não funciona com o console totalmente desligado).',
      'App PS Remote Play instalado no Windows (opcional, para streaming após ligar).',
    ],
    steps: [
      {
        title: '1. Habilite o acionamento pela rede no PS5',
        detail: 'No PS5, vá em Configurações > Sistema > Economia de energia > Recursos disponíveis no modo de repouso e ative "Permanecer conectado à Internet" e "Habilitar o acionamento do PS5 pela rede".',
      },
      {
        title: '2. Ative o Uso Remoto no PS5',
        detail: 'Em Configurações > Sistema > Uso remoto, ative "Habilitar Uso remoto" para permitir conexão do PS Remote Play e descoberta na rede.',
      },
      {
        title: '3. Descubra o IP do PS5 pelo Sync System',
        detail: 'Deixe o PS5 ligado ou em Modo de Repouso. No Sync System, abra Dispositivos > Configurar rede, marque "Configurar despertar do PlayStation 5" e clique em "Buscar PS5 na rede". O IP e o nome serão preenchidos automaticamente.',
      },
      {
        title: '4. Informe a credencial de wake-up (user-credential)',
        detail: 'Para autorizar o comando WAKEUP na porta 9302, cole a credencial da sua conta PSN/Remote Play (o campo "user-credential" gerado no pareamento do PS Remote Play ou extraído pelo chiaki-ng / playactor). Ela fica protegida no cofre do Windows.',
      },
      {
        title: '5. Salve e teste o despertar',
        detail: 'Clique em "Salvar configuração". Coloque o PS5 em Modo de Repouso e clique em "Ligar PS5" no cartão do PlayStation 5 (ou execute a rotina "Modo PS5" na aba Automações).',
      },
    ],
    tip: 'Se quiser que a TV ligue junto com o PS5, ative o HDMI-CEC ("Habilitar link de dispositivo HDMI") em Configurações > Sistema > HDMI no console.',
    targetTab: 'devices',
    ctaLabel: 'Ir para Dispositivos',
  },
  {
    id: 'tuya',
    title: 'LED / Tomada Smart Life',
    subtitle: 'Conectar tomada Wi-Fi via Tuya Cloud',
    badge: 'Smart Life · Tuya',
    requirements: [
      'Tomada inteligente já pareada e funcionando no app Smart Life (celular).',
      'Conta gratuita de desenvolvedor em platform.tuya.com (separada do app Smart Life).',
    ],
    steps: [
      {
        title: '1. Crie um projeto Smart Home na Tuya',
        detail: 'Acesse platform.tuya.com > Cloud > Cloud Development e crie um projeto com método Smart Home selecionando o mesmo Data Center da sua conta Smart Life.',
      },
      {
        title: '2. Vincule sua conta Smart Life via QR Code',
        detail: 'Dentro do projeto na Tuya, acesse Devices > Link Tuya App Account > Add App Account e escaneie o QR Code com o app Smart Life no celular.',
      },
      {
        title: '3. Copie as chaves e o Device ID',
        detail: 'Na página Overview do projeto copie o Access ID (Client ID) e Access Secret (Client Secret). Em Devices > All Devices copie o Device ID da tomada do LED.',
      },
      {
        title: '4. Conecte no Sync System',
        detail: 'Em Dispositivos > LED do quarto, clique em "Conectar tomada", escolha a região, cole as chaves e salve. O segredo fica salvo apenas no Cofre de Credenciais do Windows.',
      },
    ],
    tip: 'Depois de conectada, a tomada pode ser ligada/desligada automaticamente nas rotinas da aba Automações (ex.: Modo PS5 ou ao abrir um jogo).',
    targetTab: 'devices',
    ctaLabel: 'Configurar LED em Dispositivos',
  },
  {
    id: 'switch',
    title: 'Nintendo Switch (Sunshine)',
    subtitle: 'Streaming do PC gamer para o Switch via Moonlight',
    badge: 'Sunshine · 47989',
    requirements: [
      'Sunshine instalado e rodando neste PC (porta padrão 47989).',
      'Moonlight instalado no Nintendo Switch na mesma rede Wi-Fi/LAN.',
    ],
    steps: [
      {
        title: '1. Verifique o serviço Sunshine',
        detail: 'Em Dispositivos > Streaming para Switch, o badge deve aparecer como "Ligado". Se estiver Indisponível, inicie o Sunshine no Windows e confira a porta em Configurar rede.',
      },
      {
        title: '2. Abra o painel do Sunshine e pareie o Switch',
        detail: 'Clique em "Abrir Sunshine" (abre https://localhost:47990 no navegador). No Switch, abra o Moonlight, selecione este PC e digite o PIN exibido na aba PIN do Sunshine.',
      },
      {
        title: '3. Automatize seu ambiente de streaming',
        detail: 'Na aba Automações, habilite a regra "Streaming Switch": sempre que você conectar pelo Switch, o Sync System pode ligar o LED ou ajustar seu ambiente automaticamente.',
      },
    ],
    tip: 'Você também pode adicionar os jogos do seu PC no Sunshine para iniciá-los direto pelo Moonlight no Switch.',
    targetTab: 'automations',
    ctaLabel: 'Ver automação do Switch',
  },
  {
    id: 'wol',
    title: 'Acordar PC Gamer (WoL)',
    subtitle: 'Despertar o PC principal pela rede usando outro dispositivo',
    badge: 'Wake-on-LAN · UDP 9',
    requirements: [
      'Comando precisa partir de outro PC ligado (ex.: notebook) na mesma rede.',
      'Placa de rede cabeada (Ethernet) com Wake-on-LAN ativo na BIOS e no Windows.',
    ],
    steps: [
      {
        title: '1. Ative Wake-on-LAN na BIOS/UEFI',
        detail: 'Entre na BIOS da placa-mãe e habilite "Wake on LAN" / "Power On By PCI-E" e desative "ErP Ready" (ErP corta energia da placa de rede quando desligado).',
      },
      {
        title: '2. Configure o adaptador de rede no Windows',
        detail: 'No Gerenciador de Dispositivos > Adaptadores de rede > Propriedades da placa Ethernet > Gerenciamento de Energia, marque "Permitir que este dispositivo acorde o computador" e "Somente um pacote mágico".',
      },
      {
        title: '3. Salve MAC e Broadcast no Sync System',
        detail: 'Descubra o endereço físico (MAC) com "ipconfig /all" no PC gamer. No outro dispositivo com Sync System, abra Dispositivos > Configurar destino e informe o MAC e o broadcast da rede (ex.: 192.168.1.255 ou 255.255.255.255).',
      },
    ],
    tip: 'Desative a Inicialização Rápida do Windows nas Opções de Energia se o PC não acordar após um desligamento completo.',
    targetTab: 'devices',
    ctaLabel: 'Configurar destino WoL',
  },
  {
    id: 'games',
    title: 'Jogos do PC inteiro',
    subtitle: 'Centralize Steam, Epic, Game Pass, emuladores e jogos avulsos',
    badge: 'Biblioteca Unificada',
    requirements: [
      'Launchers instalados (Steam, Epic Games, Xbox) são detectados automaticamente em todos os discos.',
    ],
    steps: [
      {
        title: '1. Veja sua biblioteca automática',
        detail: 'Na aba Jogos, o Sync System varre seus HDs/SSDs atrás de manifestos da Steam, Epic Games e Xbox/Game Pass automaticamente.',
      },
      {
        title: '2. Inclua outras pastas de jogos ou emuladores',
        detail: 'Clique em "Pastas e atalhos" > "Procurar…" para adicionar pastas como D:\\Jogos, Área de Trabalho ou pastas de emuladores (.exe, .lnk e .url).',
      },
      {
        title: '3. Cadastre jogos avulsos com argumentos',
        detail: 'Se quiser parâmetros específicos (ex.: -fullscreen), use "Cadastrar jogo manualmente" escolhendo o executável e os argumentos.',
      },
      {
        title: '4. Crie gatilhos por jogo',
        detail: 'Anote o nome do processo mostrado no cartão do jogo (ex.: eldenring.exe) e crie uma regra em Automações > "Quando um jogo abrir" para ligar o LED ou ativar o Modo Foco.',
      },
    ],
    tip: 'Clique na estrela (☆) em qualquer jogo para fixar seus favoritos no topo da biblioteca.',
    targetTab: 'games',
    ctaLabel: 'Abrir Biblioteca de Jogos',
  },
];

export function Guides({
  initialTopic = 'ps5',
  onNavigate,
}: {
  initialTopic?: GuideTopic;
  onNavigate: (tab: 'devices' | 'games' | 'automations') => void;
}) {
  const [selected, setSelected] = useState<GuideTopic>(initialTopic);
  const current = guides.find(g => g.id === selected) ?? guides[0];

  return <div className="guides-layout">
    <div className="guides-nav">
      <div className="section-heading"><span>GUIAS DE CONEXÃO</span></div>
      <div className="guides-topics">
        {guides.map(item => (
          <button
            key={item.id}
            type="button"
            className={'guide-topic-btn' + (item.id === current.id ? ' active' : '')}
            onClick={() => setSelected(item.id)}
          >
            <strong>{item.title}</strong>
            <span>{item.badge}</span>
          </button>
        ))}
      </div>
    </div>

    <article className="guide-content">
      <header className="guide-header">
        <div>
          <span className="guide-badge">{current.badge}</span>
          <h2>{current.title}</h2>
          <p>{current.subtitle}</p>
        </div>
        <div className="guide-header-actions">
          {current.id === 'tuya' && (
            <button type="button" className="steam-btn-secondary" disabled={!native}
              onClick={() => void openTuyaGuide().catch(() => {})}>
              Portal Tuya ↗
            </button>
          )}
          <button type="button" className="steam-btn-primary" onClick={() => onNavigate(current.targetTab)}>
            {current.ctaLabel}
          </button>
        </div>
      </header>

      <section className="steam-box">
        <h3>Pré-requisitos</h3>
        <ul className="guide-req-list">
          {current.requirements.map((req, idx) => <li key={idx}>{req}</li>)}
        </ul>
      </section>

      <section className="guide-steps">
        {current.steps.map((step, idx) => (
          <div key={idx} className="steam-box guide-step-card">
            <h4>{step.title}</h4>
            <p>{step.detail}</p>
          </div>
        ))}
      </section>

      <aside className="guide-tip">
        <strong>Dica:</strong> {current.tip}
      </aside>
    </article>
  </div>;
}
