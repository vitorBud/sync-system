import { invoke } from '../../platform/invoke.ts';
import { useState } from 'react';
import { native } from '../../platform/window';

export type GuideTopic = 'remote' | 'wol' | 'games';

interface GuideDefinition {
  id: GuideTopic;
  title: string;
  subtitle: string;
  badge: string;
  requirements: string[];
  steps: { title: string; detail: string }[];
  tip: string;
  targetTab: 'devices' | 'games';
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
      'Inicie a conexão pelo Sync no Windows ou no Mac, ou digite o ID do destino diretamente no RustDesk.',
    ],
    steps: [
      {
        title: '1. Instale o RustDesk nos dois computadores',
        detail: 'Use o botão Site do RustDesk neste guia. No Windows, baixe a versão 64 bits, abra e clique em Instalar. No Mac com chip M1, baixe a versão ARM64 e arraste o RustDesk para Aplicativos.',
      },
      {
        title: '2. Pegue o ID do computador que você quer controlar',
        detail: 'Abra o RustDesk nesse computador e copie o número chamado Seu ID. Se ele também estiver com o Sync aberto, você pode usar Copiar meu ID em Dispositivos, na seção RustDesk.',
      },
      {
        title: '3. Adicione o computador no Sync',
        detail: 'Neste computador, vá em Dispositivos → Computadores cadastrados → Adicionar computador. Escolha um nome, como Meu notebook, cole o ID do outro computador e clique em Salvar computador.',
      },
      {
        title: '4. Conecte e confirme do outro lado',
        detail: 'Selecione o computador cadastrado e clique em Conectar. O RustDesk pode tentar o acesso mesmo em outra rede. Na janela do cliente, confirme a disponibilidade do destino e use a aprovação ou a autenticação configurada nele.',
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
    badge: 'Todas as plataformas',
    requirements: [
      'Instale os jogos pela loja antes de abrir a Biblioteca. Para jogos fora das lojas, tenha o arquivo do jogo ou um atalho.',
    ],
    steps: [
      {
        title: '1. Abra a Biblioteca de jogos',
        detail: 'Abra a Biblioteca pelo menu lateral. No Windows, o Sync procura os jogos instalados da Steam, Epic Games, Xbox, GOG, Ubisoft Connect, EA App e Battle.net. No Mac, procura a Steam e os aplicativos marcados como jogos. Se acabou de instalar um jogo, clique em Atualizar.',
      },
      {
        title: '2. Adicione um jogo que ficou de fora',
        detail: 'Clique em Adicionar jogo. Dê um nome, se quiser, e escolha o programa, o atalho ou o aplicativo no seletor do sistema.',
      },
      {
        title: '3. Adicione uma pasta com vários jogos',
        detail: 'Na Biblioteca, abra Ajustes e use Escolher uma pasta. O Sync procura um jogo em cada pasta dentro dela.',
      },
      {
        title: '4. Abra seus jogos pelo Sync',
        detail: 'Clique em Jogar no cartão. Use a estrela para marcar um favorito. O jogo com a atividade mais recente fica em Jogar de novo.',
      },
    ],
    tip: 'Para ver aqui os jogos de outro computador, abra Biblioteca, Computadores, nele e ligue a permissão. Para jogar lá, use Jogar lá: o Sync desperta o PC se for preciso, espera ele responder e oferece o acesso remoto.',
    targetTab: 'games',
    ctaLabel: 'Abrir Biblioteca de jogos',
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
        detail: 'Descubra o endereço físico (MAC) com "ipconfig /all" no PC gamer. No outro dispositivo com Sync System, abra Dispositivos → Configurar despertar e informe o MAC e o broadcast da rede (ex.: 192.168.1.255 ou 255.255.255.255).',
      },
    ],
    tip: 'Fora de casa, o pacote precisa sair de um equipamento ligado na rede do PC. Uma VPN pode dar acesso a esse equipamento, mas não envia o despertar por conta própria.',
    targetTab: 'devices',
    ctaLabel: 'Configurar destino WoL',
  },
];

export function Guides({
  initialTopic = 'remote',
  onNavigate,
}: {
  initialTopic?: GuideTopic;
  onNavigate: (tab: 'devices' | 'games') => void;
}) {
  const [selected, setSelected] = useState<GuideTopic>(initialTopic);
  const [linkError, setLinkError] = useState('');
  const current = guides.find(g => g.id === selected) ?? guides[0];

  return <div className="module">
    <header className="module-header"><h1>Tutoriais</h1></header>
    <div className="guides-layout">
      <nav className="guides-topics" aria-label="Assuntos dos tutoriais">
        {guides.map(item => (
          <button
            key={item.id}
            type="button"
            className="guide-topic-btn"
            aria-current={item.id === current.id ? 'true' : undefined}
            onClick={() => { setSelected(item.id); setLinkError(''); }}
          >
            <strong>{item.title}</strong>
            <span>{item.badge}</span>
          </button>
        ))}
      </nav>

    <article className="guide-content motion-enter" key={current.id}>
      <header className="guide-header">
        <div>
          <span className="guide-badge">{current.badge}</span>
          <h2>{current.title}</h2>
          <p>{current.subtitle}</p>
        </div>
        <div className="guide-header-actions">
          {current.id === 'remote' && native && (
            <button type="button" className="ui-button" onClick={() => {
              setLinkError('');
              void invoke('open_rustdesk_guide').catch(error => setLinkError(String(error)));
            }}>Site do RustDesk ↗</button>
          )}
          <button type="button" className="ui-button ui-button-primary" onClick={() => onNavigate(current.targetTab)}>
            {current.ctaLabel}
          </button>
        </div>
      </header>

      {linkError && <p className="control-feedback" role="alert">{linkError}</p>}
      <section className="guide-requirements">
        <h3>Pré-requisitos</h3>
        <ul className="guide-req-list">
          {current.requirements.map((req, idx) => <li key={idx}>{req}</li>)}
        </ul>
      </section>

      <ol className="guide-steps">
        {current.steps.map((step, idx) => (
          <li key={idx}>
            <h3>{step.title.replace(/^\d+\. /, '')}</h3>
            <p>{step.detail}</p>
          </li>
        ))}
      </ol>

      <aside className="guide-tip">
        <strong>Dica:</strong> {current.tip}
      </aside>
    </article>
    </div>
  </div>;
}
