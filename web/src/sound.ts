// 用 WebAudio 现场合成，不引入音频文件。

let ctx: AudioContext | null = null;
let enabled = false;

export function setSound(on: boolean) {
  enabled = on;
  if (on && !ctx) ctx = new AudioContext();
  if (on) void ctx?.resume();
}

function beep(freq: number, start: number, dur: number, type: OscillatorType = 'square', gain = 0.06) {
  if (!ctx) return;
  const o = ctx.createOscillator();
  const g = ctx.createGain();
  o.type = type;
  o.frequency.value = freq;
  g.gain.setValueAtTime(0, ctx.currentTime + start);
  g.gain.linearRampToValueAtTime(gain, ctx.currentTime + start + 0.01);
  g.gain.exponentialRampToValueAtTime(0.0001, ctx.currentTime + start + dur);
  o.connect(g).connect(ctx.destination);
  o.start(ctx.currentTime + start);
  o.stop(ctx.currentTime + start + dur + 0.02);
}

/** P0 告警：寻呼机式的三连响。 */
export function alarm() {
  if (!enabled) return;
  for (let i = 0; i < 3; i++) beep(1760, i * 0.18, 0.12);
}

/** 群消息：轻一点的「叮」。 */
export function ding() {
  if (!enabled) return;
  beep(1318, 0, 0.18, 'sine', 0.05);
  beep(1975, 0.06, 0.22, 'sine', 0.035);
}

/** 恢复：上行两音。 */
export function resolved() {
  if (!enabled) return;
  beep(660, 0, 0.15, 'triangle', 0.06);
  beep(990, 0.14, 0.25, 'triangle', 0.06);
}
