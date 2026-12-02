import { invoke } from '@tauri-apps/api/core';
import { useState } from 'react';
import { native } from '../../platform/window';
import { openTuyaGuide } from '../lighting/api';

export type GuideTopic = 'remote' | 'ps5' | 'tuya' | 'switch' | 'wol' | 'games';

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
    id: 'remote',
    title: 'Conectar meus computadores',
    subtitle: 'Abra a tela de outro computador e use mouse e teclado pelo Sync',
    badge: 'Windows e Mac · RustDesk',
    requirements: [
      'Os dois computadores precisam estar ligados, conectados à internet e com o RustDesk aberto ou rodando.',
      'Use o Sync no Windows para iniciar o teste. Um Mac pode receber a conexão pelo RustDesk.',
    ],
    steps: [
      {
        title: '1. Instale o RustDesk nos dois computadores',
        detail: 'Use o botão Site do RustDesk neste guia. No Windows, baixe a versão 64 bits, abra e clique em Instalar. No Mac com chip M1, baixe a versão ARM64 e arraste o RustDesk para Aplicativos.',
      },
      {
        title: '2. Pegue o ID do computador que você quer controlar',
        detail: 'Abra o RustDesk nesse computador e copie o número chamado Seu ID. Se ele também estiver com o Sync aberto, você pode usar Copiar meu ID no cartão Acesso remoto.',
      },
      {
        title: '3. Adicione o computador no Sync',
        detail: 'Neste computador, vá em Dispositivos → Acesso remoto → Adicionar computador. Escolha um nome, como Meu notebook, cole o ID do outro computador e clique em Salvar computador.',
      },
      {
        title: '4. Conecte e confirme do outro lado',
        detail: 'Clique em Conectar. Na janela do RustDesk, use a opção de pedir aprovação ou a senha temporária mostrada no computador que você quer controlar. Deixe a pessoa que está nele aceitar o primeiro teste, se o RustDesk pedir.',
      },
      {
        title: '5. Repita no sentido contrário',
        detail: 'Para controlar este PC pelo notebook, abra o Sync no notebook, adicione o ID deste PC e clique em Conectar. No Mac, você também pode iniciar a conexão digitando o ID do PC diretamente no RustDesk.',
      },
    ],
    tip: 'Para receber conexões no Mac, autorize Gravação da Tela e Acessibilidade nas configurações de Privacidade e Segurança. Se o botão Conectar estiver desativado após instalar, clique em Verificar RustDesk no Sync.',
    targetTab: 'devices',
    ctaLabel: 'Ir para Acesso remoto',
  },
  {
    id: 'games',
    title: 'Adicionar meus jogos',
    subtitle: 'Encontre os jogos deste PC e reúna seus atalhos na biblioteca',
    badge: 'Steam · Epic Games · Xbox',
    requirements: [
      'Instale os jogos pela loja antes de abrir a Biblioteca. Para jogos fora das lojas, tenha o arquivo do jogo ou um atalho.',
    ],
    steps: [
      {
        title: '1. Abra a Biblioteca de jogos',
        detail: 'Expanda o widget para ver a biblioteca. O Sync procura os jogos instalados da Steam, Epic Games e Xbox neste PC. Se acabou de instalar um, clique em Atualizar biblioteca.',
      },
      {
        title: '2. Adicione um jogo que ficou de fora',
        detail: 'Clique em Adicionar jogo, selecione o arquivo .exe ou o atalho que você usa para jogar, confira o nome e clique em Salvar jogo.',
      },
      {
        title: '3. Adicione uma pasta com vários jogos',
        detail: 'No final da Biblioteca, abra Pastas e atalhos. Clique em Procurar…, escolha a pasta que contém os jogos ou atalhos e clique em Adicionar pasta.',
      },
      {
        title: '4. Abra seus jogos pelo Sync',
        detail: 'Clique em Jogar no cartão. Use a estrela para marcar um favorito. O último jogo aberto pelo Sync fica em Jogar de novo.',
      },
    ],
    tip: 'Cada computador mostra os jogos que tem instalados. Para jogar algo instalado no PC gamer a partir do notebook, abra o acesso remoto ao PC e inicie o jogo por lá.',
    targetTab: 'games',
    ctaLabel: 'Abrir Biblioteca de jogos',
  },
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
];

export function Guides({
  initialTopic = 'remote',
  onNavigate,
}: {
  initialTopic?: GuideTopic;
  onNavigate: (tab: 'devices' | 'games' | 'automations') => void;
}) {
  const [selected, setSelected] = useState<GuideTopic>(initialTopic);
  const [linkError, setLinkError] = useState('');
  const current = guides.find(g => g.id === selected) ?? guides[0];

  return <div className="guides-layout">
    <div className="guides-nav">
      <div className="section-heading"><span>TUTORIAIS</span></div>
      <div className="guides-topics">
        {guides.map(item => (
          <button
            key={item.id}
            type="button"
            className={'guide-topic-btn' + (item.id === current.id ? ' active' : '')}
            onClick={() => { setSelected(item.id); setLinkError(''); }}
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
          {current.id === 'remote' && native && (
            <button type="button" className="steam-btn-secondary" onClick={() => {
              setLinkError('');
              void invoke('open_rustdesk_guide').catch(error => setLinkError(String(error)));
            }}>Site do RustDesk ↗</button>
          )}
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

      {linkError && <p className="control-feedback" role="alert">{linkError}</p>}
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
