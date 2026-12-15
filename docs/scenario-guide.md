# 关卡编写指南

一个关卡就是一个文件：`scenarios/<编号>-<名字>/scenario.yaml`。引擎不知道 MySQL、Redis 或 Kubernetes 是什么，所有机器、命令、输出、人物和结局都写在 YAML 里。

建议先通读第一关 [`scenarios/001-mysql-cpu-98/scenario.yaml`](../scenarios/001-mysql-cpu-98/scenario.yaml)，它用到了下面所有的功能，文件开头的注释写了完整的根因和陷阱设计。

## 工作流

```bash
# 在终端里直接玩（:state 看所有变量，:panels 看监控，:report 看当前报告）
cargo run -p engine-cli -- play scenarios/你的关卡/scenario.yaml
cargo run -p engine-cli -- play scenarios/你的关卡/scenario.yaml --mode oncall

# 校验：语法、引用、表达式、空跑到超时有没有运行时错误
cargo run -p engine-cli -- check scenarios/你的关卡/scenario.yaml

# 回放通关录像，断言结局（-v 打印全过程）
cargo run -p engine-cli -- replay scenarios/你的关卡/scenario.yaml scenarios/你的关卡/solutions/*.txt
```

在文件第一行加上下面这句，VS Code（装了 Red Hat 的 YAML 插件）就会有字段补全、悬停说明和实时校验：

```yaml
# yaml-language-server: $schema=../../schema/scenario.schema.json
```

## 设计原则

1. **根因要藏起来，线索要散开。** 玩家只能看到症状（告警、监控、群消息）。根因要靠几条命令的输出拼起来，每条命令只给一部分。
2. **至少设计 3 个「直觉正确但会出事」的操作。** 这是这个游戏好玩的地方。设计它们时问自己：真实事故里，大家第一反应会做什么？为什么那样做不对？
3. **用数值去模拟，不要写死剧情。** 「重启后 5 分钟复发」不应该是一条 `after: 5` 的剧情，而应该是因为重试任务还在，慢查询又堆了起来。这样玩家换一种顺序操作，结果依然合理。
4. **至少 4 个结局，每个都有称号。** 称号要让人想截图。
5. **真实。** 命令输出的格式、报错信息、版本号，尽量和真实世界一致。玩家里有很多老运维，他们会看出来的。

## 文件结构总览

```yaml
schema_version: 1
id: redis-oom                 # 全局唯一
title: "02:40 Redis 内存告警"
summary: 一句话简介，显示在开始页
authors: [你的 GitHub ID]
difficulty: 2                 # 1 入门 2 简单 3 中等 4 困难 5 地狱
domain: cache                 # 选关页按它分类，见下表
tags: [Redis, 内存]            # 用到的技术，显示在关卡卡片上

teaser: {}                    # 开始页手机锁屏上的通知（可选）

clock:
  start: "02:40"              # 玩家醒来的时间
  already_elapsed: 8          # 醒来之前事故已经持续了几分钟（算进报告的持续时间）
  max_minutes: 240            # 超过就强制结算
  seconds_per_minute: 3       # 值班模式默认流速

rank: { prefix: P, start: 7, min: 3, max: 10 }

intro: |                      # 开局打印在终端里，支持模板
chat: { group, me, people }   # 群聊和人物
state: {}                     # 数值变量
flags: {}                     # 布尔变量
derived: {}                   # 派生量（每分钟重新计算，只读）
rules: []                     # 每分钟执行的演化规则
events: []                    # 群消息和告警
monitor: []                   # 监控面板
contexts: {}                  # 终端所在的位置（哪台机器、哪个客户端）
commands: []                  # 命令
clues: {}                     # 线索
finish: []                    # 提前结束的条件
endings: []                   # 结局（按顺序匹配）
report: { loss, stats }       # 结算卡上的数字
fallback: []                  # 不认识的命令随机回复
```

## 领域和难度

玩家在选关页上可以按领域和难度挑关卡，不需要按顺序通关。

