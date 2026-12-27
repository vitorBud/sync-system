import { useEffect, useLayoutEffect, useRef, useState, type PointerEvent } from 'react';
import { Icon } from '../../components/layout/Icon';
import { routeLabel } from '../../core/connectivity';
import { hideSensitiveValues } from '../../design-system/privacy/visibility';
import { dragWindow, macTitlebar, native } from '../../platform/window';
import { clipboardApi, clipboardError } from '../clipboard/api';
import { sendText } from '../clipboard/text';
import { connectApi, connectError } from '../connect/api';
import { queuedText } from '../connect/transferText';
import { useConnect } from '../connect/useConnect';
import { remoteApi, remoteError, type Answer, type Display, type MouseButton, type Notice, type Quality } from './api';
import { chordsFor, Keyboard } from './keyboard';
import { Player } from './player';
import { Outbox, placeOf, wheelOf } from './stream';
import { answerText, endingText, latencyLevel } from './text';
import './remote.css';

type Phase =
  | { name: 'asking' }
  | { name: 'live' | 'returning'; started: Extract<Answer, { result: 'started' }> }
  | { name: 'over'; text: string };

const buttons: MouseButton[] = ['left', 'middle', 'right', 'back', 'forward'];
const sizes = [['auto', 'Automática'], ['720', '720p'], ['1080', '1080p'], ['1440', '1440p'], ['0', 'Original']] as const;

