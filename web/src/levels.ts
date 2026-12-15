import type { Domain, Report } from './engine';

export const DOMAINS: Record<Domain, string> = {
  database: '数据库',
  cache: '缓存',
  queue: '消息队列',
  container: '容器与编排',
  network: '网络与 DNS',
  system: '系统与磁盘',
  release: '发布与配置',
  security: '证书与安全',
  other: '其他',
};

export const DIFFICULTY = ['', '入门', '简单', '中等', '困难', '地狱'];

/** 还没人写的关卡，展示在选关页最后，邀请贡献。 */
export const WANTED: { domain: Domain; title: string; hint: string }[] = [
  { domain: 'system', title: '时钟漂移，分布式锁全乱了', hint: 'NTP、单调时钟、租约' },
  { domain: 'network', title: '负载均衡把健康的机器全摘了', hint: '健康检查、慢启动、级联摘除' },
  { domain: 'database', title: '连接池被打满，数据库却很闲', hint: '慢 SQL 持有连接、事务没提交、连接泄漏' },
  { domain: 'queue', title: '定时任务跑了两遍，用户被扣了两次钱', hint: '分布式调度、幂等、补偿' },
  { domain: 'security', title: '凌晨两点，有人在用我们的 AccessKey 开机器挖矿', hint: '密钥泄漏、吊销轮换、账单止血' },
];

export interface LevelRecord {
  plays: number;
  /** 解锁过的结局 id */
  endings: string[];
  best?: {
    title: string;
    badge: string;
    rank_from: string;
    rank_to: string;
    rank_delta: number;
    loss: number;
    loss_text: string;
    duration_minutes: number;
  };
}

const KEY = '3am:records:v1';

export function loadRecords(): Record<string, LevelRecord> {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? '{}');
  } catch {
    return {};
  }
}

/** 记一局结果；最好成绩按职级变化，再按损失比较。 */
export function saveResult(levelId: string, r: Report): void {
  const all = loadRecords();
  const rec: LevelRecord = all[levelId] ?? { plays: 0, endings: [] };
  rec.plays += 1;
  if (!rec.endings.includes(r.ending_id)) rec.endings.push(r.ending_id);
  const b = rec.best;
  if (!b || r.rank_delta > b.rank_delta || (r.rank_delta === b.rank_delta && r.loss < b.loss)) {
    rec.best = {
      title: r.title,
      badge: r.badge,
      rank_from: r.rank_from,
      rank_to: r.rank_to,
      rank_delta: r.rank_delta,
      loss: r.loss,
      loss_text: r.loss_text,
      duration_minutes: r.duration_minutes,
    };
  }
  all[levelId] = rec;
  try {
    localStorage.setItem(KEY, JSON.stringify(all));
  } catch {
    /* 隐私模式下存不了，不影响游戏 */
  }
}
