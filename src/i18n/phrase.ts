import { createElement, Fragment, isValidElement, type ReactNode } from 'react';
import { text } from './language.ts';

/** Frase com partes do JSX no meio. A tradução pode mudar a ordem delas. */
export function __x(key: string, ...values: ReactNode[]): ReactNode {
  const parts = text(key).split(/\{(\d+)\}/).map((part, index) => index % 2 ? values[Number(part)] : part);
  if (!parts.some(part => isValidElement(part) || Array.isArray(part))) {
    return parts.map(part => part === null || part === undefined || typeof part === 'boolean' ? '' : String(part)).join('');
  }
  return createElement(Fragment, null, ...parts);
}
