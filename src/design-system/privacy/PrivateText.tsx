import { Fragment } from 'react';
import { SensitiveValue } from './SensitiveValue';
import { privateTextParts } from './textPatterns';

const labels = {
  endpoint: 'Endereço de conexão', ipv4: 'Endereço IPv4', ipv6: 'Endereço IPv6',
  mac: 'Endereço MAC', path: 'Caminho local', identifier: 'Identificador',
};

export function PrivateText({ value }: { value: string }) {
  return <>{privateTextParts(value).map((part, index) => {
    if (part.kind === 'blocked') return <span key={index} aria-label="Credencial protegida">••••••••••••</span>;
    return part.kind ? <SensitiveValue key={index} kind={part.kind} label={labels[part.kind]} value={part.text} />
      : <Fragment key={index}>{part.text}</Fragment>;
  })}</>;
}
