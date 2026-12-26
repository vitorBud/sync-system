import { invoke as call, type InvokeArgs } from '@tauri-apps/api/core';
import { language, rustAnswer } from '../i18n/language.ts';

/** Pede algo ao Rust. Em inglês, as mensagens dele chegam traduzidas. */
export async function invoke<T = unknown>(command: string, args?: InvokeArgs): Promise<T> {
  if (language() === 'pt') return call<T>(command, args);
  try { return rustAnswer(await call<T>(command, args)); }
  catch (error) { throw rustAnswer(error); }
}
