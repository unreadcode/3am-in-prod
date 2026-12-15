import { useEffect, useState } from 'preact/hooks';
import { REPO_URL } from './ReportCard';

/** 仓库的 owner/name，从 REPO_URL 里取。 */
const REPO = REPO_URL.replace(/^https:\/\/github\.com\//, '').replace(/\/$/, '');
const CACHE_KEY = '3am.stars';
/** GitHub 匿名 API 每个 IP 每小时只有 60 次，星数缓存一小时。 */
const CACHE_MS = 60 * 60 * 1000;

function cached(): number | null {
  try {
    const c = JSON.parse(localStorage.getItem(CACHE_KEY) || 'null') as { n: number; t: number } | null;
    return c && Date.now() - c.t < CACHE_MS ? c.n : null;
  } catch {
    return null;
  }
}

/** 1234 → 1.2k，和 GitHub 自己的写法一致。 */
function short(n: number): string {
  if (n < 1000) return String(n);
  const k = n / 1000;
  return `${k < 10 ? k.toFixed(1).replace(/\.0$/, '') : Math.round(k)}k`;
}

/** 右上角的 GitHub 按钮：图标、Star、星数。取不到星数（仓库还没公开、离线、限流）就只显示前两样。 */
export function GitHubStar() {
  const [stars, setStars] = useState<number | null>(cached);

  useEffect(() => {
    if (stars !== null) return;
    const ctl = new AbortController();
    fetch(`https://api.github.com/repos/${REPO}`, { signal: ctl.signal, headers: { Accept: 'application/vnd.github+json' } })
      .then((r) => (r.ok ? r.json() : null))
      .then((j: { stargazers_count?: number } | null) => {
        if (typeof j?.stargazers_count !== 'number') return;
        setStars(j.stargazers_count);
        try {
          localStorage.setItem(CACHE_KEY, JSON.stringify({ n: j.stargazers_count, t: Date.now() }));
        } catch {
          /* 隐私模式下写不了，不缓存就是了 */
        }
      })
      .catch(() => {});
    return () => ctl.abort();
  }, []);

  const label = stars === null ? '在 GitHub 上给这个项目点 Star' : `在 GitHub 上给这个项目点 Star，已有 ${stars} 个`;
  return (
    <a class="gh-star" href={REPO_URL} target="_blank" rel="noreferrer" aria-label={label}>
      <span class="gh-star-main">
        <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
          <path
            fill="currentColor"
            d="M8 0c4.42 0 8 3.58 8 8a8.013 8.013 0 0 1-5.45 7.59c-.4.08-.55-.17-.55-.38 0-.27.01-1.13.01-2.2 0-.75-.25-1.23-.54-1.48 1.78-.2 3.65-.88 3.65-3.95 0-.88-.31-1.59-.82-2.15.08-.2.36-1.02-.08-2.12 0 0-.67-.22-2.2.82-.64-.18-1.32-.27-2-.27-.68 0-1.36.09-2 .27-1.53-1.03-2.2-.82-2.2-.82-.44 1.1-.16 1.92-.08 2.12-.51.56-.82 1.28-.82 2.15 0 3.06 1.86 3.75 3.64 3.95-.23.2-.44.55-.51 1.07-.46.21-1.61.55-2.33-.66-.15-.24-.6-.83-1.23-.82-.67.01-.27.38.01.53.34.19.73.9.82 1.13.16.45.68 1.31 2.69.94 0 .67.01 1.3.01 1.49 0 .21-.15.45-.55.38A7.995 7.995 0 0 1 0 8c0-4.42 3.58-8 8-8Z"
          />
        </svg>
        <svg class="gh-star-icon" viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
          <path
            fill="currentColor"
            d="M8 .25a.75.75 0 0 1 .673.418l1.882 3.815 4.21.612a.75.75 0 0 1 .416 1.279l-3.046 2.97.719 4.192a.751.751 0 0 1-1.088.791L8 12.347l-3.766 1.98a.75.75 0 0 1-1.088-.79l.72-4.194L.818 6.374a.75.75 0 0 1 .416-1.28l4.21-.611L7.327.668A.75.75 0 0 1 8 .25Zm0 2.445L6.615 5.5a.75.75 0 0 1-.564.41l-3.097.45 2.24 2.184a.75.75 0 0 1 .216.664l-.528 3.084 2.769-1.456a.75.75 0 0 1 .698 0l2.77 1.456-.53-3.084a.75.75 0 0 1 .216-.664l2.24-2.183-3.096-.45a.75.75 0 0 1-.564-.41L8 2.694Z"
          />
        </svg>
        Star
      </span>
      {stars !== null && <span class="gh-star-count">{short(stars)}</span>}
    </a>
  );
}
