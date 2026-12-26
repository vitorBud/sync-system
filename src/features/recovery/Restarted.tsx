import { useEffect, useState } from 'react';
import { invoke } from '../../platform/invoke.ts';
import { native } from '../../platform/window';
import { restartedText } from './copies';

/** Avisa quando um banco danificado foi guardado e recomeçou vazio nesta abertura. */
export function Restarted() {
  const [text, setText] = useState('');
  useEffect(() => {
    if (native) invoke<string[]>('storage_restarted').then(names => setText(restartedText(names))).catch(() => {});
  }, []);
  if (!text) return null;
  return <div className="control-feedback recovery-notice" role="status"><p>{text}</p>
    <button type="button" className="ui-button" onClick={() => setText('')}>Entendi</button></div>;
}
