#!/usr/bin/env python3
"""新建一个关卡目录：取下一个编号，生成能通过 `3am check` 的骨架，并给骨架里的每个结局各录一条录像。

用法（在仓库里的任意目录；<skill> 是这个 skill 所在的目录，在仓库里是 skills/write-3am-level）：
  python3 <skill>/scripts/new_level.py --slug cache-avalanche \\
      --title "02:11 缓存雪崩" --domain cache --difficulty 3 --clock 02:11

骨架里的事故是一个占位：demo-api 坏了，`todo-fix` 修好它。所有 TODO 都要换成真的内容。
best.txt 故意以 `expect: TODO` 开头，换成真正的最优解之前 replay 不会通过。
"""

import argparse
import re
import sys
from pathlib import Path

DOMAINS = ["database", "cache", "queue", "container", "network", "system", "release", "security", "other"]

TEMPLATE = """# yaml-language-server: $schema=../../schema/scenario.schema.json
#
# {title}
#
# TODO 隐藏根因：谁、什么时候、做了什么，为什么今晚爆发，为什么不会自己好。
#
# TODO 正确姿势：止血 → 定位根因 → 修复 → 防止明晚复发。
# TODO 主要的坑：每个陷阱为什么是直觉、为什么不对、数值上怎么变坏。

schema_version: 1
id: {slug}
title: "{title}"
summary: TODO 一句话症状，不要透露根因。
authors: [TODO]
difficulty: {difficulty}
domain: {domain}
tags: [TODO]

teaser:
  date: TODO 月日 星期几
  notifications:
    - {{ app: 告警中心, time: "{alert_time}", title: "[P0] demo-api", text: TODO 第一条告警 }}
    - {{ app: 电话, time: "{clock}", title: 王总, text: 未接来电（2） }}

clock:
  start: "{clock}"
  already_elapsed: {elapsed}
  max_minutes: 240
  seconds_per_minute: 3

rank: {{ prefix: P, start: 7, min: 3, max: 10 }}

intro: |
  [P0] demo-api  错误率 {{{{fixed(error_rate * 100, 1)}}}}%  已持续 {elapsed} 分钟

  TODO 被叫醒的一两句话。
  你是本周的值班工程师。你摸黑打开电脑，连上了跳板机。

  提示：输入 help 看看你记得哪些命令，cat runbook.md 看值班手册，Tab 自动补全。
  修好之后记得执行 incident resolve 宣布恢复。

chat:
  group: "【P0】TODO 故障应急群"
  me: 值班工程师（你）
  people:
    boss:   {{ name: 王总, title: CTO }}
    cs:     {{ name: Lily, title: 客服主管 }}
    intern: {{ name: 小李, title: 实习生 }}

# ---------------------------------------------------------------- 状态

state:
  boss_patience: {{ init: 100, min: 0, max: 100 }}
  cs_anger:      {{ init: 40, min: 0, max: 100 }}
  boss_calls:    {{ init: 0 }}
  loss:          {{ init: 20000, doc: 你醒来之前已经损失了这么多 }}

flags:
  broken: true   # TODO 换成真正的事故状态

derived:
  error_rate: "broken ? clamp(0.6 + noise(0.05), 0, 1) : 0.002"

# ---------------------------------------------------------------- 演化规则（每分钟）

rules:
  - id: bleeding
    do:
      - add:
          loss: error_rate * 3000
          boss_patience: -error_rate * 0.6
          cs_anger: error_rate * 2 - 0.8
      - when: minute > 20 && since('status_update') > 25 && error_rate > 0.05
        add: {{ boss_patience: -0.8 }}

# ---------------------------------------------------------------- 群聊 & 告警

events:
  - at: 0
    alert: {{ level: p0, text: "[demo-api] 错误率 {{{{fixed(error_rate * 100, 0)}}}}%" }}
  - at: 0
    chat: {{ from: cs, text: "@值班 TODO 客服报的第一个症状" }}
  - at: 3
    chat: {{ from: boss, text: "@值班 什么情况？多久能好？" }}

monitor:
  - {{ id: errors, label: 接口错误率, value: error_rate * 100, unit: "%", max: 100, warn: 1, crit: 10, decimals: 1 }}
  - {{ id: boss, label: 老板耐心, value: boss_patience, unit: "%", kind: meter, max: 100, warn: 50, crit: 25, low_is_bad: true }}
  - {{ id: anger, label: 客服群怒气, value: cs_anger, unit: "%", kind: meter, max: 100, warn: 60, crit: 85 }}
  - {{ id: loss, label: 公司损失, value: loss, unit: "¥", kind: counter }}

# ---------------------------------------------------------------- 终端

contexts:
  jump:
    prompt: "oncall@jump-01:~$ "

commands:
  # ======================================================== 任意位置
  - name: incident resolve
    context: "*"
    help: 宣布事故恢复（会立刻结算）
    tag: declare
    output: 你在群里发了一条消息：【已恢复】TODO 服务已恢复正常，复盘稍后同步。
    do: [{{ finish: true }}]

  - name: incident update {{msg...}}
    context: "*"
    help: 在群里同步进展，安抚一下老板和客服
    args: {{ msg: {{}} }}
    output: "（消息已发送）"
    do:
      - tag: status_update
      - chat: {{ from: me, text: "{{{{msg}}}}" }}
      - add: {{ boss_patience: 4, cs_anger: -5 }}

  - name: airplane-mode
    aliases: [飞行模式]
    context: "*"
    hidden: true
    tag: airplane
    output: 你打开了飞行模式，把手机扣在床头，翻身睡了过去。世界清静了。
    do:
      - skip: 163
      - after: 163
        do: [{{ finish: airplane }}]

  # ======================================================== 跳板机
  - name: ls
    aliases: [ls ~]
    output: runbook.md
  - name: ls -l
    aliases: [ll, ls -lh]
    output: |
      total 4
      -rw-r--r-- 1 oncall oncall 2048 TODO runbook.md
  - name: ls -la
    aliases: [ls -al, ls -a, la]
    output: |
      total 20
      drwxr-x--- 2 oncall oncall 4096 TODO .
      drwxr-xr-x 5 root   root   4096 TODO ..
      -rw------- 1 oncall oncall 5120 TODO .bash_history
      -rw-r--r-- 1 oncall oncall  220 TODO .bash_logout
      -rw-r--r-- 1 oncall oncall 3771 TODO .bashrc
      -rw-r--r-- 1 oncall oncall 2048 TODO runbook.md

  - name: cat runbook.md
    output: |
      # 值班手册
      TODO：机器列表、常用命令、升级联系人。不要写出这次事故的解法。

  - name: todo-fix
    help: TODO 占位的修复命令，换成真正的修复操作
    tag: fix
    clue: cause
    output: （TODO 修复的输出）
    do: [{{ set: {{ broken: false }} }}]

# ---------------------------------------------------------------- 线索

clues:
  cause:
    title: TODO 线索标题
    detail: TODO 玩家从这条输出里能推断出什么。

# ---------------------------------------------------------------- 结算

finish:
  - {{ when: "boss_patience <= 0 && !did('airplane')", ending: taken_over }}

endings:
  - id: airplane
    when: did('airplane')
    title: 飞行模式·睡神
    badge: "😴"
    rank: -3
    comment: |
      你睡得很香。早上醒来，手机里有 {{{{boss_calls + 17}}}} 个未接来电，你已经被移出了值班群。

  - id: taken_over
    when: boss_patience <= 0
    title: 王总亲自下场
    badge: "📞"
    rank: -3
    comment: |
      王总的耐心耗尽了，他把别人叫了起来。TODO

  - id: fake_resolve
    when: did('declare') && error_rate > 0.05
    title: 薛定谔的恢复
    badge: "🐱"
    rank: -2
    comment: |
      你宣布「已恢复」的时候，错误率是 {{{{fixed(error_rate * 100, 1)}}}}%。TODO

  - id: dawn
    when: "!did('declare')"
    title: 天亮了
    badge: "🌅"
    rank: -2
    comment: |
      窗外天亮了，事故还没结束。TODO

  # 最后一个结局不能有 when：它是兜底。骨架里只有修好了才会走到这里。
  # 写真正的结局时，给最好结局加上条件（止血 + 根因 + 防复发），
  # 再在最后加一个没有 when 的兜底结局（比如「活下来了」），并给它也录一条录像。
  - id: best
    title: TODO 让人想截图的称号
    badge: "🏆"
    rank: 1
    comment: |
      TODO 引用这一局的真实数字：损失 ¥{{{{money(loss)}}}}。

report:
  loss: loss
  stats:
    - {{ label: 老板未接来电, value: "{{{{boss_calls}}}} 个" }}
    - {{ label: 客服群怒气, value: "{{{{round(cs_anger)}}}}%" }}

fallback:
  - "{{{{cmd}}}}: command not found（手在抖。深呼吸。）"
  - "bash: {{{{cmd}}}}: 未找到命令。凌晨三点的你，和白天的你不是同一个人。"
"""

