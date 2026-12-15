import init, { Engine } from './wasm/engine.js';
import type {
  ExecResult,
  Notice,
  PanelValue,
  Report,
  ScenarioInfo,
  Snapshot,
  TickResult,
  TimelineEntry,
  LevelEntry,
  Domain,
  Teaser,
} from './wasm/engine.js';

export { Engine };
export type { ExecResult, Notice, PanelValue, Report, ScenarioInfo, Snapshot, TickResult, TimelineEntry, LevelEntry, Domain, Teaser };

export type Mode = 'oncall' | 'review';

let ready: Promise<unknown> | null = null;

export async function loadEngine(): Promise<void> {
  ready ??= init();
  await ready;
}

const cache = new Map<string, string>();

/** 关卡 JSON 由 `3am compile` 在构建时从 YAML 生成。 */
export async function loadScenario(id: string): Promise<string> {
  const hit = cache.get(id);
  if (hit) return hit;
  // 关卡文件会随新版本更新，每次都向服务器确认一下（没变就是一个 304）
  const res = await fetch(`${import.meta.env.BASE_URL}scenarios/${id}.json`, { cache: 'no-cache' });
  if (!res.ok) throw new Error(`加载关卡 ${id} 失败：HTTP ${res.status}`);
  const text = await res.text();
  cache.set(id, text);
  return text;
}

/** 选关页的关卡目录，由 `3am index` 在构建时生成。 */
export async function loadLevels(): Promise<LevelEntry[]> {
  const res = await fetch(`${import.meta.env.BASE_URL}scenarios/index.json`, { cache: 'no-cache' });
  if (!res.ok) throw new Error(`加载关卡列表失败：HTTP ${res.status}`);
  return res.json();
}

export function newSeed(): number {
  return (Math.random() * 0xffffffff) >>> 0;
}

/** 关卡自带图片的地址：scenarios/<id>/assets/... 由构建脚本从关卡目录复制过来。 */
export function assetUrl(scenarioId: string, path: string): string {
  return `${import.meta.env.BASE_URL}scenarios/${scenarioId}/${path}`;
}
