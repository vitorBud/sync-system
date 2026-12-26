import { useId, useState } from 'react';
import { chooseLanguage, language, type Language } from '../../i18n/language.ts';

/** O rótulo fica nos dois idiomas: quem precisa trocar pode não ler o atual. */
export function LanguageSetting({ inSetup = false, onChoose }: { inSetup?: boolean; onChoose?: () => void }) {
  const [chosen, setChosen] = useState(language);
  const [problem, setProblem] = useState(false);
  const id = useId();
  const Heading = inSetup ? 'h4' : 'h2';

  async function choose(next: Language) {
    setChosen(next);
    setProblem(false);
    try {
      onChoose?.();
      await chooseLanguage(next);
    } catch {
      setChosen(language());
      setProblem(true);
    }
  }

  return <div className="preference-line">
    <div>
      <Heading><label htmlFor={id}>Idioma · Language</label></Heading>
      {!inSetup && <p id={`${id}-help`}>A tela recarrega ao trocar. O que está em andamento continua.</p>}
      {problem && <p role="alert">Não foi possível salvar o idioma. Tente de novo.</p>}
    </div>
    <select className="orb-motion-select" id={id} value={chosen} aria-describedby={inSetup ? undefined : `${id}-help`}
      onChange={event => void choose(event.target.value === 'en' ? 'en' : 'pt')}>
      <option value="pt" lang="pt-BR">Português (Brasil)</option>
      <option value="en" lang="en-US">English</option>
    </select>
  </div>;
}
