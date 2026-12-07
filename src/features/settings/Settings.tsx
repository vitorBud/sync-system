import { orbMotions, type OrbMotion } from '../../components/SyncOrb/motion';

export function Settings({ orbMotion, onOrbMotionChange }: {
  orbMotion: OrbMotion;
  onOrbMotionChange: (motion: OrbMotion) => void;
}) {
  return <section className="module preferences-view" aria-labelledby="preferences-title">
    <header className="module-header"><h1 id="preferences-title">Configurações</h1></header>
    <div className="module-panel glass-surface preference-line">
      <div>
        <h2><label htmlFor="orb-motion">Movimento da esfera</label></h2>
        <p id="orb-motion-help">Controla a esfera e as transições da interface. O movimento reduzido do sistema tem prioridade.</p>
      </div>
      <select className="orb-motion-select" id="orb-motion" value={orbMotion} aria-describedby="orb-motion-help"
        onChange={event => {
          const selected = orbMotions.find(option => option.value === event.target.value);
          if (selected) onOrbMotionChange(selected.value);
        }}>
        {orbMotions.map(option => <option key={option.value} value={option.value}>{option.label}</option>)}
      </select>
    </div>
  </section>;
}