| `domain` | 显示为 |
|---|---|
| `database` | 数据库 |
| `cache` | 缓存 |
| `queue` | 消息队列 |
| `container` | 容器与编排 |
| `network` | 网络与 DNS |
| `system` | 系统与磁盘 |
| `release` | 发布与配置 |
| `security` | 证书与安全 |
| `other` | 其他 |

难度怎么定：

- **1 入门**：根因一两条命令就能看到，陷阱少
- **2 简单**：需要把两三条线索串起来，有一两个明显的陷阱（第一关）
- **3 中等**：线索分散在多台机器上，直觉操作大多会出事
- **4 困难**：有误导性的线索，修复需要注意顺序和时机
- **5 地狱**：多个问题叠加，或者需要非常冷门的知识

## 锁屏

开始页左边是一部手机的锁屏，上面的通知就是玩家「被叫醒」时看到的东西。按时间先后写，最多 4 条，最后一条显示在最上面：

```yaml
teaser:
  date: 3月17日 星期二
  notifications:
    - { app: 告警中心, time: "03:05", title: "[P0] prod-mysql-01", text: CPU 98%，已持续 12 分钟 }
    - { app: 【P0】订单服务故障应急群, time: "03:14", title: Lily, text: "@值班 下单页面一直转圈圈" }
    - { app: 电话, time: "03:16", title: 王总, text: 未接来电（3） }
```

不写 `teaser` 时，锁屏上只有一条以关卡标题为内容的通知。

## 群聊和人物

```yaml
chat:
  group: "【P0】订单服务故障应急群"
  me: 值班工程师（你）
  me_avatar: assets/me.png            # 可选
  people:
    boss: { name: 王总, title: CTO, avatar: https://example.com/avatars/boss.png }
    dba:  { name: 老张, title: DBA, avatar: assets/dba.webp }
    pm:   { name: Kevin, title: 产品经理 }   # 不写 avatar：显示文字头像「K」
```

`avatar` 有四种写法：

| 写法 | 效果 |
|---|---|
| 不写 | 像钉钉、飞书一样用名字生成文字头像：中文名取后两个字，英文名取首字母，颜色按 id 固定 |
| `https://...` | 外链图片。加载失败时自动退回文字头像 |
| `assets/xxx.png` | 关卡目录 `assets/` 里的图片，构建时会一起发布。支持 png、jpg、jpeg、gif、webp、svg、avif |
| 一两个字或一个 emoji | 直接显示 |

外链图片请确认有使用授权，并且尽量用稳定的地址。更推荐放进 `assets/`，这样关卡不会因为外链失效而变样。不要用真人照片。`check` 会检查 `assets/` 里的文件是否存在。

## 状态

```yaml
state:
  report_queries: { init: 36, min: 0, doc: 正在跑的慢查询条数 }
  api_instances:  { init: 4, min: 0, max: 50 }
flags:
  job_running: true
derived:
  rq: round(report_queries)
  db_load: "4 + report_queries * 2.4 + app_conns * 0.05"
  db_cpu: "clamp(db_load + noise(1.2), 1, 99.7)"
```

- `state` 是数字，`min`/`max` 会在每次修改后自动钳制。
- `flags` 是布尔值。
- `derived` 每分钟、每条命令执行后都会按顺序重新计算，只能引用写在它前面的派生量。

内置变量：`minute`（开局后第几分钟，从 0 开始）、`clock`（`"03:17"`）、`hour`（带小数的小时，如 3.28）、`mode`（`"oncall"` 或 `"review"`）。

## 表达式

```
+ - * / %   == != < <= > >=   && || !   a ? b : c   "字符串"  'also string'
```

纯函数：`min max clamp abs floor ceil round pow sqrt fixed(x, 位数) pad(s, 宽度) padr zpad(n, 位数) money int range(a, b) len contains lower upper str commas hhmm mb`

`mb("16gb")` 把容量换算成 MB：支持 b、kb、mb、gb（大小写都行），纯数字按字节算，和 Redis 一致；解析不了返回 -1。

和游戏状态有关的函数：

