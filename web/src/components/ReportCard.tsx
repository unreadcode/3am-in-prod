import { useEffect, useRef, useState } from 'preact/hooks';
import { toPng } from 'html-to-image';
import type { Report } from '../engine';

/** 部署后的仓库地址，结算卡和分享文案里会用到。 */
export const REPO_URL = 'https://github.com/unreadcode/3am-in-prod';

/** 带上 #/<关卡>，朋友点开直接进同一关。 */
function playUrl(): string {
  return location.href;
}

function keyTimeline(r: Report) {
  const items = r.timeline.filter((t) => t.key);
  // 卡片空间有限：保留最后一条（结局），其余取前 8 条
  if (items.length <= 9) return items;
  return [...items.slice(0, 8), items[items.length - 1]];
}

function shareText(r: Report): string {
  return `我在《凌晨三点》里处理了一次线上事故「${r.scenario_title}」：持续 ${r.duration_minutes} 分钟，公司损失 ${r.loss_text}，职级 ${r.rank_from} → ${r.rank_to}，获得称号「${r.title}」。你能做得更好吗？${playUrl()}`;
}

const TIMELINE_KIND: Record<string, string> = { cmd: '执行', clue: '发现', end: '结局', chat: '群消息', alert: '告警' };

/** 损失金额从 0 滚到最终值：数字一路往上跳，比直接给结果更疼。 */
function CountUp({ to, final }: { to: number; final: string }) {
  const reduce = typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;
  const [v, setV] = useState(reduce ? to : 0);
  useEffect(() => {
    if (reduce) return;
    const t0 = performance.now();
    const dur = 1100;
    let raf = 0;
    const step = (t: number) => {
      const p = Math.min(1, (t - t0) / dur);
      setV(to * (1 - Math.pow(1 - p, 3)));
      if (p < 1) raf = requestAnimationFrame(step);
    };
    raf = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf);
  }, [to, reduce]);
  if (v >= to) return <>{final}</>;
  const prefix = final.match(/^[^\d]*/)?.[0] ?? '';
  return <>{prefix + Math.round(v).toLocaleString('en-US')}</>;
}

