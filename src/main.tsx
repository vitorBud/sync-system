import './styles/features';
import './styles.css';
import { loadLanguage } from './i18n/language';

// Os textos são lidos quando cada módulo carrega, então o idioma precisa vir antes.
void loadLanguage().then(() => import('./start'));