| 函数 | 说明 |
|---|---|
| `did('tag')` | 玩家是否做过带这个 tag 的事 |
| `count('tag')` | 做过几次 |
| `since('tag')` | 距离最近一次过去了几分钟（没做过时是一个很大的数） |
| `found('clue')` | 是否已经发现某条线索 |
| `noise(幅度)` `rand(a, b)` `rand_int(a, b)` `chance(p)` | 随机数。同一个种子结果完全一样 |

`pad`（右对齐）和 `padr`（左对齐）按终端显示宽度用空格补齐，中文算两格，用来画表格。时间里的秒和分要补零，用 `zpad`：`{{clock}}:{{zpad(minute * 7 % 60, 2)}}` → `03:17:09`。

## 模板

所有 `output`、`text`、`comment` 都是模板：

```
{{expr}}                         插入表达式的值
{{#if expr}} ... {{else}} ... {{/if}}
{{#each id in range(qid_lo, qid_lo + rq)}} KILL {{id}}; {{/each}}
{{! 注释 }}
```

单独占一行的 `{{#if}}`、`{{else}}`、`{{/if}}`、`{{#each}}` 不会留下空行。

注释的叹号后面要跟空格：`{{! 注释 }}` 是注释，`{{!done ? 'a' : 'b'}}` 是取反表达式。

## 演化规则

```yaml
rules:
  - id: report-job-retry
    every: 5                       # 每 5 分钟（可选）
    when: job_running              # 条件（可选）
    do:
      - add: { report_queries: 9 }
        tag: job_retry
      - when: job_attempts >= 10   # 每一项可以有自己的条件
        set: { job_running: false }
```

每分钟的执行顺序：时间 +1 → 到期的延时效果 → 规则（按书写顺序）→ 重算派生量 → 事件 → 结束判定。

### 效果

一项里可以写多个键，执行顺序固定为 `set → add → tag → clue → chat → alert → after → skip → finish`。如果需要「先 add 再 set」，就拆成两项。

| 键 | 说明 |
|---|---|
| `set: { x: 表达式 }` | 赋值。同一个 set 里的多个赋值用的都是赋值前的值 |
| `add: { x: 表达式 }` | 加减 |
| `tag: 名字` | 打一个标记，给 `did/count/since` 用 |
| `clue: 线索id` | 让玩家发现一条线索 |
| `chat: { from: boss, text: "...", delay: 2 }` | 群消息，`delay` 分钟后出现。`from` 可以是 people 里的 id、`me` 或 `system` |
| `alert: { level: p0, text: "..." }` | 顶部告警，level 可选 `p0 p1 p2 resolved` |
| `after: 5` + `do: [...]` | 5 分钟后执行 |
| `when: 条件` + `do: [...]` | 条件块 |
| `skip: 60` | 快进 60 分钟（比如玩家去睡觉了） |
| `finish: true` / `finish: 结局id` | 立刻结算，`true` 表示按结局列表判定 |

## 事件：群消息与告警

```yaml
events:
  - at: 0
    alert: { level: p0, text: "[prod-mysql-01] CPU {{fixed(db_cpu, 1)}}% 已持续 12 分钟" }
  - id: boss-silence
    when: minute >= 25 && !did('status_update') && error_rate > 0.05
    chat: { from: boss, text: "半个小时了，群里一句进展都没有？" }
  - id: relapse
    when: error_rate > 0.3
    once: false                    # 可以重复触发
    cooldown: 15                   # 至少间隔 15 分钟
    alert: { level: p0, text: "..." }
```

事件默认只触发一次。群消息是游戏压力的主要来源：让老板催、客服报用户数、实习生出馊主意、DBA 晚一点出现给一个关键提示。

## 监控面板

```yaml
monitor:
  - { id: cpu, label: MySQL CPU, value: db_cpu, unit: "%", max: 100, warn: 70, crit: 90, decimals: 1 }
  - { id: boss, label: 老板耐心, value: boss_patience, unit: "%", kind: meter, max: 100, warn: 50, crit: 25, low_is_bad: true }
  - { id: loss, label: 公司损失, value: loss, unit: "¥", kind: counter }
```

`kind` 可选 `chart`（默认，折线图）、`meter`（进度条）、`counter`（大数字）。超过 `warn`/`crit` 会变色，`low_is_bad: true` 表示越低越危险。