RECORDINGS = {
    "airplane": "# 直接睡觉\n# expect: airplane\nairplane-mode\n",
    "fake_resolve": "# 什么都没做就宣布恢复\n# expect: fake_resolve\nincident resolve\n",
    # 光等的话老板会先失去耐心（taken_over），所以每 20 分钟在群里同步一次进展
    "dawn": "# 只在群里同步进展，不修，一直等到超时\n# expect: dawn\n"
    + "".join(f"incident update 还在排查，第 {i + 1} 次同步\n@wait 20\n" for i in range(12)),
    # 光等、不在群里同步，老板的耐心会先耗尽
    "taken_over": "# 什么都不做，也不在群里说话\n# expect: taken_over\n@wait 240\n",
    # 故意写错 expect：换成真正的最优解、把这一行改成 best 之前，replay 不会通过
    "best": "# TODO 换成真正的最优解，然后把下一行改成 expect: best\n# expect: TODO\ncat runbook.md\ntodo-fix\nincident resolve\n",
}


def find_root(start: Path) -> "Path | None":
    """从 start 往上找同时有 scenarios/ 和 crates/engine-cli/ 的目录。"""
    for d in [start, *start.parents]:
        if (d / "scenarios").is_dir() and (d / "crates" / "engine-cli").is_dir():
            return d
    return None


