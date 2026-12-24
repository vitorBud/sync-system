import type { Message, Problem, Source, ToolResult } from './api.ts';

/** Uma pergunta com tudo o que veio depois dela. */
export type Turn = {
  id: number; atUtcMs: number; question: string;
  parts: ({ type: 'text'; id: number; text: string } | { type: 'tool'; id: string; result: ToolResult })[];
  problem: Problem | null;
  /** Falta uma resposta final, por exemplo porque o SYNC fechou no meio. */
  open: boolean;
};

export function groupTurns(messages: readonly Message[]): Turn[] {
  const turns: Turn[] = [];
  for (const { id, atUtcMs, body } of messages) {
    if (body.role === 'user') {
      turns.push({ id, atUtcMs, question: body.text, parts: [], problem: null, open: true });
      continue;
    }
    const turn = turns.at(-1);
    if (!turn) continue;
    if (body.role === 'tools') {
      turn.parts.push(...body.results.map(result => ({ type: 'tool' as const, id: result.callId, result })));
      turn.open = true;
      continue;
    }
    if (body.text.trim()) turn.parts.push({ type: 'text', id, text: body.text });
    turn.problem = body.problem;
    turn.open = body.calls.length > 0;
  }
  return turns;
}

/** Fontes da conversa pelo nome curto. A leitura mais nova substitui a anterior. */
export function sourcesByName(messages: readonly Message[]) {
  const sources = new Map<string, Source>();
  for (const { body } of messages) {
    if (body.role !== 'tools') continue;
    for (const source of body.results.flatMap(result => result.sources)) sources.set(source.name, source);
  }
  return sources;
}
