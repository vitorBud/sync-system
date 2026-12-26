import { createContext, useContext, useRef } from 'react';

export type Feedback = { text: string; error?: boolean } | undefined;
export const FeedbackContext = createContext<Feedback>(undefined);

/** O erro de uma ação dentro do diálogo. A mensagem da tela fica atrás dele. */
export function DialogError() {
  const feedback = useContext(FeedbackContext);
  const before = useRef(feedback);
  return feedback?.error && feedback !== before.current ? <p className="control-feedback" role="alert">{feedback.text}</p> : null;
}
