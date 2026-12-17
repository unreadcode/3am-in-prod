# 贡献指南

谢谢你愿意来值班。

## 最想要的贡献：新关卡

你经历过的、听说过的、在复盘文档里读到过的线上事故，都可以做成关卡。好关卡的样子：

- 有一个**藏得住的根因**，要靠几条命令的输出拼起来
- 有几个**直觉正确但会出事**的操作
- 至少 4 个结局，每个结局都有一个让人想截图的称号

一些还没人写的方向：时钟漂移、热点 key 打爆一个 Redis 分片、inode 用光、新旧版本消息格式不兼容、镜像仓库挂了、CDN 回源打爆……选关页最下面的「征集中的关卡」是最新的清单。

### 用 AI 来写

仓库里带了一个写关卡的 skill：[`skills/write-3am-level/`](skills/write-3am-level/SKILL.md)。它是通用的 Agent Skills 格式：一个带说明头的 `SKILL.md`，加上 `references/` 里的参考资料和 `scripts/` 里的脚本，不绑定某一个 AI 工具。

- **支持 skill 的工具**：把这个目录复制或软链接到工具读取 skill 的位置。比如 Claude Code 是 `~/.claude/skills/`（所有项目可用）或仓库里的 `.claude/skills/`（只在本仓库可用）：

  ```bash
  mkdir -p ~/.claude/skills && ln -s "$PWD/skills/write-3am-level" ~/.claude/skills/
  ```

- **不支持 skill 的工具**：直接告诉它「按 skills/write-3am-level/SKILL.md 的流程写一个关卡」。

然后说一句「写一个关卡：<你想写的事故>」。它会：

1. 先和你对一张设计单：根因、线索分布、陷阱、结局
2. 用脚本建好目录和一个能通过校验的骨架
3. 写 YAML 和每个结局的通关录像，跑 `check` 和 `replay`
4. 按一份自查清单检查真实感和剧透，再把结果汇报给你

skill 里的 `references/gotchas.md` 记了写前面这些关卡时踩过的引擎的坑，手写关卡也值得读一遍。AI 写出来的关卡请自己完整玩一遍再提 PR：命令输出是不是真实，只有你知道。

### 手写

开始之前：

1. 读一遍 [关卡编写指南](docs/scenario-guide.md)
2. 用「关卡提案」模板开一个 issue，简单说说你想写的事故（根因、主要陷阱），避免和别人撞车
3. 用脚本生成一个能通过校验的骨架，再把里面的 TODO 换成真的内容：

   ```bash
   python3 skills/write-3am-level/scripts/new_level.py --slug double-charge \
     --title "02:16 会员被扣了两次钱" --domain queue --difficulty 2 --clock 02:16
   ```

   也可以复制一个现有关卡改起来，记得改 `domain`、`difficulty` 和锁屏 `teaser`

关卡之间没有先后顺序，编号只是目录名，按提交顺序递增就行。

一个关卡 PR 需要包含：

- `scenarios/<三位编号>-<英文短名>/scenario.yaml`
- `scenarios/<...>/solutions/*.txt`，每个结局至少一条通关录像
- 可选：`scenarios/<...>/assets/`，放头像等图片（单张建议不超过 50KB）
- `README.md` 「关卡」一节的表格里加一行
- 如果写的是「征集中的关卡」里的题目，把它从 `web/src/levels.ts` 的 `WANTED` 里删掉

合并后新关卡会自动出现在选关页上。

## 其他贡献

- **引擎**（`crates/`）：改动请附带测试。`cargo test --workspace` 要全绿，并且不能改变已有录像的结局
- **前端**（`web/`）：截图或录屏贴在 PR 里。注意保持移动端可用
- **文案和翻译**：错别字、不够真实的命令输出、英文版界面，都欢迎
- **Bug**：请附上种子（结算卡上的编号）和你输入的命令

## 本地检查

提 PR 前跑一遍和 CI 一样的检查：

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
cargo run -p engine-cli -- check scenarios/*/scenario.yaml
scripts/build-wasm.sh && (cd web && pnpm build)
```

如果改了 `crates/engine-core/src/model.rs` 里的关卡结构，要重新生成 JSON Schema：

```bash
cargo run -p engine-cli -- schema > schema/scenario.schema.json
```

## 提交 PR

第一次给开源项目提 PR 也没关系，步骤是这样的：

1. 在 GitHub 页面右上角点 **Fork**，把仓库复制到你自己的账号下
2. 克隆你的 fork，建一个分支：

   ```bash
   git clone https://github.com/<你的用户名>/3am-in-prod.git
   cd 3am-in-prod
   git checkout -b level/double-charge
   ```

   分支名随意，建议关卡用 `level/<短名>`，修 bug 用 `fix/<短名>`

3. 改完以后跑一遍上面的「本地检查」，然后提交、推到你的 fork：

   ```bash
   git add .
   git commit -m "新关卡：02:16 会员被扣了两次钱"
   git push -u origin level/double-charge
   ```

4. 回到 GitHub，你的 fork 页面上会出现 **Compare & pull request** 按钮，点它开 PR。描述里会自动带上一份清单，照着勾一下；对应的 issue 写上 `Closes #编号`
5. CI 会自动跑全部检查，结果显示在 PR 页面底部。红了就点进去看日志，改完再 push 到同一个分支，PR 会自动更新

一个 PR 只做一件事：一个关卡，或者一个修复。改动大的话，先开 issue 聊一下方向。

## 行为准则

友善、就事论事。关卡里不要出现真实公司的名字、内部系统名或任何敏感信息，也不要嘲讽真实的人。