## 终端位置

```yaml
contexts:
  jump:
    prompt: "oncall@jump-01:~$ "      # 第一个是起点
  db:
    prompt: "oncall@prod-mysql-01:~$ "
    exit_to: jump                      # exit / logout 回到哪里
    exit_output: "logout\nConnection to prod-mysql-01 closed."
  mysql:
    prompt: "mysql> "
    sql: true                          # 大小写不敏感，自动去掉结尾的 ; 和 \G
    exit_to: jump
```

shell 位置会自动去掉开头的 `sudo `（`sudo -i`、`sudo su` 会被拒绝）。

### 引擎自带的 shell 行为

非 `sql` 的位置是一个模拟的 bash，下面这些不用在关卡里写，引擎统一处理：

| 功能 | 说明 |
|---|---|
| 管道 | `a \| grep -i err \| sort \| uniq -c \| sort -rn \| head`：执行第一段（你写的命令），后面的过滤器作用在它的输出上。支持 `grep`（`-i -v -c -n -w -E -F -e -A -B -C -m`）、`head`、`tail`、`wc`、`sort`（`-r -n -h -u -k -t`）、`uniq`（`-c -d -u`）、`cut`、`awk`（`-F`、`{print $1, $NF}`、`/re/`、`$3 > 100`、`{s+=$2} END {print s}`）、`column -t`、`nl`、`tac`、`less` 等 |
| 串联 | `;`、`&&`、`\|\|` 按退出码执行。输出第一行以 `ERROR`、`(error)`、`Error`、`FATAL` 等开头的命令算失败 |
| 重定向 | `2>&1`、`2>/dev/null` 被忽略；`> file` 吞掉输出 |
| 前后缀 | `time`、`watch -n N`、`nohup`、结尾的 `&` |
| 历史 | `!!`、`!n`、`!-n`、`!前缀`、`!$`、`^旧^新`、`history N` |
| 目录 | `cd`、`pwd`、`cd -`，提示符里的 `~` 会跟着变。能 `cd` 进去的目录：常见系统目录、家目录、关卡命令里出现过的路径的上级目录。在别的目录里写相对路径时，引擎会换成绝对路径再匹配一次 |
| 内置 | `echo`、`export`、`env`、`which`、`type`、`man X`、`X --help`（列出你写了的 X 开头的命令和 help）、`whoami`、`hostname`、`uname`、`id`、`ll`、`clear` |
| 不存在的文件 | `cat`、`tail`、`vim`、`rm` 等对关卡没写的路径，给出真实的报错 |
| 循环 | `while/for/until … done` 整行算一条命令（里面的 `;` 不拆开），用 `for **`、`while **` 匹配，可以在 `contains(input, 'dig')` 里看循环体。关卡没写就回一句「不支持脚本」 |
| 只读诊断命令 | `ps`、`top`、`free`、`df`、`du`、`lsof`、`dmesg`、`ss` 等，关卡没写时回一句中性的「没看出什么异常」，不走 `fallback`。要让它们在某台机器上露出线索，就自己写 |

注意几点：

- **旁白行（`（……）`）不进管道**，过滤完以后附在最后（`wc`、`grep -c` 这类计数除外）。所以旁白不会被 `grep` 掉。
- **通配符 `*`、`**`、`{x}`、`{x...}` 不会吞掉 `|`、`&&`、`;`、`>` 这些操作符。** 以前写成 `kubectl logs **` 的命令，玩家加上 `| grep ERROR` 以后，会先匹配 `kubectl logs x`，再由引擎过滤。SQL 客户端（`sql: true` 的上下文）里不是这样：那里的 `<`、`>`、`|` 是比较运算符，`DELETE FROM t **` 能匹配 `DELETE FROM t WHERE created_at < '…'`。
- **想自己接管整条管道，就在模式里写出 `|`：** `awk ** | **` 会匹配 `awk '{print $1}' access.log | sort | uniq -c | sort -rn | head`，输出完全由你决定。字面的 `|` 之后，通配符可以吞掉后面所有内容。`> file`、`>> file` 同理。
- 关卡命令总是优先于内置命令。想让 `cd /data` 有特别的输出，写一条 `cd /data` 就行。
- 管道后面接 `xargs`、`sed`、`jq` 这类没有模拟的命令时，玩家会看到一句「这里模拟不了」的旁白，命令不会执行。需要的话，像第二关的 `--scan ** | xargs **` 那样自己写。

