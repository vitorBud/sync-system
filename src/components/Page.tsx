import { Component, Suspense, type ReactNode } from 'react';

/** Uma falha numa tela não apaga o aplicativo inteiro. O resto do SYNC continua em uso. */
class Guard extends Component<{ children: ReactNode }, { failed: boolean }> {
  state = { failed: false };
  static getDerivedStateFromError() { return { failed: true }; }
  render() {
    if (!this.state.failed) return this.props.children;
    return <section className="module-panel glass-surface" role="alert">
      <h2>Esta tela parou de funcionar</h2>
      <p>O resto do SYNC continua funcionando. Seus dados não foram alterados por esta falha.</p>
      <button type="button" className="ui-button ui-button-primary" onClick={() => this.setState({ failed: false })}>Abrir de novo</button>
    </section>;
  }
}

/** Uma tela que é carregada quando abre. */
export function Page({ children }: { children: ReactNode }) {
  return <Guard><Suspense fallback={<p className="module-note motion-loading" role="status">Abrindo…</p>}>{children}</Suspense></Guard>;
}
