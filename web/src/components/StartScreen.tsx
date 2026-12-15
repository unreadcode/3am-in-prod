import { useState } from 'preact/hooks';
import type { LevelEntry, Mode, ScenarioInfo } from '../engine';
import { DIFFICULTY, DOMAINS } from '../levels';

export interface Settings {
  mode: Mode;
  /** 现实多少秒 = 事故 1 分钟 */
  spm: number;
  sound: boolean;
}

const SPEEDS = [
  { spm: 4, label: '慢一点', note: '4 秒' },
  { spm: 3, label: '标准', note: '3 秒' },
  { spm: 1, label: '真实压力', note: '1 秒' },
];

/** 锁屏上依次弹出的通知：来自关卡的 teaser，没写就用标题和简介凑一条。 */
function notifications(level: LevelEntry) {
  return level.teaser?.notifications ?? [{ app: '告警中心', time: level.start_clock, title: level.title, text: level.summary }];
}

interface Props {
  level: LevelEntry;
  info: ScenarioInfo;
  initial: Settings;
  onStart(s: Settings): void;
  onBack(): void;
}

export function StartScreen({ level, info, initial, onStart, onBack }: Props) {
  const notes = notifications(level);
  const [s, set] = useState<Settings>(initial);
  const [hh, mm] = info.start_clock.split(':');

  return (
    <div class="start">
      <div class="phone-spot">
        <div class="phone" role="img" aria-label={`手机锁屏，${info.start_clock}，有 ${notes.length} 条未读通知`}>
          <div class="phone-screen">
            {/* 顶部的药丸形挖孔：告警进来时撑开成一条实时通知，震完缩回去，只留一个闪烁的红点 */}
            <div class="island" aria-hidden="true">
              <div class="island-live">
                <span class="island-icon">P0</span>
                <span class="island-text">
                  <b>{notes[0].app}</b>
                  <span>{notes[0].title.replace(/^\[P\d\]\s*/, '')}</span>
                </span>
                <span class="island-wave">
                  <i />
                  <i />
                  <i />
                  <i />
                </span>
              </div>
              <div class="island-mini">
                <span class="island-dot" />
                <span class="island-count">{notes.length}</span>
              </div>
            </div>
            <div class="lock-date">{level.teaser?.date || '凌晨'}</div>
            <div class="lock-time">
              {hh}:{mm}
            </div>
            <ol class="lock-notes">
              {notes.map((n, i) => (
                <li key={i} class="note" style={{ '--i': i } as Record<string, number>}>
                  <div class="note-head">
                    <span>{n.app}</span>
                    <time>{n.time}</time>
                  </div>
                  <strong>{n.title}</strong>
                  <p>{n.text}</p>
                </li>
              ))}
            </ol>
          </div>
        </div>
      </div>

      <div class="brief">
        <button class="back" onClick={onBack}>
          返回关卡列表
        </button>
        <h1>{info.title}</h1>
        <p class="level-line">
          <span>{DOMAINS[level.domain]}</span>
          <span>难度：{DIFFICULTY[level.difficulty]}</span>
          {level.authors.length > 0 && <span>作者：{level.authors.join('、')}</span>}
        </p>
        <p class="lede">{info.summary}</p>
        <p class="sub">
          你是这周的值班工程师，手上只有一个终端。每条命令的输出都来自系统此刻的状态。查清发生了什么，再把它修好。小心：有些看起来很合理的操作，会让事情更糟。
        </p>

        <fieldset class="modes">
          <legend class="sr-only">玩法</legend>
          <label class={s.mode === 'oncall' ? 'on' : ''}>
            <input type="radio" name="mode" checked={s.mode === 'oncall'} onChange={() => set({ ...s, mode: 'oncall' })} />
            <b>值班模式</b>
            <span>时间一直在走，群消息一条接一条</span>
          </label>
          <label class={s.mode === 'review' ? 'on' : ''}>
            <input type="radio" name="mode" checked={s.mode === 'review'} onChange={() => set({ ...s, mode: 'review' })} />
            <b>复盘模式</b>
            <span>不计时，每条命令算事故里的 1 分钟</span>
          </label>
        </fieldset>

        <div class="opts">
          {s.mode === 'oncall' && (
            <fieldset class="seg">
              <legend>事故里的 1 分钟等于现实几秒</legend>
              <div class="seg-track">
                {SPEEDS.map((sp) => (
                  <label key={sp.spm} class={s.spm === sp.spm ? 'on' : ''}>
                    <input type="radio" name="speed" checked={s.spm === sp.spm} onChange={() => set({ ...s, spm: sp.spm })} />
                    {sp.label}
                    <small>{sp.note}</small>
                  </label>
                ))}
              </div>
            </fieldset>
          )}
          <label class="switch">
            <input type="checkbox" checked={s.sound} onChange={(e) => set({ ...s, sound: (e.target as HTMLInputElement).checked })} />
            <span class="switch-ui" aria-hidden="true" />
            告警音效
          </label>
        </div>

        <button class="wake" onClick={() => onStart(s)} autofocus>
          起床，打开电脑
        </button>
        <p class="fine">游戏完全在你的浏览器里运行，不上传任何数据。</p>
      </div>
    </div>
  );
}
