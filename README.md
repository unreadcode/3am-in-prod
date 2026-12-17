<div align="center">

# 凌晨三点

**3AM Incident：一个在浏览器里玩的线上事故模拟游戏**

[![CI](https://github.com/unreadcode/3am-in-prod/actions/workflows/ci.yml/badge.svg)](https://github.com/unreadcode/3am-in-prod/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![关卡](https://img.shields.io/badge/%E5%85%B3%E5%8D%A1-10-orange.svg)](#关卡)
[![Rust + WebAssembly](https://img.shields.io/badge/Rust-WebAssembly-dea584.svg)](#技术)

[**立即开始值班**](https://unreadcode.github.io/3am-in-prod/) | [写一个关卡](#写一个关卡) | [English](#english)

<br>

<img src="docs/images/game.jpg" alt="游戏画面：左边是终端，里面是 crontab 和报表脚本；右边是监控面板和故障群聊，MySQL CPU 99.7%，接口错误率 100%，公司损失 ¥101,831" width="100%">

</div>

> 03:17，手机在床头疯狂震动。
>
> `[P0] prod-mysql-01 CPU 99.7% 已持续 12 分钟`
>
> 你眯着眼看了一下，接口全部超时，客服群已经炸了，老板正在打电话。你是本周的值班工程师。

你有一个终端。查清楚发生了什么，然后修好它，越快越好，公司每分钟都在亏钱。

最后你会拿到一张**事故复盘与职级评定单**：持续多久、公司损失多少钱、职级从 P7 变成了 P几，以及一个称号。比如「重启侠」「加机器战神」「锁表刺客」，或者「根因猎手」。

<table>
  <tr>
    <td width="33%"><img src="docs/images/start.jpg" alt="开局：手机锁屏上的告警通知"></td>
    <td width="33%"><img src="docs/images/levels.jpg" alt="选关页：按领域和难度挑关卡"></td>
    <td width="33%"><img src="docs/images/report.jpg" alt="结算：事故复盘与职级评定审批单，盖着「根因猎手」的章"></td>
  </tr>
  <tr>
    <td align="center">被手机叫醒</td>
    <td align="center">自己挑今晚值哪个班</td>
    <td align="center">拿到复盘单和称号</td>
  </tr>
</table>

## 这游戏有什么不一样

**系统是真的在跑。** 关卡不是对话树，而是一组每分钟演化一次的数值状态：慢查询数、连接数、QPS、CPU、延迟、错误率、老板的耐心、客服群的怒气。你看到的每一条命令输出、每一根监控曲线，都是根据当前状态实时生成的。

**直觉操作会让事情变糟。** 和真实的线上事故一样：

- 重启 MySQL？CPU 会掉下来，群里一片欢呼。然后 5 分钟后，它又回来了，还丢了一批没提交的订单。
- API 扛不住，扩容到 20 个实例？每个实例都有连接池，MySQL 的连接数会先满，然后 OOM。
- 发现索引被删了，赶紧 `ALTER TABLE` 加回来？慢查询还在跑，你的 DDL 会卡在元数据锁上，把整个订单表一起锁死。

**伪终端，但够真。** 每关几十条命令，覆盖 ssh、mysql、redis-cli、kubectl、nginx、crontab、pt-kill 等等。管道（`| grep -i error | sort | uniq -c | head`）、`&&` / `||` / `;`、`cd`、`!!`、`echo $?` 都能用；行编辑和 bash 一样：方向键、Ctrl+A/E/W/U/K/Y、Alt+B/F、Ctrl+R 搜历史、Tab 补全（按两下列出候选）。不认识的命令也会有回应。

**自己挑关卡。** 不用按顺序通关。选关页按领域（数据库、缓存、消息队列、容器、网络……）和难度（入门到地狱）分类，每个关卡记录你解锁过哪些结局和最好成绩。

**两种玩法。**

| | 值班模式 | 复盘模式 |
|---|---|---|
| 时间 | 一直在走（默认现实 3 秒 = 事故 1 分钟，可调到 1 秒） | 每条命令算 1 分钟，慢的命令算得更多 |
| 群消息 | 不停地弹，老板会催 | 一样会弹，但你可以慢慢想 |
| 适合 | 想体验肾上腺素 | 想学东西，或者想拿「根因猎手」 |

## 关卡

不用按顺序通关，挑一个你最怕的。每关都有一张结局表，点开看一部分：

| 开局 | 事故 | 领域 | 难度 | 结局 |
|---|---|---|---|---|
| 01:08 | 会员节全场一折 | 发布与配置 | ★★☆☆☆ 简单 | 12 个 |
| 01:12 | 证书过期了 | 证书与安全 | ★★☆☆☆ 简单 | 12 个 |
| 03:17 | MySQL CPU 98% | 数据库 | ★★☆☆☆ 简单 | 12 个 |
| 04:12 | 磁盘 100% | 系统与磁盘 | ★★☆☆☆ 简单 | 12 个 |
| 00:47 | 连接池被打满，数据库却很闲 | 数据库 | ★★★☆☆ 中等 | 13 个 |
| 01:40 | Kafka 消费积压 300 万 | 消息队列 | ★★★☆☆ 中等 | 12 个 |
| 02:03 | 有人在用我们的 AccessKey 开机器挖矿 | 证书与安全 | ★★★☆☆ 中等 | 14 个 |
| 02:11 | 缓存雪崩 | 缓存 | ★★★☆☆ 中等 | 14 个 |
| 02:16 | 定时任务跑了两遍，会员被扣了两次钱 | 消息队列 | ★★★☆☆ 中等 | 15 个 |
| 02:47 | Redis 内存打满 | 缓存 | ★★★☆☆ 中等 | 15 个 |
| 02:51 | 节点 NotReady，Pod 集体被驱逐 | 容器与编排 | ★★★☆☆ 中等 | 12 个 |
| 01:13 | 主从延迟 40 分钟 | 数据库 | ★★★★☆ 困难 | 12 个 |
| 02:18 | DNS 偶尔解析失败 | 网络与 DNS | ★★★★☆ 困难 | 15 个 |
| 03:41 | 负载均衡把健康的机器全摘了 | 网络与 DNS | ★★★★☆ 困难 | 14 个 |

<details>
<summary><b>01:08 会员节全场一折</b>（发布与配置，简单）</summary>

88 会员节零点开闸，订单量翻倍，财务却在尖叫：每一单都只收了一折的钱。配置中心几秒钟就把一个数字推遍了全场。

| 称号 | 你做了什么 | 职级 |
|---|---|---|
| 🦴 接骨大师 | 把配置整份发回正确的命名空间，揪出两个没收到推送的实例，再把便宜订单先拦下来 | P7 → P8 |
| 🩹 表面痊愈 | 配置改回来了，卡住的实例只是手动刷新了一下 | P7 → P7 |
| 🐱 薛定谔的九折 | 还有两个实例在一折，就宣布了恢复 | P7 → P5 |
| 🌌 在平行宇宙修好了 | 发布时忘了带 tenant，Nacos 说成功了 | P7 → P5 |
| 🪙 一分钱购物节 | 删掉了那个配置项，缺省值是 0 | P7 → P5 |
| 🔪 凌晨砍单 | 把便宜订单全部取消了 | P7 → P5 |

</details>

<details>
<summary><b>01:12 证书过期了</b>（证书与安全，简单）</summary>

App 和小程序同时打不开，浏览器提示证书过期。证书不是自动续期的吗？

| 称号 | 你做了什么 | 职级 |
|---|---|---|
| 🏆 ACME 侦探 | 从 notAfter 一路追到一条只拦境外 IP 的配置 | P7 → P8 |
| 🩹 通配符续命 | 用一张手动签的证书先顶上，链拼得很完整 | P7 → P7 |
| 🔗 缺了一环 | 换了证书，只是没带中间证书 | P7 → P6 |
| ⏰ 时间管理大师 | 把服务器时间改回了前天 | P7 → P6 |
| 🚫 被 Let's Encrypt 拉黑了一小时 | 一遍又一遍地 renew | P7 → P5 |
| 🔓 安全是可选项 | 关掉了证书校验 | P7 → P4 |

</details>

<details>
<summary><b>03:17 MySQL CPU 98%</b>（数据库，简单）</summary>

凌晨三点，订单库 CPU 打满，接口全部超时。客服群炸了，老板在打电话。

| 称号 | 你做了什么 | 职级 |
|---|---|---|
| 🏆 根因猎手 | 找到根因、止血、在线补索引，一气呵成 | P7 → P8 |
| 🩹 止血大师 | 服务恢复了，明天的任务也停了，但索引还没补 | P7 → P7 |
| 🔨 打地鼠冠军 | 慢查询来一批杀一批，从没问过它们从哪来 | P7 → P6 |
| 🔁 重启侠 | 重启解决一切，直到它又挂了 | P7 → P5 |
| 🚀 加机器战神 | 加机器，一直加到数据库 OOM | P7 → P5 |
| 🔒 锁表刺客 | 在慢查询还在跑的时候加索引 | P7 → P5 |
| 🐱 薛定谔的恢复 | 什么都没修，先在群里宣布恢复了 | P7 → P5 |
| 😴 飞行模式·睡神 | 你选择了继续睡觉 | P7 → P4 |

</details>

<details>
<summary><b>04:12 磁盘 100%</b>（系统与磁盘，简单）</summary>

夜班分拣高峰，运单服务的数据盘满了，巴枪全在报上传失败。有人说他已经删过日志了，可 df 一个字节都没少。

| 称号 | 你做了什么 | 职级 |
|---|---|---|
| 🏆 句柄猎人 | df 和 du 对不上的那一刻，你就知道该找谁了 | P7 → P8 |
| 💣 定时炸弹 | 空间腾出来了，DEBUG 日志还在每秒写 10MB | P7 → P6 |
| 🔪 kill -9 一把梭 | 空间回来了，内存里那批扫描也没了 | P7 → P6 |
| 🧨 binlog 粉碎机 | 磁盘满了？先删最大的那几个文件 | P7 → P5 |
| 📦 丢件制造机 | 删了 runbook 里打了两个感叹号的目录 | P7 → P4 |

</details>

<details>
<summary><b>00:47 连接池被打满，数据库却很闲</b>（数据库，中等）</summary>

618 零点刚过，下单接口转圈 30 秒然后「系统繁忙」。连接池 50/50，排队的线程越来越多，可数据库 CPU 只有 7%。

| 称号 | 你做了什么 | 职级 |
|---|---|---|
| ☎️ 事务里不打电话 | 风控超时调到 1 秒、开启降级放行，还找到了事务里那通远程电话 | P7 → P8 |
| ⏪ 时光机 | 把发布回滚了，今晚没事，明天原样再发一次 | P7 → P7 |
| 🔌 先把风控拔了 | 关掉了风控预校验，早上八点风控组会把它开回来 | P7 → P7 |
| 🏊 连接池扩容大师 | 把连接池调到 500，数据库的连接先被抢光了 | P7 → P6 |
| 🎟️ 优惠券粉碎机 | 批量 KILL 了 Sleep 连接，事务回滚了，券没回来 | P7 → P5 |
| ⚡ 快速失败，全部失败 | 只调短了超时，没开降级，每一单都被风控拒了 | P7 → P5 |
| 🧯 无辜的数据库 | 重启了那台闲得发慌的数据库 | P7 → P4 |

</details>

<details>
<summary><b>01:40 Kafka 消费积压 300 万</b>（消息队列，中等）</summary>

双十一的后半夜，用户付了钱，订单却一直显示未支付。消费者都活着，就是不动。

| 称号 | 你做了什么 | 职级 |
|---|---|---|
| 🏆 毒丸猎手 | 找到那条毒消息、回滚生产者、绕过它、把积压追平 | P7 → P8 |
| 🙈 跳过就是胜利 | 跳过了毒消息，没问它从哪来 | P7 → P7 |
| 👥 人海战术 | 12 个分区，扩了几十个消费者 | P7 → P6 |
| 🔀 乱序大师 | 线上给 topic 加了分区 | P7 → P5 |
| 📭 一键已读 | `--reset-offsets --to-latest`，积压清零了 | P7 → P4 |

</details>

<details>
<summary><b>02:03 有人在用我们的 AccessKey 开机器挖矿</b>（证书与安全，中等）</summary>

凌晨两点，云账单的消费速率是平时的 40 倍。几百台 GPU 机器开在我们从来没用过的地域里，每一分钟都在扣钱。

| 称号 | 你做了什么 | 职级 |
|---|---|---|
| ⛏️ 矿难制造者 | 轮换了 key、扫遍七个地域、揪出后门账号，上传只断了几分钟 | P7 → P8 |
| 🩼 断臂求生 | 挖矿机清干净了，订单的图片上传也跟着断了 | P7 → P6 |
| 🌱 春风吹又生 | 停了漏出去的 key，忘了攻击者自己建的那个用户 | P7 → P5 |
| 🧹 只扫了门口 | 只清理了默认地域 | P7 → P5 |
| 🔨 打地鼠 | key 还活着，机器释放一批补回来一批 | P7 → P5 |
| 🔌 关机不关表 | 把挖矿机停机了，可它们停机也收钱 | P7 → P5 |
| 🎯 友军之火 | 没加过滤就批量删机器，删到了自己的 k8s 节点 | P7 → P5 |

</details>

<details>
<summary><b>02:11 缓存雪崩</b>（缓存，中等）</summary>

双十二的夜猫子秒杀场 02:00 准时开场，商品详情页准时全部打不开。Redis 没挂，MySQL 也没挂。

| 称号 | 你做了什么 | 职级 |
|---|---|---|
| 🕰️ 错峰下班 | 先限流止血，打开互斥重建，再用带抖动的过期时间重新预热 | P7 → P8 |
| 🔒 锁上了门，没关闹钟 | 打开了互斥重建，却没管那条整点跑的 cron | P7 → P7 |
| ⏰ 整点报时 | 照原样重跑了一遍预热，57 分钟后又雪崩一次 | P7 → P6 |
| 👥 人海战术 | 给商品服务扩容，数据库连接被抢得更凶了 | P7 → P6 |
| ❄️ 雪上加霜 | 重启了 Redis，剩下的热 key 也没了 | P7 → P5 |
| 🌨️ 雪还在下 | 命中率刚回升就宣布了恢复 | P7 → P5 |

</details>

<details>
<summary><b>02:16 定时任务跑了两遍，会员被扣了两次钱</b>（消息队列，中等）</summary>

每月 1 号凌晨的会员自动续费，今晚给很多人扣了两次钱。调度中心上显示任务「执行失败」，可钱还在扣。

| 称号 | 你做了什么 | 职级 |
|---|---|---|
| 🧮 一笔归一笔 | 关掉扣款开关、先 dry-run、只退真正重复的那一笔，再关掉失败重试 | P7 → P8 |
| 📅 下个月 1 号见 | 血止住了、钱也退了，失败重试还开着 | P7 → P7 |
| 🩻 无麻醉手术 | 只杀了重试的那个执行，赌对了 | P7 → P7 |
| 🌗 退了一半 | 任务还在扣的时候就开始退款 | P7 → P6 |
| 💊 终止键安慰剂 | 在调度中心点了「终止」，它说成功了 | P7 → P5 |
| 🎯 误伤友军 | 按用户判重，退掉了别人本来就该付的第二张卡 | P7 → P5 |
| 3️⃣ 一月三付 | 听实习生的，又手动触发了一次 | P7 → P4 |

</details>

<details>
<summary><b>02:47 Redis 内存打满</b>（缓存，中等）</summary>

会员日预售的第一晚，Redis 满了，用户登录不了、购物车加不进去。可它明明只是个缓存……吗？

| 称号 | 你做了什么 | 职级 |
|---|---|---|
| 🏆 空值猎人 | 从 OOM 一路追到一个写错的参数，回滚，分批清理 | P7 → P8 |
| 🩹 封了 IP，没封 bug | 爬虫封了，垃圾清了，bug 还在线上 | P7 → P7 |
| 👽 KEYS 星人 | 在一千五百万个 key 的生产库上敲了 KEYS | P7 → P6 |
| 🔑 早上好，请重新登录 | 换了个淘汰策略，写入恢复了，用户的登录态没了 | P7 → P6 |
| 🧹 恢复出厂设置 | 「反正是缓存」 | P7 → P5 |
| 💳 内存透支 | 机器有 32G，那就把 maxmemory 调到 30G | P7 → P5 |

</details>

<details>
<summary><b>02:51 节点 NotReady，Pod 集体被驱逐</b>（容器与编排，中等）</summary>

年货节第一夜，K8s 节点一台接一台 DiskPressure，业务 Pod 被成片驱逐、挤到别的节点、再被驱逐。没人发版，可盘就是在涨。

| 称号 | 你做了什么 | 职级 |
|---|---|---|
| 🔍 缓冲区考古学家 | 回滚日志采集，清掉每台节点上的缓冲，再把日志集群救回来 | P7 → P8 |
| 🕳️ 日志黑洞 | 节点救回来了，今晚的日志没了 | P7 → P7 |
| ⏰ 明早九点见 | 清了缓冲，没停住它继续涨 | P7 → P6 |
| 🀄 多米诺骨牌 | drain 了几台节点，Pod 全挤到剩下的节点上 | P7 → P5 |
| 📏 把红线往后挪 | 调高了驱逐阈值，节点直接写满 | P7 → P5 |
| 💣 一键重装 | 删了 /var/lib/containerd | P7 → P4 |

</details>

<details>
<summary><b>01:13 主从延迟 40 分钟</b>（数据库，困难）</summary>

818 大促零点场刚过，用户付完款，「我的订单」里却什么都没有。主库好好的，从库也没报错，只是越落越远。

| 称号 | 你做了什么 | 职级 |
|---|---|---|
| 🔑 没有主键的表不配进 binlog | 先把订单读切回主库，再给从库补上索引，让那条大事务几分钟内回放完 | P7 → P8 |
| 🩹 止血大师 | 订单读切到了主库，从库就让它慢慢追 | P7 → P7 |
| 💣 主从不一致的定时炸弹 | 跳过了那个 GTID | P7 → P6 |
| 🏗️ 推倒重来 | 凌晨三点开始重建从库 | P7 → P6 |
| 🔁 重启大法 | 重启复制，大事务回滚，从头再来 | P7 → P5 |
| 🔥 把读全压给主库 | 所有读请求都切到了主库，大促高峰的主库扛不住 | P7 → P5 |

</details>

<details>
<summary><b>02:18 DNS 偶尔解析失败</b>（网络与 DNS，困难）</summary>

黑五大促的凌晨，结算服务每二十次调用就有一次报 DNS 错误。CoreDNS 好好的，dig 也是好的……大部分时候。

| 称号 | 你做了什么 | 职级 |
|---|---|---|
| 🏆 五个点的诅咒 | 从 EAI_AGAIN 一路追到节点内核的 conntrack 表 | P7 → P8 |
| ✂️ 拆弹专家 | 今晚的问题解决了，明天 02:00 的炸弹也拆了 | P7 → P7 |
| 📝 /etc/hosts 战士 | 在 Pod 里写死了上游的 IP | P7 → P6 |
| 🌪️ 重试风暴 | DNS 超时？那就多重试几次 | P7 → P5 |
| 🔌 DNS 全灭 | 重启了 CoreDNS | P7 → P5 |
| 🎲 间歇性痊愈 | 在错误率恰好降下来的那一分钟宣布了恢复 | P7 → P5 |

</details>

<details>
<summary><b>03:41 负载均衡把健康的机器全摘了</b>（网络与 DNS，困难）</summary>

年货节夜里，全站 502。六台后端进程都在，CPU 3%，直连业务接口 40 毫秒就回来了。可负载均衡坚持认为它们全都死了。

| 称号 | 你做了什么 | 职级 |
|---|---|---|
| 🚪 各扫门前雪 | 把健康检查换成 readiness，也看懂了它为什么会连坐 | P7 → P8 |
| 💓 有心跳就行 | 换成了 liveness，能用，但不够准 | P7 → P8 |
| 🔌 拔掉一根线 | 在应用里关掉了推荐服务的健康检查 | P7 → P7 |
| ⏳ 门卫多等了一会儿 | 把检查超时调到了 5 秒 | P7 → P7 |
| 🧯 拆掉烟雾报警器 | 直接删掉了健康检查 | P7 → P7 |
| 🔁 重启解千愁 | 把后端挨个重启，冷启动让检查更慢了 | P7 → P6 |
| 🪨 西西弗斯的模型 | 重启了正在加载模型的推荐服务，进度归零 | P7 → P6 |
| 🏋️ 一台顶六台 | 让负载均衡绕过检查，全部流量打到一台机器上 | P7 → P5 |

</details>

剧透级别的通关录像在每个关卡的 `solutions/` 目录里，建议自己玩过再看。

## 写一个关卡

每个关卡就是一个 YAML 文件，和引擎完全解耦。你的公司踩过哪些坑？时钟漂移、热点 key、inode 用光、新旧版本不兼容、镜像仓库挂了……都可以做成关卡。

```yaml
- name: crontab -l
  context: worker          # 只有 ssh 到 worker 机器上才能执行
  help: 看定时任务
  clue: job                # 执行后玩家获得线索
  output: |
    {{#if cron_enabled}}
    0  3 * * *   /opt/jobs/daily_report.sh --retry 10   # 临时加的，@zhangsan 2023-08
    {{else}}
    # 0  3 * * * /opt/jobs/daily_report.sh --retry 10   [disabled by oncall {{clock}}]
    {{/if}}
```

编辑器装了 YAML 插件就有补全和校验（仓库自带 [JSON Schema](schema/scenario.schema.json)）。写完用命令行在终端里直接玩、录通关录像、跑回归：

```bash
cargo run -p engine-cli -- play scenarios/你的关卡/scenario.yaml
```

也可以让 AI 来写。仓库里的 [`skills/write-3am-level`](skills/write-3am-level/SKILL.md) 是一个通用格式的 skill（一个 `SKILL.md` 加几份参考资料和一个脚本），支持 skill 的 AI 编程工具装上就能用，不支持的也可以直接让它照着 `SKILL.md` 做。说一句「写一个关卡：一个热点 key 打爆了 Redis 集群的一个分片」，它会先和你对设计，再写 YAML、录通关录像、跑校验，最后按清单自查一遍。

完整说明见 [关卡编写指南](docs/scenario-guide.md) 和 [贡献指南](CONTRIBUTING.md)。

## 技术

```
crates/
  engine-core/   纯 Rust 游戏逻辑：状态演化、表达式、模板、命令匹配、结局判定。cargo test 覆盖
  engine-wasm/   wasm-bindgen 绑定，自动生成 TypeScript 类型
  engine-cli/    命令行工具 3am：play / check / compile / replay / index / schema
scenarios/       关卡 YAML 和通关录像
schema/          关卡 JSON Schema（由 Rust 类型生成）
web/             Preact + Vite + xterm.js + uPlot 前端
```

- 引擎编译成 WASM，gzip 后约 220KB。全部在浏览器里运行，没有后端，不上传任何数据。
- 关卡 YAML 用 [serde-saphyr](https://crates.io/crates/serde-saphyr) 解析：纯 Rust 实现，维护活跃，下载量是当前 Rust YAML 库里最高的。`serde_yaml` 已归档，`serde_yml` 有 RustSec 安全公告，所以没选。YAML 只在命令行里解析，浏览器加载的是 `3am compile` 编译出来的 JSON，这样 WASM 体积能小一半多。
- 同一个随机种子，同一串命令，结果完全一样。CI 会回放每一条通关录像，确认结局没有被改坏。

### 本地开发

需要 Rust（stable）、[wasm-pack](https://rustwasm.github.io/wasm-pack/)、Node 22 和 pnpm。

```bash
cargo test --workspace
```

```bash
scripts/build-wasm.sh
```

```bash
cd web && pnpm install && pnpm dev
```

## English

**3AM Incident** is a browser game where you're the on-call engineer, woken at 03:17 by a P0 page: the orders database is pinned at 98% CPU, every API call is timing out, customer support is on fire, and your CTO is calling.

You get a terminal. Every command's output, every monitoring chart, is generated from a live simulation that ticks every in-game minute. Obvious moves backfire, as they do in real incidents. Restarting MySQL buys you five minutes. Scaling out the API exhausts database connections. Adding the missing index while slow queries are still running deadlocks the whole table on a metadata lock.

There are 14 incidents so far, from a pinned MySQL to a Kafka backlog, an expired certificate, flaky DNS, a cache avalanche, a leaked cloud access key and a load balancer that ejected every healthy server. Pick any of them.

When it's over you get a shareable post-incident review card: duration, money lost, your new job level, and a title like "Restart Hero" or "Root Cause Hunter".

- **Engine**: Rust compiled to WASM (~220 KB gzipped), deterministic, fully unit-tested
- **Levels**: plain YAML files with a JSON Schema, completely separate from the engine. Write one about the outage that haunts you and send a PR.
- **Frontend**: Preact, xterm.js, uPlot. Static hosting on GitHub Pages, no backend.

The game text is Chinese for now. Translations of the UI and levels are welcome.

## License

[MIT](LICENSE)
