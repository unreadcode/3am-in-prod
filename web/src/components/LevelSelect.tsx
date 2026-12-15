import { useEffect, useMemo, useRef, useState } from 'preact/hooks';
import type { Domain, LevelEntry } from '../engine';
import { DIFFICULTY, DOMAINS, WANTED, type LevelRecord } from '../levels';
import { REPO_URL } from './ReportCard';
import { GitHubStar } from './GitHubStar';

interface Props {
  levels: LevelEntry[];
  records: Record<string, LevelRecord>;
}

function Difficulty({ n }: { n: number }) {
  return (
    <span class="diff" title={`难度：${DIFFICULTY[n]}`}>
      <span class="diff-dots" aria-hidden="true">
        {[1, 2, 3, 4, 5].map((i) => (
          <i key={i} class={i <= n ? 'on' : ''} />
        ))}
      </span>
      {DIFFICULTY[n]}
    </span>
  );
}

/** 标题里开头的时间（03:17）已经单独大字显示了，卡片标题里去掉。 */
function shortTitle(l: LevelEntry): string {
  return l.title.replace(/^\d{1,2}:\d{2}\s*/, '') || l.title;
}

function LevelCard({ l, rec, i }: { l: LevelEntry; rec?: LevelRecord; i: number }) {
  const found = new Set(rec?.endings ?? []);
  const unlocked = l.endings.filter((e) => found.has(e.id));
  return (
    <a class="level" href={`#/${l.id}`} style={`--i: ${i}`}>
      <div class="level-top">
        <span class="level-clock">{l.start_clock}</span>
        <Difficulty n={l.difficulty} />
      </div>
      <h3>{shortTitle(l)}</h3>
      <p class="level-sum">{l.summary}</p>
      <ul class="level-tags" aria-label="标签">
        <li class="domain">{DOMAINS[l.domain]}</li>
        {l.tags.map((t) => (
          <li key={t}>{t}</li>
        ))}
      </ul>
      <div class="level-foot">
        <div class="endings" aria-label={`已解锁 ${unlocked.length} / ${l.endings.length} 个结局`}>
          <span class="endings-row" aria-hidden="true">
            {l.endings.map((e) =>
              found.has(e.id) ? (
                <i key={e.id} class={e.good ? 'got good' : 'got'} title={e.title}>
                  {e.badge}
                </i>
              ) : (
                <i key={e.id} class="locked" />
              ),
            )}
          </span>
          <span class="endings-count">
            结局 {unlocked.length}/{l.endings.length}
          </span>
        </div>
        <p class="best">
          {rec?.best ? (
            <>
              最好成绩：{rec.best.badge} {rec.best.title}，{rec.best.rank_from} → {rec.best.rank_to}
            </>
          ) : (
            '还没值过这个班'
          )}
        </p>
      </div>
    </a>
  );
}

/** 每页几张卡：关卡两行三列，征集的一行。 */
const LEVELS_PER_PAGE = 6;
const WANTED_PER_PAGE = 3;

function Chevron({ dir }: { dir: 'left' | 'right' }) {
  return (
    <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
      <path
        d={dir === 'left' ? 'M10 3 5 8l5 5' : 'M6 3l5 5-5 5'}
        fill="none"
        stroke="currentColor"
        stroke-width="1.6"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
    </svg>
  );
}

/** 翻页条：上一页、页码、下一页。只有一页时不显示。 */
function Pager({ page, pages, onPage, label }: { page: number; pages: number; onPage(p: number): void; label: string }) {
  if (pages <= 1) return null;
  return (
    <nav class="pager" aria-label={label}>
      <button class="pager-step" disabled={page === 0} onClick={() => onPage(page - 1)} aria-label="上一页">
        <Chevron dir="left" />
      </button>
      {Array.from({ length: pages }, (_, i) => (
        <button
          key={i}
          class={i === page ? 'pager-num on' : 'pager-num'}
          aria-current={i === page ? 'page' : undefined}
          aria-label={`第 ${i + 1} 页`}
          onClick={() => onPage(i)}
        >
          {i + 1}
        </button>
      ))}
      <button class="pager-step" disabled={page === pages - 1} onClick={() => onPage(page + 1)} aria-label="下一页">
        <Chevron dir="right" />
      </button>
    </nav>
  );
}