def main() -> int:
    ap = argparse.ArgumentParser(description="新建一个关卡目录")
    ap.add_argument("--slug", required=True, help="英文短名，同时作为关卡 id，例如 cache-avalanche")
    ap.add_argument("--title", required=True, help='标题，例如 "02:11 缓存雪崩"')
    ap.add_argument("--domain", required=True, choices=DOMAINS)
    ap.add_argument("--difficulty", type=int, required=True, choices=range(1, 6))
    ap.add_argument("--clock", required=True, help="玩家醒来的时间，例如 02:11")
    ap.add_argument("--elapsed", type=int, default=12, help="醒来之前事故已经持续了几分钟")
    ap.add_argument("--first-alert", help="第一条告警的时间 HH:MM（默认是醒来时间减去 --elapsed）")
    ap.add_argument("--root", help="仓库根目录（默认从当前目录往上找）")
    a = ap.parse_args()

    if not re.fullmatch(r"[a-z0-9]+(-[a-z0-9]+)*", a.slug):
        sys.exit("slug 只能用小写字母、数字和连字符")
    if not re.fullmatch(r"\d{2}:\d{2}", a.clock):
        sys.exit("clock 要写成 HH:MM")

    root = Path(a.root) if a.root else find_root(Path.cwd())
    if root is None:
        sys.exit("找不到 3am-in-prod 仓库（需要同时有 scenarios/ 和 crates/engine-cli/）。\n"
                 "先 git clone https://github.com/unreadcode/3am-in-prod.git，在仓库里运行，或用 --root 指定")
    scenarios = root / "scenarios"
    if not scenarios.is_dir():
        sys.exit(f"找不到 {scenarios}")
    existing = [p.name for p in scenarios.iterdir() if p.is_dir()]
    if any(n.split("-", 1)[-1] == a.slug for n in existing):
        sys.exit(f"已经有一个叫 {a.slug} 的关卡了")
    nums = [int(n[:3]) for n in existing if re.match(r"\d{3}-", n)]
    target = scenarios / f"{max(nums, default=0) + 1:03d}-{a.slug}"

    if a.first_alert:
        if not re.fullmatch(r"\d{2}:\d{2}", a.first_alert):
            sys.exit("first-alert 要写成 HH:MM")
        alert_time = a.first_alert
    else:
        h, m = map(int, a.clock.split(":"))
        t = h * 60 + m - a.elapsed
        alert_time = f"{t // 60 % 24:02d}:{t % 60:02d}"

    (target / "solutions").mkdir(parents=True)
    (target / "scenario.yaml").write_text(
        TEMPLATE.format(
            slug=a.slug,
            title=a.title,
            domain=a.domain,
            difficulty=a.difficulty,
            clock=a.clock,
            elapsed=a.elapsed,
            alert_time=alert_time,
        ),
        encoding="utf-8",
    )
    for name, body in RECORDINGS.items():
        (target / "solutions" / f"{name}.txt").write_text(body, encoding="utf-8")

    print(f"已创建 {target}/")
    print("下一步：")
    rel = target.relative_to(root)
    print(f"  cd {root}")
    print(f"  cargo build -q -p engine-cli && ./target/debug/3am check {rel}/scenario.yaml")
    print(f"  ./target/debug/3am replay {rel}/scenario.yaml {rel}/solutions/*.txt")
    print("best.txt 在你换成真正的最优解之前会 replay 失败，这是故意的。")
    print(f"写完以后 grep -rn TODO {rel} 应该什么都找不到。")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
