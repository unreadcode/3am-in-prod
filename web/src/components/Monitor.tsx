import { useEffect, useRef } from 'preact/hooks';
import uPlot from 'uplot';
import type { PanelValue, Snapshot } from '../engine';

export interface History {
  minutes: number[];
  series: Record<string, number[]>;
}

const COLOR = { ok: '#55D69C', warn: '#FFB02E', crit: '#FF5A4E', line: '#332E28', dim: '#9D9486' };

export function level(p: PanelValue): 'ok' | 'warn' | 'crit' {
  const v = p.value;
  if (p.low_is_bad) {
    if (p.crit != null && v <= p.crit) return 'crit';
    if (p.warn != null && v <= p.warn) return 'warn';
    return 'ok';
  }
  if (p.crit != null && v >= p.crit) return 'crit';
  if (p.warn != null && v >= p.warn) return 'warn';
  return 'ok';
}

export function fmt(p: PanelValue): string {
  if (p.unit === '¥') return '¥' + Math.round(p.value).toLocaleString('en-US');
  return p.value.toFixed(p.decimals) + (p.unit && p.unit !== '¥' ? p.unit : '');
}

function Chart({ panel, history }: { panel: PanelValue; history: History }) {
  const host = useRef<HTMLDivElement>(null);
  const plot = useRef<uPlot | null>(null);
  const lvl = level(panel);

  useEffect(() => {
    const el = host.current!;
    const thresholds = [panel.warn, panel.crit].filter((x): x is number => x != null);
    const opts: uPlot.Options = {
      width: el.clientWidth || 280,
      height: 64,
      padding: [6, 0, 2, 0],
      cursor: { show: false },
      legend: { show: false },
      scales: {
        x: { time: false },
        y: {
          range: (_u, _min, max) => [0, Math.max(panel.max ?? 0, max * 1.15, (panel.crit ?? 0) * 1.2, 1)],
        },
      },
      axes: [{ show: false }, { show: false }],
      series: [{}, { stroke: COLOR.ok, width: 1.5, fill: 'rgba(85,214,156,0.08)', points: { show: false } }],
      hooks: {
        draw: [
          (u) => {
            const ctx = u.ctx;
            ctx.save();
            ctx.setLineDash([3, 4]);
            ctx.lineWidth = 1;
            thresholds.forEach((t, i) => {
              const y = Math.round(u.valToPos(t, 'y', true)) + 0.5;
              ctx.strokeStyle = i === thresholds.length - 1 ? 'rgba(255,90,78,0.45)' : 'rgba(255,176,46,0.35)';
              ctx.beginPath();
              ctx.moveTo(u.bbox.left, y);
              ctx.lineTo(u.bbox.left + u.bbox.width, y);
              ctx.stroke();
            });
            ctx.restore();
          },
        ],
      },
    };
    plot.current = new uPlot(opts, [[], []], el);
    const ro = new ResizeObserver(() => plot.current?.setSize({ width: el.clientWidth, height: 64 }));
    ro.observe(el);
    return () => {
      ro.disconnect();
      plot.current?.destroy();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    const u = plot.current;
    if (!u) return;
    const color = COLOR[lvl];
    const s = u.series[1];
    s.stroke = () => color;
    s.fill = () => color + '18';
    // 只看最近 90 分钟
    const n = history.minutes.length;
    const from = Math.max(0, n - 90);
    u.setData([history.minutes.slice(from), (history.series[panel.id] ?? []).slice(from)]);
  });

  return (
    <div class={`chart lvl-${lvl}`}>
      <div class="chart-head">
        <span>{panel.label}</span>
        <strong>{fmt(panel)}</strong>
      </div>
      <div ref={host} class="chart-plot" />
    </div>
  );
}

function Meter({ panel }: { panel: PanelValue }) {
  const pct = Math.max(0, Math.min(100, (panel.value / (panel.max ?? 100)) * 100));
  return (
    <div class={`meter lvl-${level(panel)}`}>
      <div class="meter-head">
        <span>{panel.label}</span>
        <strong>{Math.round(panel.value)}%</strong>
      </div>
      <div class="meter-track" role="meter" aria-valuenow={Math.round(panel.value)} aria-valuemin={0} aria-valuemax={100} aria-label={panel.label}>
        <div class="meter-fill" style={{ width: `${pct}%` }} />
      </div>
    </div>
  );
}

export function Monitor({ snap, history }: { snap: Snapshot; history: History }) {
  const charts = snap.panels.filter((p) => p.kind === 'chart');
  const meters = snap.panels.filter((p) => p.kind === 'meter');
  const counters = snap.panels.filter((p) => p.kind === 'counter');
  return (
    <section class="monitor" aria-label="监控">
      <div class="panel-title">
        <span>监控</span>
        <span class="dim">最近 90 分钟</span>
      </div>
      <div class="charts">
        {charts.map((p) => (
          <Chart key={p.id} panel={p} history={history} />
        ))}
      </div>
      <div class="vitals">
        {counters.map((p) => (
          <div class="counter" key={p.id}>
            <span>{p.label}</span>
            <strong>{fmt(p)}</strong>
          </div>
        ))}
        {meters.map((p) => (
          <Meter key={p.id} panel={p} />
        ))}
      </div>
    </section>
  );
}
