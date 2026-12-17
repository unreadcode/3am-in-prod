# 引擎的坑

这些都是写前面这些关卡时真踩过的。格式说明见 `docs/scenario-guide.md`。

## 表达式

- **没有列表字面量**（`[1, 2]` 不行）。需要按下标取值时用三元表达式链：`i == 0 ? 'x7kzp' : i == 1 ? '4hc9n' : …`
- **没有 let 绑定，也没有字符串截取或 indexOf。** 要从玩家输入里取值，就用一串 `contains(input, '…')` 判断几个可能的值。
- **没有科学计数法**，`2.31e7` 要写成 `23100000`。
- **变量名不能和内置函数同名**（`max`、`round`、`pad`……）。
- **`contains` 不分大小写。**
- **`pad(s, w)` 是右对齐**（在前面补空格），**`padr(s, w)` 是左对齐**。表格的数字列用 `pad`，名字列用 `padr`。
- **没有「当前在哪个上下文」的变量。** 多台机器共用一段输出时，用一个状态变量（比如 `cur`）记住当前连的是哪台：`ssh` 的时候设置它，退出时清零。`exit_to` / `exit_output` 不能执行 `do`，所以要清零就给每个上下文单独写 `exit` / `logout` 命令（`enter: jump`，`do` 里 `set: { cur: 0 }`）。
- **`context: "*"` 的命令按 `cur` 分支时，别忘了跳板机（`cur == 0`）。** 比如只在 worker 上才有的脚本，跳板机上要回 `No such file or directory`。
- **时间里的秒和分用 `zpad(n, 2)` 补零。** `pad` 补的是空格，`{{clock}}:{{pad(str(s), 2)}}` 会得到 `03:17: 9`。
- **`did('tag')` 只接受字符串字面量。** 「这台机器上做过没有」要用每台机器各自的 tag（`cleaned1`…`cleaned6`）。
- **字符串里不能出现 `}}`**，它会提前结束模板标签（`check` 会报「字符串缺少结束引号」）。要输出 `}}` 就拆开写：`'}' + '}'`。

## YAML

- **流式映射里含逗号的表达式要加引号**：`{ x: "min(a, b)" }`。
- **命令的顶层 `output` / `do` / `tag` / `clue` / `enter` / `duration` 只属于默认分支**，`variants` 不会继承它们。
- **效果的执行顺序是固定的**：set → add → tag → clue → chat → alert → after → skip → finish。同一个 `set` 里的所有值读的都是赋值前的状态，彼此依赖的更新要拆成几个 `do` 项。但同一项里的 `add` 读的是 `set` 之后**重新算过的派生值**：`{ set: { broken: false }, add: { loss: "error_rate * 1000" } }` 里的 `error_rate` 已经是修好之后的值了。要用修之前的值，就把 `add` 放到前一个 `do` 项里。
- **输出先渲染，`do` 后执行。** 命令输出看到的是操作之前的状态，「执行之后」的结果要按旧状态推算着写。
- **模板块标签要单独占一行**：`{{#if}}`、`{{else}}`、`{{/if}}`、`{{#each}}`。写在一行中间的 `#each` 不生效。
- **`{{! 注释 }}` 叹号后面要有空格**；`{{!flag ? 'a' : 'b'}}` 是取反表达式。
- **块文本（`|`）第一行比后面的行缩进更深时，要写 `|2`**（数字是相对 `output:` 那一层多出来的缩进）。YAML 是按第一行来定缩进的，不写的话后面缩进少的行会报「did not find expected key」。`ps`、`top` 这种第一列右对齐、开头带空格的输出最容易踩到。

## 命令匹配

