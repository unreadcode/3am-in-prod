---
name: write-3am-level
description: Design, write, verify and review a new incident level for 凌晨三点 (3AM Incident, github.com/unreadcode/3am-in-prod), an open-source on-call incident simulation game — a scenarios/NNN-name/scenario.yaml plus solutions/*.txt recordings. Use when someone asks to write, add, make or draft a 凌晨三点 / 3am-in-prod 关卡, level or scenario, turn a real incident or postmortem into a level for it, or review or fix an existing level's realism, balance or endings.
---

# 写一个关卡

一个关卡 = `scenarios/<三位编号>-<英文短名>/scenario.yaml` + `solutions/*.txt`。引擎不懂任何技术，机器、命令输出、人物、数值和结局全在 YAML 里。玩家是有经验的运维和后端，**真实感是第一位的**。

格式的权威说明是仓库里的 `docs/scenario-guide.md`。这个 skill 讲的是流程、经验和坑。下文的路径，`docs/`、`scenarios/` 这些是相对仓库根目录；`references/`、`scripts/` 是相对这个 skill 所在的目录。

## 流程

按顺序做，每一步做完再往下。

### 0. 找到仓库

在当前目录和它的上级目录里找 `scenarios/` 和 `crates/engine-cli/` 都存在的那一层，那就是仓库根目录，之后的命令都在那里执行。找不到就先克隆：

```bash
git clone https://github.com/unreadcode/3am-in-prod.git && cd 3am-in-prod
```

需要 Rust 工具链（版本见 `rust-toolchain.toml`）来编译命令行工具 `3am`。

### 1. 先读，别急着写

- 通读 `docs/scenario-guide.md`。
- 读 `scenarios/001-mysql-cpu-98/scenario.yaml` 的头部注释和整体结构。
- 再挑一个领域相近的现有关卡（`ls scenarios/`）看命令输出写得多细，以及它的 `solutions/`。
- 读 [references/gotchas.md](references/gotchas.md)：引擎的坑，都是踩过的。

### 2. 和用户对齐设计

按 [references/design.md](references/design.md) 填一张设计单：事故背景、隐藏根因、线索分布、至少 3 个数值陷阱、结局表、人物。**把设计单直接发给用户看，确认后再往下走。** 设计单不用单独存成文件，第 4 步会把它浓缩进 YAML 的头部注释。 用户给的是真实事故或复盘文档时，去掉公司名、内部系统名和人名。

用户只说「随便来一个」时，先看 `web/src/levels.ts` 里的 `WANTED`（选关页上征集中的题目），挑一个还没人写的。

### 3. 建目录

用这个 skill 自带的脚本，在仓库根目录执行（`<skill>` 换成这个 skill 所在的目录，在仓库里就是 `skills/write-3am-level`）：

```bash
python3 <skill>/scripts/new_level.py --slug cache-avalanche \
  --title "02:11 缓存雪崩" --domain cache --difficulty 3 --clock 02:11
```

它会自己往上找仓库根目录，取下一个编号，生成一个**已经能通过 `check` 的骨架**，骨架里每个结局各有一条录像。事故开始的时间和第一条告警的时间不一样时，加 `--first-alert HH:MM`。

所有 `TODO` 都要换掉。骨架里的 `best.txt` 故意写成 `expect: TODO`，在你换成真正的最优解之前，`replay` 不会通过。

### 4. 写 YAML

按这个顺序写，每写完一块就跑一次 `check`：

1. 头部注释：根因、正确解法、每个陷阱为什么错。给审稿人看。
2. `state` / `flags` / `derived` / `rules`：先把事故的**数值模型**写对。症状要从数值里算出来，不是写死的。
3. `monitor`、`events`、`intro`、`teaser`：玩家醒来时看到的东西。
4. `contexts` 和 `commands`：先写玩家最先会敲的排查命令，再写修复命令，再写陷阱命令。
5. `clues`、`finish`、`endings`、`report`、`fallback`。

### 5. 录像

每个结局至少一条 `solutions/<结局id>.txt`，最好的结局在 review 和 oncall（`# mode: oncall`）两种模式下各一条。录像要用玩家真的会敲的写法，不要专门为了凑匹配去写。

### 6. 验证

```bash
cargo build -q -p engine-cli
./target/debug/3am check  scenarios/<dir>/scenario.yaml
./target/debug/3am replay scenarios/<dir>/scenario.yaml scenarios/<dir>/solutions/*.txt
```

然后**真的去玩**：把一串命令通过管道喂给 `./target/debug/3am play scenarios/<dir>/scenario.yaml --mode review`，用 `:state` 看数值怎么变，`:wait N`（或者和录像一样写 `@wait N`）空等 N 分钟。要看一条录像的全过程，用 `replay -v`。至少试一遍：

- 一个有经验的人前 10 分钟会敲的命令（`ls`、`ps`、`top`、`df -h`、`free -m`、`kubectl get pods -A`、`journalctl -u x`、`tail -f` 日志、`systemctl status`、对应中间件的客户端……），都要有真实的输出，不能落到 fallback。
- 每个陷阱：数值是不是真的变坏了，换个顺序做还合不合理。
- 表格列有没有对齐，时间戳、主机名、PID、版本号前后是否一致。

### 7. 自查

按 [references/review-checklist.md](references/review-checklist.md) 逐条过一遍，发现问题就改，改完重跑第 6 步。最后 `grep -rn TODO scenarios/<dir>` 应该什么都找不到。

注意：`check` 通过只说明格式和表达式没问题，不说明结局都能到达。只有每个结局都有一条 `replay` 通过的录像，才能证明它到得了。

### 8. 收尾

- 关卡目录以外的文件默认不动。如果某条命令必须改引擎才能做，先在 YAML 里绕过去，在汇报里说明限制。
- 如果用户要提 PR：在 `README.md` 的「关卡」一节加这一关的简介和部分结局表，并从 `web/src/levels.ts` 的 `WANTED` 里删掉对应的征集题目。
- 汇报：关卡 id、标题、领域、难度，一段话讲根因和正解，结局表（id、称号、职级变化），`replay` 结果，以及遇到的引擎限制。

## 写作风格

- 玩家看到的一切都用简体中文，**真实的命令输出除外**：它必须和真实工具一模一样，包括格式、报错、版本号和对齐。
- 群聊要像真的群：短句、错别字可以有、表情少量、有人甩锅有人帮忙。老板只关心「多久能好」。
- 旁白（全角括号 `（…）`）克制，一句话，可以带点黑色幽默，但不能替玩家下结论。
- 结局称号要让人想截图，评语要具体：引用玩家这一局的真实数字。
