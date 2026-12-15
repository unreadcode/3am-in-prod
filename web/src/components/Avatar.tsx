import { useState } from 'preact/hooks';
import { assetUrl } from '../engine';

/**
 * 群聊头像。写法和引擎的 avatar_kind 一致：
 * http(s) 链接、assets/ 下的本地图片、一两个字或 emoji；没写就像钉钉一样用名字生成文字头像。
 * 图片加载失败时也退回文字头像。
 */
interface Props {
  scenario: string;
  from: string;
  name: string;
  avatar: string;
  size?: 'sm' | 'md';
}

const PALETTE = ['#4f7a9a', '#2f8a7f', '#b06a34', '#7d5a9e', '#b04d63', '#5a7d3a', '#6f6658', '#a67c2a'];

function hash(s: string): number {
  let h = 0;
  for (const ch of s) h = (h * 31 + ch.codePointAt(0)!) >>> 0;
  return h;
}

/** 钉钉式文字头像：中文名取后两个字，英文名取首字母。 */
export function nameInitials(name: string, from: string): string {
  if (from === 'me') return '我';
  if (from === 'system') return '系统';
  const clean = name.replace(/[（(].*?[)）]/g, '').trim() || name;
  const han = [...clean].filter((c) => /\p{Script=Han}/u.test(c));
  if (han.length) return han.slice(-2).join('');
  const words = clean.split(/\s+/).filter(Boolean);
  return words
    .slice(0, 2)
    .map((w) => w[0]!.toUpperCase())
    .join('');
}

export function Avatar({ scenario, from, name, avatar, size = 'md' }: Props) {
  const [broken, setBroken] = useState(false);
  const a = avatar.trim();
  const isUrl = /^https?:\/\//i.test(a);
  const isFile = a.startsWith('assets/');
  const cls = `avatar ${size}`;

  if ((isUrl || isFile) && !broken) {
    return (
      <img
        class={cls}
        src={isUrl ? a : assetUrl(scenario, a)}
        alt=""
        aria-hidden="true"
        loading="lazy"
        decoding="async"
        referrerPolicy="no-referrer"
        onError={() => setBroken(true)}
      />
    );
  }
  if (a && !isUrl && !isFile) {
    return (
      <span class={`${cls} text`} aria-hidden="true">
        {a}
      </span>
    );
  }
  const initials = nameInitials(name, from);
  const bg = from === 'system' ? '#4a4239' : from === 'me' ? '#8a6a3c' : PALETTE[hash(from) % PALETTE.length];
  return (
    <span class={`${cls} initials${initials.length > 1 ? ' two' : ''}`} style={{ background: bg }} aria-hidden="true">
      {initials}
    </span>
  );
}
