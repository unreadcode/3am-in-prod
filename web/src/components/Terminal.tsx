import { useEffect, useRef } from 'preact/hooks';
import type { RefObject } from 'preact';
import { Terminal as XTerm, type IMarker } from '@xterm/xterm';
import { FitAddon } from '@xterm/addon-fit';
import type { ExecResult } from '../engine';

export interface TerminalApi {
  /** 像玩家亲手输入一样执行一条命令（按钮触发时用）。 */
  run(line: string): void;
}

interface Props {
  apiRef: RefObject<TerminalApi | null>;
  intro: string;
  prompt: string;
  minute: number;
  onExec(line: string): ExecResult | null;
  onComplete(line: string): string[];
}

const C = {
  reset: '\x1b[0m',
  dim: '\x1b[38;2;157;148;134m',
  narr: '\x1b[3;38;2;199;170;120m',
  red: '\x1b[38;2;255;90;78m',
  amber: '\x1b[38;2;255;176;46m',
  green: '\x1b[38;2;85;214;156m',
  cyan: '\x1b[38;2;241;211;162m',
  bold: '\x1b[1m',
};

/** 一个字符在终端里占几格：CJK 和 emoji 占两格。 */
function charWidth(ch: string): number {
  const c = ch.codePointAt(0)!;
  return (c >= 0x1100 && c <= 0x115f) ||
    (c >= 0x2e80 && c <= 0xa4cf) ||
    (c >= 0xac00 && c <= 0xd7a3) ||
    (c >= 0xf900 && c <= 0xfaff) ||
    (c >= 0xfe30 && c <= 0xfe4f) ||
    (c >= 0xff00 && c <= 0xff60) ||
    (c >= 0xffe0 && c <= 0xffe6) ||
    (c >= 0x1f300 && c <= 0x1faff)
    ? 2
    : 1;
}

function width(s: string | string[]): number {
  let w = 0;
  for (const ch of s) w += charWidth(ch);
  return w;
}

function colorPrompt(p: string): string {
  if (!p) return '';
  const m = p.match(/^(\S+@[\w-]+)(:.*)$/);
  if (m) return `${C.green}${m[1]}${C.reset}${C.cyan}${m[2]}${C.reset}`;
  return `${C.cyan}${p}${C.reset}`;
}

const ERR_LINE =
  /^(ERROR|Error|FATAL|bash: |zsh: |ssh: |kill: |DBI connect|which: no |\(error\))|^[\w.-]+: .*(No such file or directory|command not found|Not a directory|Is a directory|cannot access|cannot open|cannot remove|cannot stat|not found|invalid)/;

/** 给引擎的纯文本输出上一点颜色：旁白、错误。 */
function colorize(text: string): string {
  return text
    .split('\n')
    .map((l) => {
      if (/^\s*（.*）\s*$/.test(l)) return `${C.narr}${l}${C.reset}`;
      if (ERR_LINE.test(l)) return `${C.red}${l}${C.reset}`;
      if (/^\[P0\]/.test(l)) return `${C.red}${C.bold}${l}${C.reset}`;
      return l;
    })
    .join('\r\n');
}

function commonPrefix(xs: string[]): string {
  if (!xs.length) return '';
  let p = xs[0];
  for (const x of xs) {
    while (!x.toLowerCase().startsWith(p.toLowerCase())) p = p.slice(0, -1);
  }
  return p;
}

const isWordChar = (ch: string) => /[\p{L}\p{N}_]/u.test(ch);

// 按键序列
const KEYS = {
  home: ['\x1b[H', '\x1bOH', '\x1b[1~', '\x1b[7~', '\x01'],
  end: ['\x1b[F', '\x1bOF', '\x1b[4~', '\x1b[8~', '\x05'],
  left: ['\x1b[D', '\x1bOD', '\x02'],
  right: ['\x1b[C', '\x1bOC', '\x06'],
  wordLeft: ['\x1bb', '\x1b[1;5D', '\x1b[1;3D', '\x1b[1;9D'],
  wordRight: ['\x1bf', '\x1b[1;5C', '\x1b[1;3C', '\x1b[1;9C'],
  up: ['\x1b[A', '\x1bOA', '\x10'],
  down: ['\x1b[B', '\x1bOB', '\x0e'],
};
const is = (k: keyof typeof KEYS, d: string) => KEYS[k].includes(d);

