import { useEffect, useRef } from 'preact/hooks';
import { Avatar } from './Avatar';

export interface ChatItem {
  id: number;
  clock: string;
  from: string;
  name: string;
  avatar: string;
  title: string;
  text: string;
}

export interface ToastItem {
  id: number;
  kind: 'chat' | 'clue';
  title: string;
  text: string;
  /** 群消息弹窗带上发送人头像 */
  who?: { from: string; name: string; avatar: string };
}

export function ChatPanel({ scenario, group, items }: { scenario: string; group: string; items: ChatItem[] }) {
  const list = useRef<HTMLOListElement>(null);
  useEffect(() => {
    const el = list.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [items.length]);

  return (
    <section class="chat" aria-label="群聊">
      <div class="panel-title">
        <span>{group}</span>
        <span class="dim">{items.length ? `${new Set(items.map((i) => i.from)).size} 人在说话` : '安静得可怕'}</span>
      </div>
      <ol class="chat-list" ref={list} aria-live="polite">
        {items.map((m) => (
          <li key={m.id} class={m.from === 'me' ? 'msg me' : m.from === 'system' ? 'msg system' : 'msg'}>
            <Avatar scenario={scenario} from={m.from} name={m.name} avatar={m.avatar} />
            <div class="bubble-wrap">
              <div class="who">
                {m.name}
                {m.title && <em>{m.title}</em>}
                <time>{m.clock}</time>
              </div>
              <div class="bubble">{m.text}</div>
            </div>
          </li>
        ))}
      </ol>
      <p class="chat-hint">在终端输入 incident update 加上你的进展，就能回复群里。</p>
    </section>
  );
}

export function Toasts({ scenario, items }: { scenario: string; items: ToastItem[] }) {
  return (
    <div class="toasts" aria-live="assertive">
      {items.map((t) => (
        <div key={t.id} class={`toast ${t.kind}${t.who ? ' has-avatar' : ''}`}>
          {t.who && <Avatar scenario={scenario} size="sm" {...t.who} />}
          <div>
            <strong>{t.title}</strong>
            <p>{t.text}</p>
          </div>
        </div>
      ))}
    </div>
  );
}
