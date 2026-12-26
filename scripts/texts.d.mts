import type { Plugin } from 'vite';

type Catalog = Record<string, string>;
export function catalog(): Catalog;
export function nativeCatalog(): Catalog;
export function compile(code: string, file: string, known: Catalog, seen?: (text: string, line: number) => void): string;
export function rustLiterals(code: string): { text: string; line: number }[];
export function collect(): Map<string, string>;
export function collectNative(): { needed: Map<string, string>; present: Set<string> };
/** Textos do catálogo usados em comparações, onde a troca mudaria o comportamento. */
export function compared(): string[];
export function texts(): Plugin;