export function Terminal({ apiRef, intro, prompt, minute, onExec, onComplete }: Props) {
  const host = useRef<HTMLDivElement>(null);
  // 回调和最新状态放进 ref，xterm 的事件处理器只注册一次
  const live = useRef({ prompt, minute, onExec, onComplete });
  live.current = { prompt, minute, onExec, onComplete };
  const busyUntil = useRef<number | null>(null);
  const termRef = useRef<XTerm | null>(null);
  const unlock = useRef<() => void>(() => {});

  useEffect(() => {
    const term = new XTerm({
      fontFamily: '"Sarasa Mono SC", "JetBrains Mono", "SF Mono", Menlo, Consolas, "PingFang SC", "Noto Sans Mono CJK SC", monospace',
      fontSize: 14,
      lineHeight: 1.25,
      cursorBlink: true,
      scrollback: 5000,
      allowProposedApi: true,
      macOptionIsMeta: true,
      theme: {
        background: '#0E0D0B',
        foreground: '#EDE6DA',
        cursor: '#F1D3A2',
        cursorAccent: '#0E0D0B',
        selectionBackground: '#4A3F30',
      },
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.open(host.current!);
    termRef.current = term;
    const doFit = () => {
      try {
        fit.fit();
      } catch {
        /* 容器还没尺寸 */
      }
    };
    doFit();
    const ro = new ResizeObserver(doFit);
    ro.observe(host.current!);

    // ---------------------------------------------------------- 行编辑状态
    let buf: string[] = []; // 按码点存，方便处理中文
    let cur = 0; // 光标在 buf 里的位置
    let row = 0; // 光标相对提示符起始行往下了几行（折行时）
    let promptText = live.current.prompt;
    const hist: string[] = [];
    let hi = 0; // 正在浏览的历史位置；== hist.length 表示在编辑草稿
    let draft: string[] = [];
    let killed = ''; // Ctrl+W/U/K 剪下来的，Ctrl+Y 粘回去
    let lastKey = '';
    let typeahead: string[] = []; // 命令执行期间敲的键，执行完再回放
    // Ctrl+R 反向搜索
    let search: { query: string; at: number; failed: boolean; saved: string[] } | null = null;

    const searchMatch = () => (search && search.at >= 0 && search.at < hist.length ? hist[search.at] : '');

    /** 重画当前输入行（处理折行和光标位置）。 */
    const redraw = () => {
      const cols = term.cols;
      let plainPrompt: string;
      let colored: string;
      let text: string[];
      let curW: number;
      if (search) {
        const m = searchMatch();
        plainPrompt = `(${search.failed ? 'failed ' : ''}reverse-i-search)\`${search.query}': `;
        colored = `${C.dim}${plainPrompt}${C.reset}`;
        text = [...m];
        const pos = search.query ? m.indexOf(search.query) : 0;
        curW = width(m.slice(0, Math.max(0, pos)));
      } else {
        plainPrompt = promptText;
        colored = colorPrompt(promptText);
        text = buf;
        curW = width(buf.slice(0, cur));
      }
      const pw = width(plainPrompt);
      let out = (row > 0 ? `\x1b[${row}A` : '') + '\r\x1b[J' + colored + text.join('');
      const endOff = pw + width(text);
      // 正好写满一行时 xterm 停在行尾，补一个空格让光标真的换行
      if (endOff > 0 && endOff % cols === 0) out += ' \b';
      const endRow = Math.floor(endOff / cols);
      const curOff = pw + curW;
      const r = Math.floor(curOff / cols);
      const c = curOff % cols;
      if (endRow > r) out += `\x1b[${endRow - r}A`;
      out += '\r' + (c > 0 ? `\x1b[${c}C` : '');
      row = r;
      term.write(out);
    };

    // 提示符所在的行打一个标记：终端尺寸变化时 xterm 会重排折行，
    // 标记会跟着移动，用它和真实光标位置重新算出光标在第几行
    let marker: IMarker | undefined;
    const markPrompt = () =>
      term.write('', () => {
        marker?.dispose();
        marker = term.registerMarker(-row); // 光标可能在折行后的第 row 行
      });
    const resizeSub = term.onResize(() => {
      if (term.options.disableStdin || busyUntil.current !== null) return;
      term.write('', () => {
        if (!marker || marker.isDisposed || marker.line < 0) return;
        const b = term.buffer.active;
        row = Math.max(0, b.baseY + b.cursorY - marker.line);
        redraw();
      });
    });

    const freshPrompt = (p?: string) => {
      if (p !== undefined) promptText = p;
      buf = [];
      cur = 0;
      row = 0;
      hi = hist.length;
      draft = [];
      redraw();
      markPrompt();
    };

    const setBuf = (s: string | string[]) => {
      buf = typeof s === 'string' ? [...s] : s.slice();
      cur = buf.length;
      redraw();
    };

    /** 把光标挪到输入末尾再换行，输出从下一行开始。 */
    const finishLine = () => {
      cur = buf.length;
      redraw();
      term.write('\r\n');
    };

    const remember = (line: string) => {
      if (line && hist[hist.length - 1] !== line) hist.push(line);
      hi = hist.length;
    };

    const submit = () => {
      const raw = buf.join('');
      finishLine();
      buf = [];
      cur = 0;
      row = 0;
      const r = live.current.onExec(raw);
      if (!r) {
        freshPrompt();
        return;
      }
      // 引擎会告诉我们记进历史的是哪一行（!! 展开以后的）
      remember(r.history ?? raw.trim());
      if (r.clear) term.write('\x1b[H\x1b[2J\x1b[3J');
      if (r.output) term.write(colorize(r.output) + (r.output.endsWith('\n') ? '' : '\r\n'));
      if (r.ended) {
        term.write(`\r\n${C.amber}—— 事故结束，正在生成复盘报告 ——${C.reset}\r\n`);
        term.options.disableStdin = true;
        return;
      }
      promptText = r.prompt; // 命令可能切换了上下文（ssh、mysql、cd）
      if (r.busy > 0) {
        busyUntil.current = live.current.minute + r.busy;
        term.write(`${C.dim}（命令执行中，预计 ${r.busy} 分钟……）${C.reset}\r\n`);
        return;
      }
      freshPrompt();
    };

    const interrupt = () => {
      // 像 bash 一样：在当前位置显示 ^C，换行，丢掉这一行
      if (search) {
        buf = [...searchMatch()];
        search = null;
      }
      cur = buf.length;
      redraw();
      term.write(`${C.dim}^C${C.reset}\r\n`);
      buf = [];
      const r = live.current.onExec('^C'); // 卡住的 mysql 会话靠它中断
      if (r?.output && r.output !== '^C') term.write(colorize(r.output) + '\r\n');
      freshPrompt(r?.prompt ?? promptText);
    };

    // ---------------------------------------------------------- 编辑操作
    const insert = (s: string) => {
      const chars = [...s];
      buf.splice(cur, 0, ...chars);
      cur += chars.length;
      redraw();
    };

    const kill = (from: number, to: number, append: 'before' | 'after', prev: string) => {
      if (from >= to) return;
      const piece = buf.slice(from, to).join('');
      // 连续剪切会累积，和 readline 一样
      const chain = ['\x17', '\x15', '\x0b', '\x1b\x7f', '\x1bd'].includes(prev);
      killed = chain ? (append === 'before' ? piece + killed : killed + piece) : piece;
      buf.splice(from, to - from);
      cur = from;
      redraw();
    };

    /** 光标往左跳过一个「词」：Ctrl+W 按空白分词，Alt 系列按字母数字分词。 */
    const wordStart = (shellWord: boolean) => {
      let i = cur;
      const sep = shellWord ? (ch: string) => /\s/.test(ch) : (ch: string) => !isWordChar(ch);
      while (i > 0 && sep(buf[i - 1])) i--;
      while (i > 0 && !sep(buf[i - 1])) i--;
      return i;
    };
    const wordEnd = () => {
      let i = cur;
      while (i < buf.length && !isWordChar(buf[i])) i++;
      while (i < buf.length && isWordChar(buf[i])) i++;
      return i;
    };

    const histMove = (d: -1 | 1) => {
      const next = hi + d;
      if (next < 0 || next > hist.length) return;
      if (hi === hist.length) draft = buf.slice();
      hi = next;
      setBuf(hi === hist.length ? draft : hist[hi]);
    };

    // ---------------------------------------------------------- Tab 补全
    const listCandidates = (cands: string[]) => {
      // bash 只列出不同的那部分：从公共前缀最后一个空格之后开始
      const p = commonPrefix(cands);
      const from = p.lastIndexOf(' ') + 1;
      const all = [...new Set(cands.map((c) => c.slice(from).trimEnd() || c))];
      const items = all.slice(0, 120);
      const colW = Math.max(...items.map((x) => width(x))) + 2;
      const ncols = Math.max(1, Math.floor(term.cols / colW));
      const nrows = Math.ceil(items.length / ncols);
      const lines: string[] = [];
      for (let r = 0; r < nrows; r++) {
        let s = '';
        for (let c = 0; c < ncols; c++) {
          const x = items[c * nrows + r];
          if (x === undefined) continue;
          s += x + ' '.repeat(colW - width(x));
        }
        lines.push(s.trimEnd());
      }
      if (all.length > items.length) lines.push(`${C.dim}…（还有 ${all.length - items.length} 个）${C.reset}`);
      const keep = cur;
      cur = buf.length;
      redraw();
      term.write('\r\n' + lines.join('\r\n') + '\r\n');
      row = 0;
      cur = keep;
      redraw();
      markPrompt();
    };

    const tab = (again: boolean) => {
      const left = buf.slice(0, cur).join('');
      const right = buf.slice(cur);
      const cands = live.current.onComplete(left);
      if (!cands.length) return;
      const put = (s: string) => {
        buf = [...s, ...right];
        cur = [...s].length;
        redraw();
      };
      if (cands.length === 1) {
        const c = cands[0];
        put(/[\s/=]$/.test(c) || right[0] === ' ' ? c : c + ' ');
        return;
      }
      const p = commonPrefix(cands);
      if (p.length > left.length) {
        put(p);
        return;
      }
      if (again) listCandidates(cands);
    };

    // ---------------------------------------------------------- Ctrl+R
    const searchFrom = (from: number) => {
      if (!search) return;
      for (let i = Math.min(from, hist.length - 1); i >= 0; i--) {
        if (hist[i].includes(search.query)) {
          search.at = i;
          search.failed = false;
          return;
        }
      }
      search.failed = true;
    };

    /** 结束搜索，把找到的那条放进输入行。 */
    const acceptSearch = () => {
      if (!search) return;
      const m = searchMatch();
      const saved = search.saved;
      search = null;
      buf = m ? [...m] : saved;
      cur = buf.length;
      hi = hist.length;
    };

    const onSearchKey = (data: string): boolean => {
      if (!search) return false;
      if (data === '\x12') {
        searchFrom(search.at - 1);
      } else if (data === '\x7f' || data === '\b') {
        search.query = [...search.query].slice(0, -1).join('');
        search.at = hist.length;
        searchFrom(hist.length - 1);
        if (!search.query) search.failed = false;
      } else if (data === '\x07') {
        // Ctrl+G：放弃，恢复原来的输入
        buf = search.saved;
        cur = buf.length;
        search = null;
      } else if (data === '\x1b') {
        acceptSearch();
      } else if (data === '\r') {
        acceptSearch();
        submit();
        return true;
      } else if (data === '\x03') {
        interrupt();
        return true;
      } else if (!data.startsWith('\x1b') && !/[\x00-\x1f]/.test(data)) {
        search.query += data;
        searchFrom(search.at >= 0 && search.at < hist.length ? search.at : hist.length - 1);
      } else {
        // 其他控制键：接受搜索结果，再按普通方式处理这个键
        acceptSearch();
        redraw();
        return false;
      }
      redraw();
      return true;
    };

    // ---------------------------------------------------------- 按键分发
    const onKey = (data: string) => {
      const prev = lastKey;
      lastKey = data;
      if (onSearchKey(data)) return;

      if (data === '\r') return submit();
      if (data === '\t') return tab(prev === '\t');
      if (data === '\x03') return interrupt();
      if (data === '\x12') {
        search = { query: '', at: hist.length, failed: false, saved: buf.slice() };
        return redraw();
      }
      if (data === '\x7f' || data === '\b') {
        if (cur === 0) return;
        buf.splice(cur - 1, 1);
        cur--;
        return redraw();
      }
      if (data === '\x1b[3~') {
        if (cur >= buf.length) return;
        buf.splice(cur, 1);
        return redraw();
      }
      if (data === '\x04') {
        // Ctrl+D：空行时等于 exit，否则删掉光标下的字
        if (!buf.length) {
          setBuf('exit');
          return submit();
        }
        if (cur < buf.length) {
          buf.splice(cur, 1);
          redraw();
        }
        return;
      }
      if (is('left', data)) {
        if (cur > 0) cur--;
        return redraw();
      }
      if (is('right', data)) {
        if (cur < buf.length) cur++;
        return redraw();
      }
      if (is('home', data)) {
        cur = 0;
        return redraw();
      }
      if (is('end', data)) {
        cur = buf.length;
        return redraw();
      }
      if (is('wordLeft', data)) {
        cur = wordStart(false);
        return redraw();
      }
      if (is('wordRight', data)) {
        cur = wordEnd();
        return redraw();
      }
      if (is('up', data)) return histMove(-1);
      if (is('down', data)) return histMove(1);
      if (data === '\x17') return kill(wordStart(true), cur, 'before', prev);
      if (data === '\x1b\x7f' || data === '\x1b\b') return kill(wordStart(false), cur, 'before', prev);
      if (data === '\x1bd') return kill(cur, wordEnd(), 'after', prev);
      if (data === '\x15') return kill(0, cur, 'before', prev);
      if (data === '\x0b') return kill(cur, buf.length, 'after', prev);
      if (data === '\x19') return killed ? insert(killed) : undefined;
      if (data === '\x14') {
        // Ctrl+T：交换光标前后两个字
        if (cur === 0 || buf.length < 2) return;
        const i = cur === buf.length ? cur - 1 : cur;
        [buf[i - 1], buf[i]] = [buf[i], buf[i - 1]];
        cur = Math.min(i + 1, buf.length);
        return redraw();
      }
      if (data === '\x0c') {
        term.write('\x1b[H\x1b[2J');
        row = 0;
        redraw();
        return markPrompt();
      }
      if (data.startsWith('\x1b')) return; // 其他功能键忽略
      const clean = data.replace(/[\x00-\x1f]/g, '');
      if (clean) insert(clean);
    };

    const onData = (data: string) => {
      if (term.options.disableStdin) return;
      if (busyUntil.current !== null) {
        if (data === '\x03') {
          term.write(`${C.dim}^C${C.reset}\r\n${C.narr}（命令已经发到服务器上了，Ctrl+C 拦不住，只能等它跑完。）${C.reset}\r\n`);
          typeahead = [];
          return;
        }
        // 先记下来，跑完再回放，和真终端的 typeahead 一样
        typeahead.push(data);
        return;
      }
      // 粘贴多行：逐行执行；中途遇到耗时命令，剩下的排队
      if (data.length > 1 && /[\r\n]/.test(data)) {
        const parts = data.replace(/\r\n/g, '\n').replace(/\r/g, '\n').split('\n');
        parts.forEach((p, i) => {
          const last = i === parts.length - 1;
          if (busyUntil.current !== null || term.options.disableStdin) {
            typeahead.push(last ? p : p + '\r');
            return;
          }
          if (p) insert(p.replace(/[\x00-\x1f]/g, ''));
          if (!last) submit();
        });
        lastKey = '';
        return;
      }
      onKey(data);
    };
    const sub = term.onData(onData);

    unlock.current = () => {
      busyUntil.current = null;
      freshPrompt();
      const queued = typeahead;
      typeahead = [];
      for (const d of queued) onData(d);
    };

    apiRef.current = {
      run(cmd: string) {
        if (busyUntil.current !== null || term.options.disableStdin) return;
        search = null;
        setBuf(cmd);
        submit();
        term.focus();
      },
    };

    term.write(colorize(intro.trimEnd()) + '\r\n\r\n');
    freshPrompt();
    term.focus();

    return () => {
      sub.dispose();
      resizeSub.dispose();
      marker?.dispose();
      ro.disconnect();
      term.dispose();
      apiRef.current = null;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // 命令耗时结束：解锁并显示提示符
  useEffect(() => {
    if (busyUntil.current !== null && minute >= busyUntil.current) unlock.current();
  }, [minute]);

  return <div class="xterm-host" ref={host} onClick={() => termRef.current?.focus()} />;
}