export function LevelSelect({ levels, records }: Props) {
  const [domain, setDomain] = useState<Domain | 'all'>('all');
  const [diff, setDiff] = useState<number | 0>(0);
  const [page, setPage] = useState(0);
  const [wantedPage, setWantedPage] = useState(0);
  /** 翻过页以后，卡片的亮屏动画不再等标题，直接亮 */
  const [turned, setTurned] = useState(false);
  const gridTop = useRef<HTMLDivElement>(null);

  // 领域：有关卡的和正在征集的都列出来，后面跟可玩关卡数
  const domains = useMemo(() => {
    const ds = new Set<Domain>([...levels.map((l) => l.domain), ...WANTED.map((w) => w.domain)]);
    return (Object.keys(DOMAINS) as Domain[])
      .filter((d) => ds.has(d))
      .map((d) => ({ d, n: levels.filter((l) => l.domain === d).length }));
  }, [levels]);
  const diffs = useMemo(() => [...new Set(levels.map((l) => l.difficulty))].sort(), [levels]);

  const shown = levels
    .filter((l) => (domain === 'all' || l.domain === domain) && (!diff || l.difficulty === diff))
    .sort((a, b) => a.difficulty - b.difficulty || a.id.localeCompare(b.id));
  const wanted = WANTED.filter((w) => domain === 'all' || w.domain === domain);

  const pages = Math.max(1, Math.ceil(shown.length / LEVELS_PER_PAGE));
  const cur = Math.min(page, pages - 1);
  const onPage = shown.slice(cur * LEVELS_PER_PAGE, (cur + 1) * LEVELS_PER_PAGE);
  const wantedPages = Math.max(1, Math.ceil(wanted.length / WANTED_PER_PAGE));
  const wCur = Math.min(wantedPage, wantedPages - 1);
  const wantedOnPage = wanted.slice(wCur * WANTED_PER_PAGE, (wCur + 1) * WANTED_PER_PAGE);

  const scrollBack = useRef(false);
  const turn = (p: number) => {
    setPage(p);
    setTurned(true);
    scrollBack.current = true;
  };
  // 翻页条在卡片下面：新的一页渲染好以后，如果卡片顶部在屏幕外，就滚回去
  useEffect(() => {
    if (!scrollBack.current) return;
    scrollBack.current = false;
    const el = gridTop.current;
    if (!el || el.getBoundingClientRect().top >= 0) return;
    const reduce = matchMedia('(prefers-reduced-motion: reduce)').matches;
    el.scrollIntoView({ behavior: reduce ? 'auto' : 'smooth', block: 'start' });
  }, [cur]);
  const filter = (f: () => void) => {
    f();
    setPage(0);
    setWantedPage(0);
    setTurned(true);
  };
  const played = levels.filter((l) => records[l.id]?.plays).length;

  return (
    <div class="levels">
      <header class="levels-head">
        <div>
          <h1>凌晨三点</h1>
          <p class="lede">今晚你值哪一班？</p>
          <p class="sub">
            每一关是一次独立的线上事故，从哪关开始都行。你已经值过 {played} / {levels.length} 个班。
          </p>
        </div>
        <GitHubStar />
      </header>

      <div class="filters">
        <div class="chips" role="group" aria-label="按领域筛选">
          <button class={domain === 'all' ? 'chip on' : 'chip'} aria-pressed={domain === 'all'} onClick={() => filter(() => setDomain('all'))}>
            全部领域 <small>{levels.length}</small>
          </button>
          {domains.map(({ d, n }) => (
            <button key={d} class={domain === d ? 'chip on' : 'chip'} aria-pressed={domain === d} onClick={() => filter(() => setDomain(d))}>
              {DOMAINS[d]} <small>{n}</small>
            </button>
          ))}
        </div>
        <div class="chips" role="group" aria-label="按难度筛选">
          <button class={!diff ? 'chip on' : 'chip'} aria-pressed={!diff} onClick={() => filter(() => setDiff(0))}>
            全部难度
          </button>
          {diffs.map((d) => (
            <button key={d} class={diff === d ? 'chip on' : 'chip'} aria-pressed={diff === d} onClick={() => filter(() => setDiff(d))}>
              {DIFFICULTY[d]}
            </button>
          ))}
        </div>
      </div>

      {shown.length > 0 ? (
        <div ref={gridTop} class="level-pages">
          <div key={`${domain}-${diff}-${cur}`} class={turned ? 'level-grid turned' : 'level-grid'}>
            {onPage.map((l, i) => (
              <LevelCard key={l.id} l={l} rec={records[l.id]} i={i} />
            ))}
          </div>
          <Pager page={cur} pages={pages} onPage={turn} label="关卡翻页" />
        </div>
      ) : (
        <p class="empty">
          {domain !== 'all' ? `${DOMAINS[domain]}` : '这个难度'}还没有关卡。下面是征集中的题目，挑一个来写吧。
        </p>
      )}

      {wanted.length > 0 && (
        <section class="wanted">
          <h2>征集中的关卡</h2>
          <p class="sub">这些事故还没人写成关卡。踩过类似的坑？一个关卡就是一个 YAML 文件。</p>
          <div class="level-grid turned">
            {wantedOnPage.map((w, i) => (
              <a
                key={w.title}
                class="level wish"
                style={`--i: ${i}`}
                href={`${REPO_URL}/blob/main/CONTRIBUTING.md`}
                target="_blank"
                rel="noreferrer"
              >
                <ul class="level-tags">
                  <li class="domain">{DOMAINS[w.domain]}</li>
                </ul>
                <h3>{w.title}</h3>
                <p class="level-sum">{w.hint}</p>
                <span class="wish-cta">我来写这一关</span>
              </a>
            ))}
          </div>
          <Pager page={wCur} pages={wantedPages} onPage={setWantedPage} label="征集关卡翻页" />
        </section>
      )}
    </div>
  );
}