export function RemoteScreen({ fingerprint, label, control, audio, password, onClose, onAgain }: {
  fingerprint: string; label: string; control: boolean; audio: boolean; password: string; onClose: () => void; onAgain: () => void;
}) {
  const { status } = useConnect();
  const [phase, setPhase] = useState<Phase>({ name: 'asking' });
  const [seen, setSeen] = useState(false);
  const [controlling, setControlling] = useState(false);
  const [screens, setScreens] = useState<{ displays: Display[]; current: number }>();
  const [latency, setLatency] = useState<number>();
  const [size, setSize] = useState<string>('auto');
  const [fps, setFps] = useState<'60' | '30'>('60');
  const [muted, setMuted] = useState(false);
  const [physical, setPhysical] = useState(false);
  const [full, setFull] = useState(false);
  const [note, setNote] = useState('');
  const dialog = useRef<HTMLDialogElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const typing = useRef<HTMLTextAreaElement>(null);
  const session = useRef<{ outbox: Outbox; keyboard: Keyboard; player: Player }>(undefined);
  const pressed = useRef(new Set<MouseButton>());
  const place = useRef<{ x: number; y: number }>(undefined);
  const live = phase.name === 'live';
  const over = phase.name === 'over';
  const active = live && controlling;
  const finished = useRef(false);
  const activeNow = useRef(active);
  activeNow.current = active;

  useLayoutEffect(() => {
    const element = dialog.current;
    hideSensitiveValues();
    element?.showModal();
    return () => element?.close();
  }, []);

  useEffect(() => {
    if (!canvas.current) return;
    let open = true;
    const outbox = new Outbox((messages, count) => remoteApi.send(messages, count));
    const keyboard = new Keyboard(gesture => { if (activeNow.current) outbox.push({ type: 'gesture', gesture }); },
      { physical: false, swap: false, mac: macTitlebar || /Macintosh/.test(navigator.userAgent) });
    const notice = (value: Notice) => {
      switch (value.type) {
        case 'displays': setScreens({ displays: value.displays, current: value.current }); break;
        case 'latency': setLatency(value.ms); break;
        case 'controlOff':
          setControlling(false);
          setNote('O outro computador retirou o controle. Você continua vendo a tela.');
          break;
        case 'reconnecting':
          player.restart();
          pressed.current.clear();
          keyboard.release();
          setLatency(undefined);
          setPhase(current => current.name === 'live' ? { ...current, name: 'returning' } : current);
          break;
        case 'resumed':
          setControlling(value.control);
          setPhase(current => current.name === 'returning' ? { ...current, name: 'live' } : current);
          break;
        case 'ended': finished.current = true; setPhase({ name: 'over', text: endingText(value.end) }); break;
        case 'pace': break;
      }
    };
    const player = new Player(canvas.current, {
      notice, size: () => setSeen(true), refresh: () => outbox.push({ type: 'refresh' }),
    });
    if (audio) player.listen();
    session.current = { outbox, keyboard, player };
    void remoteApi.open(fingerprint, control, audio, password, packet => {
      outbox.read();
      if (open) player.receive(packet);
    }).then(answer => {
      if (!open) return;
      if (answer.result !== 'started') { finished.current = true; setPhase({ name: 'over', text: answerText(answer) }); return; }
      const mac = answer.platform === 'macos';
      keyboard.options.swap = answer.platform !== 'other' && mac !== keyboard.options.mac;
      setControlling(answer.control);
      if (answer.inputBlocked) setNote('O macOS de lá ainda não deixa o SYNC usar o mouse e o teclado. Permita a Acessibilidade nele e peça de novo.');
      else if (control && !answer.control) setNote(answer.platform === 'windows'
        ? 'O outro computador permitiu só ver a tela. Antes de alguém entrar no Windows, vale a permissão do serviço: nele, em Dispositivos, ligue Controlar e escolha Atualizar o serviço.'
        : 'O outro computador permitiu só ver a tela.');
      else if (audio && !answer.audio) setNote('O outro computador não permitiu o som.');
      // A imagem ou o fim podem chegar antes desta resposta.
      setPhase(current => current.name === 'asking' ? { name: 'live', started: answer } : current);
    }).catch(cause => { finished.current = true; if (open) setPhase({ name: 'over', text: remoteError(cause) }); });
    return () => {
      open = false;
      session.current = undefined;
      player.close();
      if (!finished.current) void remoteApi.close().catch(() => {});
    };
    // Uma sessão por montagem: outro pedido monta outra tela.
  }, []);

  useEffect(() => {
    if (!active) return;
    typing.current?.focus({ preventScroll: true });
    const release = () => {
      session.current?.keyboard.release();
      for (const button of pressed.current) session.current?.outbox.push({ type: 'gesture', gesture: { do: 'button', button, down: false } });
      pressed.current.clear();
    };
    const hidden = () => { if (document.hidden) release(); };
    window.addEventListener('blur', release);
    document.addEventListener('visibilitychange', hidden);
    return () => { release(); window.removeEventListener('blur', release); document.removeEventListener('visibilitychange', hidden); };
  }, [active]);

  useEffect(() => { if (session.current) session.current.keyboard.options.physical = physical; }, [physical]);

  // Um ouvinte passivo não poderia segurar a rolagem daqui.
  useEffect(() => {
    const element = canvas.current;
    if (!element || !active) return;
    const roll = (event: WheelEvent) => {
      event.preventDefault();
      session.current?.keyboard.arm();
      const { x, y } = wheelOf(event);
      if (x || y) session.current?.outbox.push({ type: 'gesture', gesture: { do: 'wheel', x, y } });
    };
    element.addEventListener('wheel', roll, { passive: false });
    return () => element.removeEventListener('wheel', roll);
  }, [active]);

  useEffect(() => { if (over) setFull(false); }, [over]);

  useEffect(() => {
    if (!full) return;
    void remoteApi.fullscreen(true).catch(() => {});
    return () => { void remoteApi.fullscreen(false).catch(() => {}); };
  }, [full]);

  useEffect(() => {
    if (!note) return;
    const timer = window.setTimeout(() => setNote(''), 9_000);
    return () => window.clearTimeout(timer);
  }, [note]);

  function point(event: PointerEvent<HTMLCanvasElement>) {
    const element = event.currentTarget;
    const at = placeOf(element.getBoundingClientRect(), element, event.clientX, event.clientY, pressed.current.size > 0);
    if (at && (at.x !== place.current?.x || at.y !== place.current.y)) {
      place.current = at;
      session.current?.outbox.push({ type: 'gesture', gesture: { do: 'move', ...at } });
    }
    return at;
  }

  function press(event: PointerEvent<HTMLCanvasElement>, down: boolean) {
    if (!active) return;
    event.preventDefault();
    typing.current?.focus({ preventScroll: true });
    const button = buttons[event.button];
    const at = point(event);
    if (!button || (down ? !at : !pressed.current.has(button))) return;
    if (down) { pressed.current.add(button); event.currentTarget.setPointerCapture(event.pointerId); }
    else pressed.current.delete(button);
    session.current?.keyboard.arm();
    session.current?.outbox.push({ type: 'gesture', gesture: { do: 'button', button, down } });
  }

  function choose(nextSize: string, nextFps: '60' | '30') {
    setSize(nextSize);
    setFps(nextFps);
    session.current?.player.restart();
    const quality = { auto: nextSize === 'auto', height: nextSize === 'auto' ? 1080 : Number(nextSize), fps: Number(nextFps) } as Quality;
    session.current?.outbox.push({ type: 'quality', quality });
  }

  async function send(work: () => Promise<string>) {
    setNote('');
    try { setNote(await work()); }
    finally { typing.current?.focus({ preventScroll: true }); }
  }

  const peer = status?.peers.find(item => item.fingerprint === fingerprint);
  return <dialog ref={dialog} className="remote-screen" aria-label={`Tela de ${label}`} data-full={full || undefined}
    data-chrome={macTitlebar && !full ? 'mac' : undefined}
    onCancel={event => event.preventDefault()} onClose={() => { if (dialog.current?.isConnected) onClose(); }}
    onKeyDownCapture={event => { if (event.key === 'Escape' && !over) event.preventDefault(); }}>
    <header className="remote-bar" onPointerDown={event => {
      if (native && !full && event.button === 0 && event.target instanceof Element && !event.target.closest('button, select, label')) {
        void dragWindow().catch(() => {});
      }
    }}>
      <div className="remote-title">
        <strong>{label}</strong>
        <small role="status">{phase.name === 'asking' ? 'Aguardando resposta' : phase.name === 'returning' ? 'Reconectando…' : over ? 'Encerrada'
          : <>{controlling ? 'Controlando' : 'Só vendo'}
            {latency !== undefined && <span className="remote-latency" data-level={latencyLevel(latency)}
              title="Ida e volta entre os dois computadores">{latency} ms</span>}
            {routeLabel(peer?.route ?? null)}</>}</small>
      </div>
      {live && <div className="remote-tools" role="group" aria-label="Controles da sessão">
        {screens && screens.displays.length > 1 && <label><span className="sensitive-sr-only">Tela mostrada</span>
          <select value={screens.current} onChange={event => {
            session.current?.player.restart();
            session.current?.outbox.push({ type: 'display', id: Number(event.target.value) });
          }}>
            {screens.displays.map((item, index) => <option key={item.id} value={item.id}>Tela {index + 1}{item.primary ? ' · principal' : ''}</option>)}
          </select></label>}
        <label><span className="sensitive-sr-only">Qualidade da imagem</span>
          <select value={size} onChange={event => choose(event.target.value, fps)}>
            {sizes.map(([value, text]) => <option key={value} value={value}>{text}</option>)}
          </select></label>
        <label><span className="sensitive-sr-only">Quadros por segundo</span>
          <select value={fps} onChange={event => choose(size, event.target.value as '60' | '30')}>
            <option value="60">60 qps</option><option value="30">30 qps</option>
          </select></label>
        {controlling && <>
          <label><span className="sensitive-sr-only">Enviar atalho</span>
            <select value="" onChange={event => {
              const chord = chordsFor(phase.started.platform)[Number(event.target.value)];
              if (chord) session.current?.keyboard.chord(chord.codes);
              typing.current?.focus({ preventScroll: true });
            }}>
              <option value="" disabled>Atalhos</option>
              {chordsFor(phase.started.platform).map((item, index) => <option key={item.label} value={index}>{item.label}</option>)}
            </select></label>
          <button type="button" className="ui-button" aria-pressed={physical}
            title="Envia cada tecla pela posição, como jogos esperam. Desligado, letras e acentos seguem como texto."
            onClick={() => { setPhysical(!physical); typing.current?.focus({ preventScroll: true }); }}>Teclas de jogo</button>
        </>}
        {phase.started.audio && <button type="button" className="ui-button" aria-pressed={!muted} onClick={() => {
          setMuted(!muted);
          session.current?.player.mute(!muted);
        }}>{muted ? 'Ligar som' : 'Silenciar'}</button>}
        <button type="button" className="icon-button" title="Enviar a área de transferência" aria-label="Enviar a área de transferência"
          onClick={() => void send(async () => {
            try { return sendText(await clipboardApi.send(fingerprint), () => label).text; }
            catch (cause) { return clipboardError(cause); }
          })}><Icon name="clipboard" /></button>
        <button type="button" className="icon-button" title="Enviar arquivos" aria-label="Enviar arquivos"
          onClick={() => void send(async () => {
            try { return queuedText(await connectApi.sendFiles(fingerprint, false)) ?? ''; }
            catch (cause) { return connectError(cause); }
          })}><Icon name="send" /></button>
        <button type="button" className="icon-button" title={full ? 'Sair da tela cheia' : 'Tela cheia'}
          aria-label={full ? 'Sair da tela cheia' : 'Tela cheia'} onClick={() => setFull(!full)}>
          <Icon name={full ? 'restore' : 'maximize'} /></button>
      </div>}
      {!over && <button type="button" className="ui-button ui-button-danger" onClick={onClose}>
        {phase.name === 'asking' ? 'Cancelar' : 'Encerrar'}</button>}
    </header>
    <div className="remote-stage" data-active={active || undefined}>
      <canvas ref={canvas} width={16} height={9} hidden={!seen || over} aria-label={`Imagem da tela de ${label}`}
        onPointerMove={event => { if (active) point(event); }} onPointerDown={event => press(event, true)}
        onPointerUp={event => press(event, false)} onPointerCancel={event => press(event, false)}
        onContextMenu={event => event.preventDefault()} />
      <textarea ref={typing} className="remote-typing" aria-label={`Teclado para ${label}`}
        aria-description="Ctrl, Alt, Shift e Esc juntos voltam para os controles da sessão." tabIndex={active ? 0 : -1} readOnly={!active}
        autoCapitalize="off" autoComplete="off" autoCorrect="off" spellCheck={false}
        onKeyDown={event => {
          event.stopPropagation();
          if (!active) return;
          // Sem esta saída, quem não usa o mouse ficaria preso na tela de lá.
          if (event.key === 'Escape' && event.ctrlKey && event.altKey && event.shiftKey) {
            event.preventDefault();
            session.current?.keyboard.release();
            dialog.current?.querySelector<HTMLElement>('.remote-tools select, .remote-bar button')?.focus();
            return;
          }
          const { code, key, repeat, ctrlKey, altKey, metaKey, nativeEvent } = event;
          const handled = session.current?.keyboard.down({
            code, key, repeat, ctrlKey, altKey, metaKey, isComposing: nativeEvent.isComposing, altGraph: event.getModifierState('AltGraph'),
          });
          if (handled) event.preventDefault();
        }}
        onKeyUp={event => { event.stopPropagation(); session.current?.keyboard.up(event.nativeEvent); }}
        onInput={event => {
          if ((event.nativeEvent as InputEvent).isComposing) return;
          session.current?.keyboard.text(event.currentTarget.value);
          event.currentTarget.value = '';
        }}
        onCompositionEnd={event => {
          session.current?.keyboard.text(event.currentTarget.value);
          event.currentTarget.value = '';
        }}
        onPaste={event => event.preventDefault()} onDrop={event => event.preventDefault()} />
      {(phase.name === 'asking' || (live && !seen)) && <p className="remote-message motion-loading" role="status">
        {phase.name === 'asking' ? password ? `Conferindo a senha em ${label}…` : `Esperando alguém aceitar em ${label}…` : 'Preparando a imagem…'}</p>}
      {phase.name === 'returning' && <p className="remote-message remote-floating motion-loading" role="status">A conexão caiu. Tentando voltar…</p>}
      {over && <div className="remote-message">
        <p role="alert">{phase.text}</p>
        <div className="device-actions">
          <button type="button" className="ui-button" onClick={onClose}>Fechar</button>
          <button type="button" className="ui-button ui-button-primary" autoFocus onClick={onAgain}>{password ? 'Tentar de novo' : 'Pedir de novo'}</button>
        </div>
      </div>}
      {note && !over && <p className="remote-note-float glass-surface" role="status">{note}</p>}
    </div>
  </dialog>;
}
