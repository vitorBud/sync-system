export function Settings({ sidebarCollapsed, onToggleSidebar }: {
  sidebarCollapsed: boolean;
  onToggleSidebar: () => void;
}) {
  return <section className="preferences" aria-labelledby="preferences-title">
    <h1 id="preferences-title">Configurações</h1>
    <div className="preference-row">
      <div>
        <h2 id="sidebar-preference">Barra lateral recolhida</h2>
        <p id="sidebar-preference-help">Mostra apenas os ícones da navegação.</p>
      </div>
      <button className="switch" type="button" role="switch" aria-checked={sidebarCollapsed}
        aria-labelledby="sidebar-preference" aria-describedby="sidebar-preference-help" onClick={onToggleSidebar}>
        <span />
      </button>
    </div>
  </section>;
}