## 命令

```yaml
commands:
  - name: kill {pid}                   # 匹配模式
    aliases: ["kill -9 {pid}", "kill -s * {pid}"]
    context: worker                    # 在哪个位置可用，"*" 表示任意位置
    help: 结束进程                      # 写了 help 才会出现在 help 列表里
    args: { pid: { type: int } }
    usage: "kill: usage: kill [-s sigspec | -n signum | -sigspec] pid"
    duration: 0                        # 执行要花几分钟（值班模式下终端会被占住）
    requires:                          # 前置条件，不满足就输出 else
      when: "!mysql_down"
      else: "ERROR 2003 (HY000): Can't connect to MySQL server"
    variants:                          # 按顺序匹配第一个满足 when 的分支
      - when: pid == 28714 && job_running
        tag: stop_job
        output: "[1]+  Terminated              /opt/jobs/daily_report.sh"
        do: [{ set: { job_running: false } }]
    output: "-bash: kill: ({{pid}}) - No such process"   # 默认分支
```

模式语法：

| 写法 | 含义 |
|---|---|
| `{x}` | 一个参数，可以带前后缀，比如 `--replicas={n}` |
| `{x...}` | 剩下的所有内容 |
| `*` | 任意一个词 |
| `**` | 任意多个词（包括零个） |
| `daily*` | 词内通配 |

模板里可以用参数名和 `input`（玩家输入的整行）。

参数补全：`args: { id: { type: int, complete: "range(qid_lo, qid_lo + rq)" } }`，Tab 时会列出这些值。

**顶层的 `output`、`do`、`tag`、`clue`、`enter`、`duration` 只属于默认分支**，不会被 variants 继承。这样「报错分支」不会意外地花掉 8 分钟或者把玩家送进 mysql。

`enter: mysql` 表示执行后进入某个位置。

## 线索、结束和结局

```yaml
clues:
  job:
    title: 03:00 的报表定时任务
    detail: report-worker-01 的 crontab 里有一个 03:00 跑的 daily_report.sh，带 --retry 10。

finish:
  - { when: "boss_patience <= 0", ending: taken_over }   # 满足就提前结束

endings:                       # 从上往下第一个 when 成立的就是结局
  - id: restart_hero
    when: did('restart_mysql') && did('declare')
    title: 重启侠
    badge: "🔁"
    rank: -2                   # 职级变化
    good: false
    comment: |
      重启了 {{count('restart_mysql')}} 次 MySQL……
  - id: survivor               # 最后一个可以不写 when，作为兜底
    title: 凌晨的幸存者
    badge: "☕"
    rank: 0
    comment: ...

report:
  loss: loss                   # 结算卡上的公司损失
  stats:
    - { label: 慢查询峰值, value: "{{peak_queries}} 条" }
```

玩家执行 `incident resolve` 通常是用 `finish: true` 触发结算，然后由结局的 `when` 判断他到底修好了没有。

## 通关录像

`solutions/*.txt` 是一行一条命令的录像，CI 会逐个回放并断言结局：

```
# 止血 + 停掉明天的任务，但没补索引
# expect: tourniquet
# seed: 1            （可选，默认 1）
# mode: review       （可选，默认 review）
ssh report-worker-01
pkill -f daily_report
crontab -e
exit
@wait 3              （空等 3 分钟）
incident resolve
```

**每个结局至少录一条。** 以后有人改数值时，CI 会告诉他哪个结局被改坏了。

## 提交前检查

- [ ] `check` 通过，没有运行时警告
- [ ] 每个结局都有一条录像，`replay` 全部通过
- [ ] 两种模式都完整玩过一遍
- [ ] 文件开头的注释写清楚了根因和陷阱（给审稿人看，玩家看不到）
- [ ] 没有使用真实公司的名字、内部系统名或任何敏感信息
