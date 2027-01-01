import { invoke } from "@tauri-apps/api/core";

let last: Promise<unknown> = Promise.resolve();

/** Asks for something of the account, one after the other: each renewing an ended login would end that of the others. */
export function ask<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  const mine = last.then(() => invoke<T>(command, args));
  last = mine.catch(() => {});
  return mine;
}