- **引擎已经模拟了 shell。** 管道（`| grep/head/tail/wc/sort/uniq/awk/cut/column/nl/tac`）、`&&`、`||`、`;`、`cd`、`echo`、`export`、`!!`、`history`、`sudo`、别名都由引擎处理。所以写普通命令（`kubectl logs deploy/x -n prod`）就行，**不要写** `kubectl logs ** | **`。
- **通配符 `*`、`**`、`{x}`、`{x...}` 不会吞掉 `|`、`&&`、`;`、`>`、`<`。** 只有模式里写了字面的 `|`，才会接管整条管道（例如 `awk ** | **`），仅在管道结果必须由关卡定制时才这么写。SQL 上下文（`sql: true`）例外：那里的 `<`、`>`、`|` 是比较运算符，通配符照样吞。
- **词内通配符**：`*order-api*` 能匹配 `deploy/order-api`、`order-api-7d9f…`。注意 `*` 也会跨过 `/`。
- **一个模式词里只能有一个 `{arg}`**，`--execute={q...}` 这种写不了。
- **`{x...}` 至少要匹配一个词。** `incident update {msg...}` 接不住光秃秃的 `incident update`，要的话单独写一条。
- **路径要原样出现在模式里**（`tail ** /var/log/nginx/error.log`），shell 层才知道这些目录存在，`cd` 和 Tab 补全才能用。
- **单词要整个匹配。** 绝对路径调脚本（`/usr/bin/python3 /opt/jobs/preload.py`）要用 `*preload.py` 或者加别名。用解释器调用时第一个词是 `python3`，所以 `*preload.py **` 匹配不到 `python3 /opt/jobs/preload.py --dry-run`，要再加 `python3 *preload.py **`、`*python* *preload.py **` 这样的别名。
- **SQL 模式里的 `*` 是通配符，不是「所有列」。** 它匹配一个词，而 `COUNT(*)`、`SUM(amount)` 都算一个词，所以 `SELECT * FROM orders **` 会把 `SELECT COUNT(*) FROM orders …` 也接住。查行数和查明细要分开时，把 `SELECT COUNT(*) …`（或 `*COUNT*`）放在前面。
- **SQL 里的逗号和括号是粘在单词上的。** `SELECT worker, COUNT(*)` 里的单词是 `worker,`，所以模式 `SELECT ** worker ** GROUP BY **` 匹配不到，要写成 `*worker*`。
- **循环（`while … done`、`for …`）会整行交给关卡。** 如果循环很重要，用一条 `while **` / `for **` 命令接住，再用 `contains(input, '…')` 分支；不写的话引擎会自己回一句「凌晨三点不写脚本」的旁白。注意 `$i;` 这种变量紧跟分号的写法会让 `for **` 匹配失败、直接落到旁白；要接住的话再加别名 `for ** ; **`，并用 replay 实测一遍。
- **`grep 关键字 文件` 不会去读 `cat 文件` 的输出。** 只有管道里的 `grep` 由引擎过滤；`grep ERROR /var/log/app.log` 这种直接带文件名的，关卡没写就会回 `No such file or directory`，哪怕 `cat` 那个文件好好的。玩家很可能这么敲的文件，要把常见的几种 `grep` 写出来（或者用 `grep ** /var/log/app.log` 兜住）。
- **`time 命令` 由引擎处理**：它先去掉 `time` 再匹配关卡命令，然后在输出后面加一段 `real/user/sys`。命令没有 `duration` 时 `real` 是随机的零点几秒；有 `duration: N` 时是 N 分多钟。所以剧情里会卡住、超时的命令（慢查询、`curl` 等到超时）要写上 `duration`，否则 `time` 一下就穿帮了。写 `time **` 接不住。
- **只读诊断命令**（ps top free df du uptime vmstat iostat lsof ss netstat dmesg journalctl ip …）在关卡没写的机器上会自动得到一句「没看出异常」的旁白。和事故有关的机器上要自己写。**`ls` 不在其中**：每一个能 `ssh` 上去的上下文都要写 `ls`、`ls -l`、`ls -la`，否则会落到 fallback 的「手在抖」。
- **机器上没装的客户端也要写一条。** 比如在任务机上敲 `mysql`，应该回 `-bash: mysql: command not found`，而不是 fallback 里那种「你敲错了」的旁白。
- **`cd` 之后，不带参数的 `ls` 会被改写成 `ls <当前目录>`。** 所以 `ls ** /opt/jobs` 这种带通配的长格式模式也会接住光秃秃的 `ls`；短格式和长格式要分开写。
- **命令末尾的 `&` 由引擎处理**：它会打印 `[1] <PID>`，命令跑完后再打印 `[1]+  Done …`。一个应该在后台一直跑的任务也会马上显示 Done，所以别让关卡依赖 `nohup … &` 的输出，也别在输出里再打印一个对不上的 PID。
- **SQL 上下文里的 `help`** 会被关卡的 `**` 兜底吞掉，要单独写一条 `help`。
- **命令顺序很重要**：更具体的模式放在更宽泛的前面（先写 `du -sh /var/lib/fluent-bit`，再写 `du -sh /var/lib/*`）。

## 真实感上反复出过的问题

- **`ps -ef` 和 `ps aux` 的格式不一样**（列是 `UID PID PPID C STIME TTY TIME CMD`，没有 %CPU）。别用一条 `ps **` 同时接住两种写法。
- **`ls` 不带 `-a` 不显示点文件。** 分开写 `ls`、`ls -l`（`ll`）、`ls -la` 三条，长格式要有 `total`、权限、链接数、属主、大小、日期。目录的链接数 = 2 + 子目录数。
- **Pod 名字的后缀要像随机的**（`x7kzp`、`4hc9n`），不要写成一眼能看出规律的 `x7klp`、`m2qlp`。同一个 Pod 在所有输出里名字要一致。
- **`COUNT(*)` 永远返回一行**；不存在的表是 `ERROR 1146 (42S02)`，不是 `Empty set`。
- **群聊里的帮手不能直接说出完整解法**，尤其不能把陷阱也一起点破。可以解释现象、给方向，或者在玩家已经找到关键线索之后再补一句。
- **时间要自洽**：intro、teaser、日志时间戳、`date` 输出、文件修改时间，都要对得上关卡的开始时间和 `already_elapsed`。