export function ReportCard({ r }: { r: Report }) {
  const d = new Date();
  const ymd = `${d.getFullYear()}${String(d.getMonth() + 1).padStart(2, '0')}${String(d.getDate()).padStart(2, '0')}`;
  const no = `INC-${ymd}-${String(r.seed % 10000).padStart(4, '0')}`;
  const delta = r.rank_delta > 0 ? `晋升 ${r.rank_delta} 级` : r.rank_delta < 0 ? `降 ${-r.rank_delta} 级` : '维持原级';
  const facts = [
    { k: '持续时长', v: `${r.duration_minutes} 分钟`, sub: `${r.start_clock} 至 ${r.end_clock}` },
    { k: '公司损失', v: <CountUp to={r.loss} final={r.loss_text} />, cls: 'loss' },
    { k: '找到线索', v: `${r.clues_found} / ${r.clues_total}` },
    ...r.stats.map((s) => ({ k: s.label, v: s.value })),
  ];
  return (
    <article class={`form ${r.good ? 'good' : 'bad'}`}>
      <header class="form-head">
        <h2>事故复盘与职级评定审批单</h2>
        <dl>
          <div>
            <dt>单号</dt>
            <dd>{no}</dd>
          </div>
          <div>
            <dt>模式</dt>
            <dd>{r.mode === 'oncall' ? '值班模式' : '复盘模式'}</dd>
          </div>
        </dl>
      </header>

      <table class="form-grid">
        <tbody>
          <tr>
            <th scope="row">事故名称</th>
            <td colSpan={3}>{r.scenario_title}</td>
          </tr>
          {chunk(facts, 2).map((row, i) => (
            <tr key={i}>
              {row.map((f) => [
                <th scope="row" key={f.k + 'k'}>
                  {f.k}
                </th>,
                <td key={f.k + 'v'} class={f.cls} colSpan={row.length === 1 ? 3 : 1}>
                  {f.v}
                  {f.sub && <small>{f.sub}</small>}
                </td>,
              ])}
            </tr>
          ))}
          <tr class="rank-row">
            <th scope="row">职级调整</th>
            <td colSpan={3}>
              <div class="rank">
                <span class="from">{r.rank_from}</span>
                <span class="arrow" aria-hidden="true">
                  ⟶
                </span>
                <span class="to">{r.rank_to}</span>
                <small>{delta}</small>
              </div>
              <div class="seal" aria-label={`获得称号：${r.title}`}>
                <span class="seal-badge">{r.badge}</span>
                <span class={`seal-title${[...r.title].length > 4 ? ' long' : ''}`}>{r.title}</span>
                <span class="seal-org">值班评定专用章</span>
              </div>
            </td>
          </tr>
          <tr>
            <th scope="row">审批意见</th>
            <td colSpan={3} class="opinion">
              {r.comment
                .trim()
                .split('\n')
                .filter(Boolean)
                .map((l, i) => (
                  <p key={i}>{l}</p>
                ))}
            </td>
          </tr>
          <tr>
            <th scope="row">处理记录</th>
            <td colSpan={3} class="log">
              <ol>
                {keyTimeline(r).map((t, i) => (
                  <li key={i} class={t.kind}>
                    <time>{t.clock}</time>
                    <em>{TIMELINE_KIND[t.kind] ?? ''}</em>
                    {t.kind === 'cmd' ? <code>{t.text}</code> : <span>{t.text}</span>}
                  </li>
                ))}
              </ol>
            </td>
          </tr>
        </tbody>
      </table>

      <ol class="flow" aria-label="审批流程">
        <li>
          <b>值班工程师</b>
          <span>提交 {r.end_clock}</span>
        </li>
        <li>
          <b>直属上级</b>
          <span>已阅</span>
        </li>
        <li class={r.good ? 'ok' : 'no'}>
          <b>复盘委员会</b>
          <span>{r.good ? '通过' : '通报批评'}</span>
        </li>
      </ol>

      <footer class="form-foot">
        <span>凌晨三点，一个开源的线上事故模拟游戏</span>
        <span>{REPO_URL.replace('https://', '')}</span>
      </footer>
    </article>
  );
}

function chunk<T>(xs: T[], n: number): T[][] {
  const out: T[][] = [];
  for (let i = 0; i < xs.length; i += n) out.push(xs.slice(i, i + n));
  return out;
}

export function ReportScreen({ report, onRestart, onRetry }: { report: Report; onRestart(): void; onRetry(): void }) {
  const card = useRef<HTMLDivElement>(null);
  const [note, setNote] = useState('');

  const save = async () => {
    if (!card.current) return;
    setNote('正在生成图片……');
    try {
      const url = await toPng(card.current, { pixelRatio: 2, cacheBust: true, backgroundColor: '#161412' });
      const a = document.createElement('a');
      a.href = url;
      a.download = `凌晨三点-${report.title}.png`;
      a.click();
      setNote('图片已保存');
    } catch (e) {
      setNote('图片没生成出来，直接截图也一样');
      console.error(e);
    }
  };

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(shareText(report));
      setNote('战报文字已复制');
    } catch {
      setNote('没复制成功：浏览器不允许访问剪贴板');
    }
  };

  return (
    <div class="report">
      <div class="card-frame" ref={card}>
        <ReportCard r={report} />
      </div>
      <div class="report-actions">
        <button class="primary" onClick={save}>
          保存为图片
        </button>
        <button class="ghost" onClick={copy}>
          复制战报文字
        </button>
        <button class="ghost" onClick={onRetry}>
          再值一次班
        </button>
        <button class="ghost" onClick={onRestart}>
          选别的关卡
        </button>
        <a class="ghost link" href={REPO_URL} target="_blank" rel="noreferrer">
          去 GitHub 看源码、写关卡
        </a>
        <p class="report-note" role="status">
          {note}
        </p>
      </div>
    </div>
  );
}
