import type { Mode } from '../engine';

export interface AlertItem {
  id: number;
  clock: string;
  level: 'p0' | 'p1' | 'p2' | 'resolved';
  text: string;
}

interface Props {
  clock: string;
  alerts: AlertItem[];
  mode: Mode;
  paused: boolean;
  onPause(): void;
  onResolve(): void;
  onSleep(): void;
}

const LEVEL: Record<AlertItem['level'], string> = { p0: 'P0', p1: 'P1', p2: 'P2', resolved: '恢复' };

export function TopBar({ clock, alerts, mode, paused, onPause, onResolve, onSleep }: Props) {
  const recent = alerts.slice(-3).reverse();
  const latest = recent[0];
  const firing = latest && latest.level !== 'resolved';
  const [hh, mm] = clock.split(':');
  return (
    <header class="topbar">
      <div class="now">
        <span class={`beacon${firing ? ' firing' : ''}`} aria-hidden="true" />
        <div class="clock" aria-label={`现在是 ${clock}`}>
          {hh}
          <span class={paused ? 'colon still' : 'colon'}>:</span>
          {mm}
        </div>
      </div>
      <ul class="alerts" aria-label="最新告警">
        {recent.length === 0 && <li class="alert quiet">暂时没有新告警</li>}
        {recent.map((a, i) => (
          <li key={a.id} class={`alert ${a.level}${i === 0 ? ' latest' : ''}`}>
            <b>{LEVEL[a.level]}</b>
            <time>{a.clock}</time>
            <span>{a.text}</span>
          </li>
        ))}
      </ul>
      <div class="actions">
        {mode === 'oncall' && (
          <button class="ghost" onClick={onPause} aria-pressed={paused}>
            {paused ? '继续' : '暂停'}
          </button>
        )}
        <button class="ghost" onClick={onSleep}>
          开飞行模式睡觉
        </button>
        <button class="primary" onClick={onResolve}>
          宣布恢复
        </button>
      </div>
    </header>
  );
}
