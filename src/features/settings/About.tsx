import { useState } from 'react';
import { invoke } from '../../platform/invoke.ts';

export function About() {
  const [problem, setProblem] = useState('');
  const open = (command: 'open_feedback' | 'open_notices') => {
    setProblem('');
    void invoke(command).catch(error => setProblem(String(error)));
  };
  return <div className="module-panel glass-surface preference-line">
    <div>
      <h2>Opiniões e licenças</h2>
      <p>Ideias e problemas vão para a página pública do projeto no GitHub. Não inclua senhas, endereços nem nomes de computadores.</p>
      {problem && <p className="control-feedback" role="alert">{problem}</p>}
    </div>
    <div className="action-log-buttons">
      <button type="button" className="ui-button" onClick={() => open('open_feedback')}>Enviar uma opinião</button>
      <button type="button" className="ui-button" onClick={() => open('open_notices')}>Licenças de terceiros</button>
    </div>
  </div>;
}
