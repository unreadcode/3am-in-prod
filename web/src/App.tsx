import { useCallback, useEffect, useRef, useState } from 'preact/hooks';
import { Engine, loadEngine, loadLevels, loadScenario, newSeed } from './engine';
import type { ExecResult, LevelEntry, Mode, Notice, Report, ScenarioInfo, Snapshot } from './engine';
import { LevelSelect } from './components/LevelSelect';
import { loadRecords, saveResult } from './levels';
import { Terminal, type TerminalApi } from './components/Terminal';
import { Monitor, type History } from './components/Monitor';
import { ConfirmDialog, type ConfirmSpec } from './components/ConfirmDialog';
import { level, fmt } from './components/Monitor';
import { ChatPanel, Toasts, type ChatItem, type ToastItem } from './components/Chat';
import { TopBar, type AlertItem } from './components/TopBar';
import { StartScreen, type Settings } from './components/StartScreen';
import { ReportScreen } from './components/ReportCard';
import * as sound from './sound';

type Phase = 'loading' | 'levels' | 'start' | 'playing' | 'report' | 'error';

/** 地址栏 #/<关卡目录名> 直接打开某一关，方便分享；#/ 是选关页。 */
function hashLevel(): string {
  return decodeURIComponent(location.hash.replace(/^#\/?/, ''));
}

/** 终端标题：从提示符里看出你现在在哪台机器、哪个客户端。 */
function where(prompt: string): string {
  const host = prompt.match(/@([\w.-]+)/);
  if (host) return host[1];
  if (/^mysql>/.test(prompt)) return 'mysql 客户端';
  const redis = prompt.match(/^([\w.-]+):\d+>/);
  if (redis) return `redis-cli · ${redis[1]}`;
  if (!prompt.trim()) return '等待中';
  return '终端';
}

export function App() {
  const [phase, setPhase] = useState<Phase>('loading');
  const [error, setError] = useState('');
  const [info, setInfo] = useState<ScenarioInfo | null>(null);
  const [levels, setLevels] = useState<LevelEntry[]>([]);
  const [current, setCurrent] = useState<LevelEntry | null>(null);
  const [records, setRecords] = useState(loadRecords);
  const [settings, setSettings] = useState<Settings>({ mode: 'oncall', spm: 3, sound: false });
  const [snap, setSnap] = useState<Snapshot | null>(null);
  const [chats, setChats] = useState<ChatItem[]>([]);
  const [alerts, setAlerts] = useState<AlertItem[]>([]);
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const [report, setReport] = useState<Report | null>(null);
  const [paused, setPaused] = useState(false);
  const [ask, setAsk] = useState<ConfirmSpec | null>(null);
  const [intro, setIntro] = useState('');
  const [runId, setRunId] = useState(0);

  const game = useRef<Engine | null>(null);
  const history = useRef<History>({ minutes: [], series: {} });
  const term = useRef<TerminalApi | null>(null);
  const seq = useRef(0);
  const ending = useRef(false);

  const fail = (e: unknown) => {
    setError(String(e instanceof Error ? e.message : e));
    setPhase('error');
  };

  // 按地址栏打开选关页或某一关的开始页
  const route = useCallback(async (all: LevelEntry[]) => {
    const id = hashLevel();
    const lv = all.find((l) => l.id === id);
    if (!lv) {
      if (id) window.history.replaceState(null, '', '#/');
      game.current?.free();
      game.current = null;
      setRecords(loadRecords());
      setPhase('levels');
      window.scrollTo(0, 0);
      return;
    }
    try {
      const json = await loadScenario(lv.id);
      const probe = new Engine(json, 1, 'review');
      const i = probe.info();
      probe.free();
      game.current?.free();
      game.current = null;
      setCurrent(lv);
      setInfo(i);
      setSettings((s) => ({ ...s, spm: i.seconds_per_minute }));
      setPhase('start');
      window.scrollTo(0, 0);
    } catch (e) {
      fail(e);
    }
  }, []);

  useEffect(() => {
    let all: LevelEntry[] = [];
    const onHash = () => route(all);
    (async () => {
      try {
        await loadEngine();
        all = await loadLevels();
        setLevels(all);
        await route(all);
        window.addEventListener('hashchange', onHash);
      } catch (e) {
        fail(e);
      }
    })();
    return () => window.removeEventListener('hashchange', onHash);
  }, [route]);

  const record = useCallback(() => {
    const g = game.current;
    if (!g) return;
    const s = g.snapshot();
    const h = history.current;
    if (h.minutes[h.minutes.length - 1] !== s.minute) {
      h.minutes.push(s.minute);
      for (const p of s.panels) (h.series[p.id] ??= []).push(p.value);
    } else {
      for (const p of s.panels) {
        const arr = (h.series[p.id] ??= []);
        arr[arr.length - 1] = p.value;
      }
    }
    setSnap(s);
  }, []);

  const toast = useCallback((t: Omit<ToastItem, 'id'>) => {
    const id = ++seq.current;
    setToasts((ts) => [...ts.slice(-3), { ...t, id }]);
    setTimeout(() => setToasts((ts) => ts.filter((x) => x.id !== id)), t.kind === 'clue' ? 6500 : 5000);
  }, []);

  const finish = useCallback(() => {
    if (ending.current) return;
    ending.current = true;
    setTimeout(() => {
      const r = game.current?.report() ?? null;
      const id = hashLevel();
      if (r && id) saveResult(id, r);
      setReport(r);
      setPhase('report');
    }, 1800);
  }, []);

  // P0 告警来的时候，整个屋子被手机照红一下
  const [flash, setFlash] = useState(0);
  const [flashing, setFlashing] = useState(false);

  const handle = useCallback(
    (ns: Notice[]) => {
      let newChats: ChatItem[] = [];
      let newAlerts: AlertItem[] = [];
      for (const n of ns) {
        const id = ++seq.current;
        switch (n.kind) {
          case 'chat':
            newChats.push({ ...n, id });
            if (n.from !== 'me') toast({ kind: 'chat', title: n.title ? `${n.name}（${n.title}）` : n.name, text: n.text, who: { from: n.from, name: n.name, avatar: n.avatar } });
            break;
          case 'alert':
            newAlerts.push({ ...n, id });
            if (n.level === 'p0') {
              sound.alarm();
              setFlash((f) => f + 1);
              setFlashing(true);
            }
            if (n.level === 'resolved') sound.resolved();
            break;
          case 'clue':
            toast({ kind: 'clue', title: `发现线索：${n.title}`, text: n.detail });
            break;
          case 'end':
            finish();
            break;
        }
      }
      if (newChats.some((c) => c.from !== 'me')) sound.ding();
      if (newChats.length) setChats((c) => [...c, ...newChats].slice(-200));
      if (newAlerts.length) setAlerts((a) => [...a, ...newAlerts].slice(-50));
    },
    [toast, finish],
  );

  const start = useCallback(
    async (s: Settings) => {
      if (!current) return;
      const json = await loadScenario(current.id);
      game.current?.free();
      const g = new Engine(json, newSeed(), s.mode);
      game.current = g;
      history.current = { minutes: [], series: {} };
      ending.current = false;
      sound.setSound(s.sound);
      setSettings(s);
      setChats([]);
      setAlerts([]);
      setToasts([]);
      setFlashing(false);
      setReport(null);
      setPaused(false);
      setIntro(g.intro());
      setRunId((n) => n + 1);
      setPhase('playing');
      record();
      // 开局通知稍微错开一点，像真的被一条条叫醒
      const first = g.takeNotices();
      first.forEach((n, i) => setTimeout(() => handle([n]), 300 + i * 450));
    },
    [handle, record, current],
  );

  // 值班模式：真实时间驱动
  useEffect(() => {
    // 确认框打开时时间也停住：不能让一个弹窗白白烧掉几分钟
    if (phase !== 'playing' || settings.mode !== 'oncall' || paused || ask) return;
    const t = setInterval(() => {
      const g = game.current;
      if (!g || g.ended) return;
      const r = g.tick();
      handle(r.notices);
      record();
    }, settings.spm * 1000);
    return () => clearInterval(t);
  }, [phase, settings.mode, settings.spm, paused, ask, handle, record, runId]);

  // 切到别的标签页时自动暂停，免得回来已经天亮了
  useEffect(() => {
    const onHide = () => {
      if (document.hidden && phase === 'playing' && settings.mode === 'oncall') setPaused(true);
    };
    document.addEventListener('visibilitychange', onHide);
    return () => document.removeEventListener('visibilitychange', onHide);
  }, [phase, settings.mode]);

  const exec = useCallback(
    (line: string): ExecResult | null => {
      const g = game.current;
      if (!g) return null;
      const r = g.exec(line);
      handle(r.notices);
      record();
      return r;
    },
    [handle, record],
  );

  const complete = useCallback((line: string) => game.current?.complete(line) ?? [], []);

  if (phase === 'loading') return <div class="splash">正在接通值班电话……</div>;
  if (phase === 'error')
    return (
      <div class="splash">
        <p>游戏没能加载：{error}</p>
        <p class="dim">刷新页面再试一次。还是不行的话，换用最新版的 Chrome、Edge、Firefox 或 Safari。</p>
      </div>
    );
  const toLevels = () => {
    location.hash = '#/';
  };
  if (phase === 'levels') return <LevelSelect levels={levels} records={records} />;
  if (phase === 'start' && info && current)
    return <StartScreen level={current} info={info} initial={settings} onStart={start} onBack={toLevels} />;
  if (phase === 'report' && report && info)
    return <ReportScreen report={report} onRestart={toLevels} onRetry={() => start(settings)} />;

  const resolveSpec = (): ConfirmSpec => {
    const bad = (snap?.panels ?? []).filter((p) => p.kind === 'chart' && level(p) !== 'ok');
    return {
      title: '在群里宣布已恢复？',
      body: (
        <>
          <p>群里所有人都会看到。宣布之后这一局立刻结束，进入复盘。</p>
          {bad.length > 0 ? (
            <ul class="confirm-warn">
              {bad.map((p) => (
                <li key={p.id} class={`lvl-${level(p)}`}>
                  <span>{p.label}</span>
                  <strong>{fmt(p)}</strong>
                </li>
              ))}
            </ul>
          ) : (
            <p class="confirm-ok">监控上的指标都已经回到正常范围。</p>
          )}
        </>
      ),
      confirm: '宣布恢复',
      cancel: '再看看',
      tone: 'primary',
      onConfirm: () => term.current?.run('incident resolve'),
    };
  };

  const sleepSpec = (): ConfirmSpec => ({
    title: '开飞行模式，继续睡？',
    body: <p>手机会安静下来，这一局直接结束。早上醒来会看到什么，你心里有数。</p>,
    confirm: '睡觉',
    cancel: '算了，起来干活',
    tone: 'danger',
    onConfirm: () => term.current?.run('airplane-mode'),
  });

  return (
    <div class="game" data-ending={ending.current ? 'true' : undefined}>
      <TopBar
        clock={snap?.clock ?? info?.start_clock ?? '03:17'}
        alerts={alerts}
        mode={settings.mode as Mode}
        paused={paused}
        onPause={() => setPaused((p) => !p)}
        onResolve={() => setAsk(resolveSpec())}
        onSleep={() => setAsk(sleepSpec())}
      />
      <main class="desk">
        <section class="term-pane" aria-label="终端">
          <div class="term-title">
            <span class="term-host">{where(snap?.prompt ?? '')}</span>
            <span class="term-hint">Tab 补全，↑ 翻历史，Ctrl+R 搜索，Ctrl+C 中断</span>
          </div>
          <Terminal
            key={runId}
            apiRef={term}
            intro={intro}
            prompt={snap?.prompt ?? '$ '}
            minute={snap?.minute ?? 0}
            onExec={exec}
            onComplete={complete}
          />
          {paused && (
            <button class="paused" onClick={() => setPaused(false)}>
              已暂停，点击继续
            </button>
          )}
        </section>
        <aside class="side">
          {snap && <Monitor snap={snap} history={history.current} />}
          <ChatPanel scenario={current?.id ?? ''} group={info?.chat_group ?? ''} items={chats} />
        </aside>
      </main>
      {flashing && <div class="room-flash" key={flash} aria-hidden="true" onAnimationEnd={() => setFlashing(false)} />}
      <Toasts scenario={current?.id ?? ''} items={toasts} />
      {ask && <ConfirmDialog spec={ask} onClose={() => setAsk(null)} />}
    </div>
  );
}
