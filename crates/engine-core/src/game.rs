//! 游戏运行时：状态推进、命令处理、事件调度、结局判定。

use crate::compile::{CCommand, CEffect, Compiled};
use crate::expr::{self, commas, Env, Expr, Locals};
use crate::model::{ArgKind, Scenario};
use crate::pattern::tokenize;
use crate::rng::Rng;
use crate::shell::{self, Join};
use crate::template::Template;
use crate::types::*;
use crate::value::Value;
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// 值班模式：前端按真实时间调用 tick()，命令不消耗时间。
    Oncall,
    /// 复盘模式：没有实时时钟，每条命令让时间前进 max(耗时, 1) 分钟。
    Review,
}

impl Mode {
    pub fn parse(s: &str) -> Option<Mode> {
        match s {
            "oncall" => Some(Mode::Oncall),
            "review" => Some(Mode::Review),
            _ => None,
        }
    }
    pub fn as_str(&self) -> &'static str {
        match self {
            Mode::Oncall => "oncall",
            Mode::Review => "review",
        }
    }
}

/// 解析并校验剧本 YAML。
#[cfg(feature = "yaml")]
pub fn load(yaml: &str) -> Result<Compiled, Vec<String>> {
    crate::compile::compile(parse_yaml(yaml)?)
}

/// 只解析 YAML，不做语义校验（CLI 编译成 JSON 时用）。
#[cfg(feature = "yaml")]
pub fn parse_yaml(yaml: &str) -> Result<Scenario, Vec<String>> {
    serde_saphyr::from_str(yaml).map_err(|e| vec![format!("YAML 解析失败：{e}")])
}

/// 解析并校验 JSON 格式的剧本（由 `3am compile` 从 YAML 生成，浏览器加载这个）。
pub fn load_json(json: &str) -> Result<Compiled, Vec<String>> {
    let sc: Scenario =
        serde_json::from_str(json).map_err(|e| vec![format!("JSON 解析失败：{e}")])?;
    crate::compile::compile(sc)
}

struct Ended {
    id: String,
    minute: u32,
}

struct Scheduled {
    due: u32,
    effects: Rc<Vec<CEffect>>,
    locals: Locals,
}

pub struct Game {
    sc: Rc<Compiled>,
    mode: Mode,
    seed: u64,
    minute: u32,
    vals: HashMap<String, Value>,
    rng: Rng,
    tags: Vec<(String, u32)>,
    clues: Vec<(String, u32)>,
    event_last: Vec<Option<u32>>,
    scheduled: Vec<Scheduled>,
    context: String,
    busy_until: u32,
    notices: Vec<Notice>,
    timeline: Vec<TimelineEntry>,
    history: Vec<String>,
    finish_req: Option<Option<String>>,
    pending_skip: u32,
    ended: Option<Ended>,
    commands_run: u32,
    warnings: Vec<String>,
    // ---- shell 状态
    /// 上一条命令的退出码（`$?`、`&&`、`||`）。
    status: i32,
    /// 每个上下文（每台机器）的当前目录；没有就是家目录。
    cwds: HashMap<String, String>,
    oldpwd: HashMap<String, String>,
    /// export 出来的环境变量。
    env: std::collections::BTreeMap<String, String>,
    jobs: u32,
    /// 时间线里记录整段命令（带管道），而不只是第一段。
    record_as: Option<String>,
    last_duration: u32,
    last_history: String,
    /// 剧本里写的提示符（不带当前目录），用来取用户名和主机名。
    raw_prompt: String,
}

/// 一段命令的执行结果（还没包装成 ExecResult）。
struct Out {
    text: String,
    status: i32,
    clear: bool,
}

impl Out {
    fn ok(text: impl Into<String>) -> Out {
        Out {
            text: text.into(),
            status: 0,
            clear: false,
        }
    }
    fn err(text: impl Into<String>, status: i32) -> Out {
        Out {
            text: text.into(),
            status,
            clear: false,
        }
    }
    fn clear() -> Out {
        Out {
            text: String::new(),
            status: 0,
            clear: true,
        }
    }
}

/// 剧本输出看起来像报错时，退出码记为 1（`&&` 后面的命令就不执行了）。
fn error_status(out: &str) -> i32 {
    let first = out
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim()
        .to_lowercase();
    let bad = [
        "(error)",
        "error",
        "err ",
        "fatal",
        "unable to",
        "permission denied",
        "could not",
        "failed",
    ];
    if bad.iter().any(|b| first.starts_with(b))
        || first.contains("command not found")
        || first.contains("no such file or directory")
    {
        1
    } else {
        0
    }
}

/// 服务器上常见的别名。
const ALIASES: &[(&str, &str)] = &[("ll", "ls -alF"), ("la", "ls -A"), ("l", "ls -CF")];

/// bash 自己的内置命令（`type` 会说 is a shell builtin）。
const SHELL_BUILTINS: &[&str] = &[
    "cd", "pwd", "echo", "export", "unset", "history", "alias", "unalias", "type", "command",
    "help", "exit", "logout", "true", "false", ":", "wait", "declare", "printenv", "source",
];

/// 机器上「存在」但不一定被关卡模拟的常见工具，用于 which / 管道报错。
const COMMON_TOOLS: &[&str] = &[
    "ls",
    "cat",
    "less",
    "more",
    "head",
    "tail",
    "grep",
    "awk",
    "sed",
    "sort",
    "uniq",
    "wc",
    "cut",
    "tr",
    "xargs",
    "find",
    "vim",
    "vi",
    "nano",
    "ps",
    "top",
    "htop",
    "free",
    "df",
    "du",
    "uptime",
    "date",
    "ssh",
    "scp",
    "curl",
    "wget",
    "ping",
    "netstat",
    "ss",
    "lsof",
    "kill",
    "pkill",
    "systemctl",
    "journalctl",
    "dmesg",
    "tee",
    "column",
    "nl",
    "jq",
    "watch",
    "time",
    "nohup",
    "hostname",
    "whoami",
    "id",
    "uname",
    "env",
    "man",
    "which",
    "sudo",
    "su",
    "bash",
    "sh",
    "rm",
    "cp",
    "mv",
    "chmod",
    "chown",
    "touch",
    "mkdir",
    "stat",
    "file",
    "tac",
    "sleep",
];

/// 只读的诊断命令：关卡没写时给一句中性的旁白，而不是 command not found。
const READONLY_TOOLS: &[&str] = &[
    "ps",
    "top",
    "htop",
    "free",
    "df",
    "du",
    "uptime",
    "vmstat",
    "iostat",
    "mpstat",
    "sar",
    "iotop",
    "netstat",
    "ss",
    "lsof",
    "dmesg",
    "journalctl",
    "last",
    "lastlog",
    "ip",
    "ifconfig",
    "pidstat",
    "nproc",
    "lscpu",
    "lsblk",
    "mount",
    "findmnt",
    "ulimit",
    "sysctl",
];

/// 管道后面常见、但这里没模拟的命令：给个说明，而不是 command not found。
const UNSIMULATED: &[&str] = &[
    "xargs", "sed", "tr", "jq", "sh", "bash", "while", "for", "perl", "python", "python3", "paste",
    "rev", "split", "diff",
];

const BUILTIN_CMDS: &[&str] = &["help", "clear", "history", "wait"];

/// shell 里额外能补全的内置命令。
const SHELL_COMPLETE: &[&str] = &[
    "cd", "pwd", "echo", "export", "env", "man", "which", "type", "hostname", "whoami", "watch",
    "time", "uname", "alias", "printenv",
];

impl Game {
    pub fn new(sc: Compiled, seed: u64, mode: Mode) -> Game {
        let sc = Rc::new(sc);
        let mut vals = HashMap::new();
        for (k, v) in &sc.src.state {
            vals.insert(k.clone(), Value::Num(v.init));
        }
        for (k, v) in &sc.src.flags {
            vals.insert(k.clone(), Value::Bool(*v));
        }
        let mut g = Game {
            context: sc.contexts.keys().next().cloned().unwrap_or_default(),
            event_last: vec![None; sc.events.len()],
            sc,
            mode,
            seed,
            minute: 0,
            vals,
            rng: Rng::new(seed),
            tags: Vec::new(),
            clues: Vec::new(),
            scheduled: Vec::new(),
            busy_until: 0,
            notices: Vec::new(),
            timeline: Vec::new(),
            history: Vec::new(),
            finish_req: None,
            pending_skip: 0,
            ended: None,
            commands_run: 0,
            warnings: Vec::new(),
            status: 0,
            cwds: HashMap::new(),
            oldpwd: HashMap::new(),
            env: Default::default(),
            jobs: 0,
            record_as: None,
            last_duration: 0,
            last_history: String::new(),
            raw_prompt: String::new(),
        };
        g.derive();
        g.refresh_prompt();
        g.run_events();
        g.check_finish();
        g
    }

    #[cfg(feature = "yaml")]
    pub fn from_yaml(yaml: &str, seed: u64, mode: Mode) -> Result<Game, Vec<String>> {
        Ok(Game::new(load(yaml)?, seed, mode))
    }

    pub fn from_json(json: &str, seed: u64, mode: Mode) -> Result<Game, Vec<String>> {
        Ok(Game::new(load_json(json)?, seed, mode))
    }

    // ------------------------------------------------------------ 查询

    pub fn minute(&self) -> u32 {
        self.minute
    }
    pub fn mode(&self) -> Mode {
        self.mode
    }
    pub fn is_ended(&self) -> bool {
        self.ended.is_some()
    }
    pub fn ending_id(&self) -> Option<&str> {
        self.ended.as_ref().map(|e| e.id.as_str())
    }
    /// 取走开局（第 0 分钟）事件产生的通知。
    pub fn take_notices(&mut self) -> Vec<Notice> {
        std::mem::take(&mut self.notices)
    }
    /// 到目前为止执行过的命令和发生过的事。
    pub fn timeline(&self) -> &[TimelineEntry] {
        &self.timeline
    }
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }
    pub fn value(&self, name: &str) -> Option<Value> {
        self.lookup(name)
    }
    pub fn scenario(&self) -> &Scenario {
        &self.sc.src
    }

    pub fn clock_at(&self, minute: u32) -> String {
        self.clock_at_offset(minute as i64)
    }

    fn clock_at_offset(&self, minute: i64) -> String {
        let t = (self.sc.start_minute_of_day as i64 + minute).rem_euclid(1440);
        format!("{:02}:{:02}", t / 60, t % 60)
    }
    pub fn clock(&self) -> String {
        self.clock_at(self.minute)
    }

    pub fn info(&self) -> ScenarioInfo {
        let s = &self.sc.src;
        ScenarioInfo {
            id: s.id.clone(),
            title: s.title.clone(),
            summary: s.summary.clone(),
            difficulty: s.difficulty,
            chat_group: s.chat.group.clone(),
            chat_me: s.chat.me.clone(),
            start_clock: s.clock.start.clone(),
            max_minutes: s.clock.max_minutes,
            seconds_per_minute: s.clock.seconds_per_minute,
            rank_start: format!("{}{}", s.rank.prefix, s.rank.start),
        }
    }

    pub fn intro(&mut self) -> String {
        let sc = self.sc.clone();
        self.render(&sc.intro, &Vec::new())
    }

    pub fn prompt(&mut self) -> String {
        self.refresh_prompt();
        let p = self.raw_prompt.clone();
        let Some(cwd) = self.cwds.get(&self.context).cloned() else {
            return p;
        };
        let home = self.home();
        if self.is_sql() || cwd == home {
            return p;
        }
        let shown = shell::display_path(&cwd, &home);
        if p.contains(":~") {
            p.replacen(":~", &format!(":{shown}"), 1)
        } else if p.contains(" ~]") {
            let base = cwd
                .rsplit('/')
                .next()
                .filter(|b| !b.is_empty())
                .unwrap_or("/");
            p.replacen(" ~]", &format!(" {base}]"), 1)
        } else {
            p
        }
    }

    fn refresh_prompt(&mut self) {
        let sc = self.sc.clone();
        self.raw_prompt = match sc.contexts.get(&self.context) {
            Some(c) => self.render(&c.prompt, &Vec::new()),
            None => "$ ".into(),
        };
    }

    fn prompt_raw(&self) -> String {
        self.raw_prompt.clone()
    }

    /// 当前所有状态变量和派生指标（调试用）。
    pub fn dump(&self) -> Vec<(String, String)> {
        let s = &self.sc.src;
        s.state
            .keys()
            .chain(s.flags.keys())
            .chain(s.derived.keys())
            .map(|k| {
                (
                    k.clone(),
                    self.vals.get(k).map(|v| v.to_string()).unwrap_or_default(),
                )
            })
            .collect()
    }

    pub fn snapshot(&mut self) -> Snapshot {
        let sc = self.sc.clone();
        let panels = sc
            .panels
            .iter()
            .map(|p| {
                let v = self.ev(&p.value, &Vec::new());
                PanelValue {
                    id: p.def.id.clone(),
                    label: p.def.label.clone(),
                    unit: p.def.unit.clone(),
                    kind: p.def.kind,
                    value: v.as_num().unwrap_or(0.0),
                    max: p.def.max,
                    warn: p.def.warn,
                    crit: p.def.crit,
                    low_is_bad: p.def.low_is_bad,
                    decimals: p.def.decimals,
                }
            })
            .collect();
        Snapshot {
            minute: self.minute,
            clock: self.clock(),
            prompt: self.prompt(),
            context: self.context.clone(),
            busy_until: self.busy_until,
            ended: self.is_ended(),
            panels,
        }
    }

    // ------------------------------------------------------------ 时间推进

    pub fn tick(&mut self) -> TickResult {
        self.step();
        TickResult {
            minute: self.minute,
            clock: self.clock(),
            notices: std::mem::take(&mut self.notices),
            ended: self.is_ended(),
        }
    }

    fn step(&mut self) {
        if self.is_ended() {
            return;
        }
        self.minute += 1;
        let sc = self.sc.clone();

        // 到期的延迟效果
        let now = self.minute;
        let (due, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.scheduled)
            .into_iter()
            .partition(|s| s.due <= now);
        self.scheduled = rest;
        for s in due {
            self.apply(&s.effects, &s.locals);
        }

        for r in &sc.rules {
            if let Some(every) = r.every {
                if !self.minute.is_multiple_of(every) {
                    continue;
                }
            }
            if let Some(w) = &r.when {
                if !self.ev(w, &Vec::new()).truthy() {
                    continue;
                }
            }
            self.apply(&r.effects, &Vec::new());
        }
        self.derive();
        self.run_events();
        self.check_finish();
    }

    fn run_events(&mut self) {
        let sc = self.sc.clone();
        for (i, ev) in sc.events.iter().enumerate() {
            if self.is_ended() {
                return;
            }
            if let Some(at) = ev.at {
                if at != self.minute {
                    continue;
                }
            }
            match self.event_last[i] {
                Some(_) if ev.once => continue,
                Some(last) if self.minute < last + ev.cooldown => continue,
                _ => {}
            }
            if let Some(w) = &ev.when {
                if !self.ev(w, &Vec::new()).truthy() {
                    continue;
                }
            }
            self.event_last[i] = Some(self.minute);
            self.apply(&ev.effects, &Vec::new());
        }
    }

    fn check_finish(&mut self) {
        if self.is_ended() {
            return;
        }
        if let Some(req) = self.finish_req.take() {
            self.end(req);
            return;
        }
        let sc = self.sc.clone();
        for (cond, ending) in &sc.finish {
            if self.ev(cond, &Vec::new()).truthy() {
                self.end(ending.clone());
                return;
            }
        }
        if self.minute >= sc.src.clock.max_minutes {
            self.end(None);
        }
    }

    fn end(&mut self, forced: Option<String>) {
        let sc = self.sc.clone();
        let id = match forced {
            Some(id) => id,
            None => {
                let mut chosen = sc
                    .endings
                    .last()
                    .map(|e| e.def.id.clone())
                    .unwrap_or_default();
                for e in &sc.endings {
                    let ok = match &e.when {
                        Some(w) => self.ev(w, &Vec::new()).truthy(),
                        None => true,
                    };
                    if ok {
                        chosen = e.def.id.clone();
                        break;
                    }
                }
                chosen
            }
        };
        let title = sc
            .endings
            .iter()
            .find(|e| e.def.id == id)
            .map(|e| e.def.title.clone())
            .unwrap_or_default();
        self.notices.push(Notice::End {
            minute: self.minute,
            clock: self.clock(),
            ending: id.clone(),
            title: title.clone(),
        });
        self.timeline.push(TimelineEntry {
            minute: self.minute,
            clock: self.clock(),
            kind: "end".into(),
            text: title,
            key: true,
        });
        self.ended = Some(Ended {
            id,
            minute: self.minute,
        });
    }

    // ------------------------------------------------------------ 状态

    fn derive(&mut self) {
        let sc = self.sc.clone();
        for (k, e) in &sc.derived {
            let v = self.ev(e, &Vec::new());
            self.vals.insert(k.clone(), v);
        }
    }

    fn write(&mut self, name: &str, v: Value) {
        let sc = self.sc.clone();
        if sc.src.flags.contains_key(name) {
            self.vals.insert(name.into(), Value::Bool(v.truthy()));
        } else if let Some(def) = sc.src.state.get(name) {
            let mut n = match v.as_num() {
                Ok(n) => n,
                Err(m) => {
                    self.warn(format!("给 {name} 赋值失败：{m}"));
                    return;
                }
            };
            if let Some(lo) = def.min {
                n = n.max(lo);
            }
            if let Some(hi) = def.max {
                n = n.min(hi);
            }
            self.vals.insert(name.into(), Value::Num(n));
        }
    }

    fn warn(&mut self, m: String) {
        if self.warnings.len() < 200 && !self.warnings.contains(&m) {
            self.warnings.push(m);
        }
    }

    fn ev(&mut self, e: &Expr, locals: &Locals) -> Value {
        match expr::eval(e, self, locals) {
            Ok(v) => v,
            Err(m) => {
                self.warn(format!("第 {} 分钟求值出错：{m}", self.minute));
                Value::Num(0.0)
            }
        }
    }

    fn render(&mut self, t: &Template, locals: &Locals) -> String {
        match t.render(self, locals) {
            Ok(s) => s,
            Err(m) => {
                self.warn(format!("第 {} 分钟渲染出错：{m}", self.minute));
                String::from("（输出渲染出错）")
            }
        }
    }

    fn apply(&mut self, effects: &[CEffect], locals: &Locals) {
        for e in effects {
            match e {
                CEffect::Set(list) | CEffect::Add(list) => {
                    let add = matches!(e, CEffect::Add(_));
                    let vals: Vec<(String, Value)> = list
                        .iter()
                        .map(|(k, ex)| (k.clone(), self.ev(ex, locals)))
                        .collect();
                    for (k, v) in vals {
                        let v = if add {
                            let cur = self
                                .vals
                                .get(&k)
                                .and_then(|c| c.as_num().ok())
                                .unwrap_or(0.0);
                            Value::Num(cur + v.as_num().unwrap_or(0.0))
                        } else {
                            v
                        };
                        self.write(&k, v);
                    }
                    self.derive();
                }
                CEffect::Tag(t) => self.tags.push((t.clone(), self.minute)),
                CEffect::Clue(c) => self.find_clue(c),
                CEffect::Chat { from, text } => {
                    let text = self.render(text, locals);
                    self.push_chat(from, text);
                }
                CEffect::Alert { level, text } => {
                    let text = self.render(text, locals);
                    self.timeline.push(TimelineEntry {
                        minute: self.minute,
                        clock: self.clock(),
                        kind: "alert".into(),
                        text: text.clone(),
                        key: false,
                    });
                    self.notices.push(Notice::Alert {
                        minute: self.minute,
                        clock: self.clock(),
                        level: *level,
                        text,
                    });
                }
                CEffect::After { delay, effects } => self.scheduled.push(Scheduled {
                    due: self.minute + delay,
                    effects: effects.clone(),
                    locals: locals.clone(),
                }),
                CEffect::When(cond, inner) => {
                    if self.ev(cond, locals).truthy() {
                        self.apply(inner, locals);
                    }
                }
                CEffect::Skip(n) => self.pending_skip += n,
                CEffect::Finish(target) => {
                    if self.finish_req.is_none() {
                        self.finish_req = Some(target.clone());
                    }
                }
            }
        }
    }

    fn push_chat(&mut self, from: &str, text: String) {
        let sc = self.sc.clone();
        let (name, avatar, title) = match from {
            "me" => (
                sc.src.chat.me.clone(),
                sc.src.chat.me_avatar.clone(),
                String::new(),
            ),
            "system" => ("系统消息".to_string(), String::new(), String::new()),
            id => match sc.src.chat.people.get(id) {
                Some(p) => (p.name.clone(), p.avatar.clone(), p.title.clone()),
                None => (id.to_string(), String::new(), String::new()),
            },
        };
        self.notices.push(Notice::Chat {
            minute: self.minute,
            clock: self.clock(),
            from: from.into(),
            name,
            avatar,
            title,
            text,
        });
    }

    fn find_clue(&mut self, id: &str) {
        if self.clues.iter().any(|(c, _)| c == id) {
            return;
        }
        self.clues.push((id.into(), self.minute));
        let sc = self.sc.clone();
        if let Some(c) = sc.src.clues.get(id) {
            self.timeline.push(TimelineEntry {
                minute: self.minute,
                clock: self.clock(),
                kind: "clue".into(),
                text: c.title.clone(),
                key: true,
            });
            self.notices.push(Notice::Clue {
                minute: self.minute,
                clock: self.clock(),
                id: id.into(),
                title: c.title.clone(),
                detail: c.detail.clone(),
            });
        }
    }

    // ------------------------------------------------------------ 命令

    fn is_sql(&self) -> bool {
        self.sc.contexts.get(&self.context).is_some_and(|c| c.sql)
    }

    fn normalize(&self, line: &str) -> String {
        let mut s = line.trim().to_string();
        if !self.is_sql() {
            // sudo 单条命令照常执行；sudo -i / sudo su 留给内置命令去拒绝
            while let Some(rest) = s.strip_prefix("sudo ") {
                let r = rest.trim_start();
                if let Some(after) = r.strip_prefix("-u ") {
                    let after = after.trim_start();
                    s = after
                        .split_once(' ')
                        .map(|x| x.1)
                        .unwrap_or("")
                        .trim_start()
                        .to_string();
                    continue;
                }
                if r.starts_with('-') || r == "su" || r.starts_with("su ") {
                    break;
                }
                s = r.to_string();
            }
        }
        if self.is_sql() {
            loop {
                let t = s.trim_end();
                if let Some(x) = t.strip_suffix(';') {
                    s = x.to_string();
                } else if let Some(x) = t.strip_suffix("\\G").or_else(|| t.strip_suffix("\\g")) {
                    s = x.to_string();
                } else {
                    s = t.to_string();
                    break;
                }
            }
        }
        s
    }

    fn result(&mut self, output: String, clear: bool) -> ExecResult {
        ExecResult {
            output,
            prompt: self.prompt(),
            busy: self.busy_until.saturating_sub(self.minute),
            clear,
            notices: std::mem::take(&mut self.notices),
            ended: self.is_ended(),
            history: std::mem::take(&mut self.last_history),
        }
    }

    fn visible(&self, c: &CCommand) -> bool {
        c.context.as_ref().is_none_or(|ctx| *ctx == self.context)
    }

    pub fn exec(&mut self, line: &str) -> ExecResult {
        if self.is_ended() {
            return self.result("事故已经结束了。去看看复盘报告吧。".into(), false);
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return self.result(String::new(), false);
        }
        if self.mode == Mode::Oncall && self.minute < self.busy_until {
            return self.result("（上一个命令还在执行，你只能盯着光标发呆……）".into(), false);
        }
        self.refresh_prompt();
        let sql = self.is_sql();
        // 历史展开：!! !$ !n ^old^new
        let mut outs: Vec<String> = Vec::new();
        // Ctrl+C 由前端发 ^C 过来，别当成 ^旧^新 替换
        let line = if sql || trimmed.eq_ignore_ascii_case("^c") {
            trimmed.to_string()
        } else {
            match shell::expand_history(trimmed, &self.history) {
                Ok(Some(l)) => {
                    outs.push(l.clone());
                    l
                }
                Ok(None) => trimmed.to_string(),
                Err(e) => {
                    self.status = 1;
                    return self.result(e, false);
                }
            }
        };
        self.history.push(line.clone());
        self.last_history = line.clone();
        let parts = if sql {
            vec![(Join::Seq, line.clone())]
        } else {
            shell::join_compound(shell::split_chain(&line))
        };
        if parts.is_empty() {
            self.status = 2;
            let tok = if line.contains("&&") {
                "&&"
            } else if line.contains("||") {
                "||"
            } else {
                ";"
            };
            return self.result(
                format!("bash: syntax error near unexpected token `{tok}'"),
                false,
            );
        }
        let mut clear = false;
        for (join, part) in parts {
            if self.is_ended() {
                break;
            }
            match join {
                Join::And if self.status != 0 => continue,
                Join::Or if self.status == 0 => continue,
                _ => {}
            }
            self.record_as = Some(part.clone());
            let o = self.run_part(&part);
            self.record_as = None;
            self.status = o.status;
            if o.clear {
                clear = true;
                outs.clear();
            }
            if !o.text.is_empty() {
                outs.push(o.text);
            }
        }
        self.result(outs.join("\n"), clear)
    }

    /// 一段（`;`/`&&`/`||` 之间的）命令：处理 time / watch / nohup / & 这些前后缀。
    fn run_part(&mut self, part: &str) -> Out {
        if self.is_sql() {
            return self.run_simple(part);
        }
        let mut cmd = self.expand_vars(part.trim());
        let mut bg = false;
        if let Some(x) = cmd.strip_suffix('&') {
            if !x.ends_with('&') && !x.ends_with('>') {
                cmd = x.trim().to_string();
                bg = true;
            }
        }
        let (mut time, mut nohup, mut watch) = (false, false, None::<String>);
        loop {
            let ws = shell::words(&cmd);
            match ws.first().map(String::as_str) {
                Some("time") if ws.len() > 1 => {
                    time = true;
                    cmd = ws[1..].join(" ");
                }
                Some("nohup") if ws.len() > 1 => {
                    nohup = true;
                    cmd = ws[1..].join(" ");
                }
                Some("watch") if ws.len() > 1 => {
                    let mut i = 1;
                    let mut n = "2".to_string();
                    while i < ws.len() && ws[i].starts_with('-') {
                        if ws[i] == "-n" || ws[i] == "--interval" {
                            n = ws.get(i + 1).cloned().unwrap_or(n);
                            i += 2;
                        } else if let Some(v) = ws[i].strip_prefix("-n") {
                            n = v.into();
                            i += 1;
                        } else {
                            i += 1;
                        }
                    }
                    if i >= ws.len() {
                        break;
                    }
                    cmd = if ws.len() == i + 1 {
                        shell::unquote(&ws[i])
                    } else {
                        ws[i..].join(" ")
                    };
                    watch = Some(n);
                }
                _ => break,
            }
        }
        if cmd.is_empty() {
            return Out::ok("");
        }
        // 循环和条件语句：关卡写了就用关卡的，否则不支持
        if matches!(
            cmd.split_whitespace().next(),
            Some("while" | "for" | "until" | "if")
        ) {
            let head = shell::split_pipe(&cmd)
                .into_iter()
                .next()
                .unwrap_or_default();
            if self.scenario_has(&cmd) || self.scenario_has(&head) {
                return self.run_pipeline(&cmd);
            }
            return Out::err("（凌晨三点，不是写 shell 脚本的时候。一条一条敲吧。）", 2);
        }
        self.last_duration = 0;
        let mut o = self.run_pipeline(&cmd);
        if let Some(n) = watch {
            let secs: f64 = n.parse().unwrap_or(2.0);
            let (_, host) = self.user_host();
            o.text = format!(
                "Every {secs:.1}s: {cmd}    {host}: {}\n\n{}\n（watch 刷了几轮，数字一直在跳。你看够了，按下 Ctrl+C。）",
                self.clock(),
                o.text
            );
        }
        if time {
            let d = self.last_duration;
            let jitter = (self.minute as u64 * 7919 + self.commands_run as u64 * 104_729) % 1000;
            let real = if d > 0 {
                format!("{}m{}.{:03}s", d, jitter % 60, jitter)
            } else {
                format!("0m0.{:03}s", 40 + jitter % 900)
            };
            o.text = format!(
                "{}\n\nreal\t{real}\nuser\t0m0.{:03}s\nsys\t0m0.{:03}s",
                o.text,
                12 + jitter % 80,
                4 + jitter % 30
            );
        }
        if nohup {
            let notes: Vec<&str> = o.text.lines().filter(|l| shell::is_note(l)).collect();
            let mut t = vec!["nohup: ignoring input and appending output to 'nohup.out'"];
            t.extend(notes);
            o.text = t.join("\n");
        }
        if bg {
            self.jobs += 1;
            let pid = 20000 + (self.minute * 37 + self.jobs * 1013 + self.commands_run * 7) % 9000;
            let j = self.jobs;
            let mut t = vec![format!("[{j}] {pid}")];
            if !o.text.is_empty() {
                t.push(o.text);
            }
            t.push(format!("[{j}]+  Done                    {cmd}"));
            o.text = t.join("\n");
        }
        o
    }

    /// 管道和重定向。剧本里写明了整条命令（带 `|`）就用剧本的输出；
    /// 否则只执行第一段，后面的 grep / head / wc 等由引擎在输出上模拟。
    fn run_pipeline(&mut self, cmd: &str) -> Out {
        let full = if shell::has_unquoted(cmd, '|') {
            shell::space_pipes(cmd)
        } else {
            cmd.to_string()
        };
        if let Some(o) = self.try_scenario(&full) {
            return o;
        }
        let stripped = shell::strip_stderr(&full);
        if stripped != full {
            if let Some(o) = self.try_scenario(&stripped) {
                return o;
            }
        }
        let (body, target) = shell::split_redirect(&stripped);
        if body.is_empty() || (target.is_none() && stripped.trim_end().ends_with('>')) {
            return Out::err("bash: syntax error near unexpected token `newline'", 2);
        }
        let stages = shell::split_pipe(&body);
        if stages.iter().any(|s| s.is_empty()) {
            return Out::err("bash: syntax error near unexpected token `|'", 2);
        }
        for st in &stages[1..] {
            if shell::is_filter(st) {
                continue;
            }
            let w = tokenize(st).into_iter().next().unwrap_or_default();
            if self.knows(&w) || UNSIMULATED.contains(&w.as_str()) {
                return Out::err(
                    format!(
                        "（管道后面接 {w} 的写法这里模拟不了。先单独跑前面那段，看看输出再说。）"
                    ),
                    1,
                );
            }
            return Out::err(format!("bash: {w}: command not found"), 127);
        }
        let mut o = self.run_simple(&stages[0]);
        if stages.len() > 1 && !o.clear {
            // 找不到命令、用法错误：那是 stderr，不进管道
            let stderr = o.status == 127 || o.status == 2;
            let (notes, mut lines): (Vec<String>, Vec<String>) = o
                .text
                .lines()
                .map(String::from)
                .partition(|l| stderr || shell::is_note(l));
            if o.text.is_empty() {
                lines.clear();
            }
            let mut status = 0;
            for st in &stages[1..] {
                match shell::apply_filter(st, lines) {
                    Ok((l, s)) => {
                        lines = l;
                        status = s;
                    }
                    Err(e) => {
                        lines = vec![e];
                        status = 2;
                        break;
                    }
                }
            }
            if stderr {
                let mut all = notes;
                all.extend(lines);
                lines = all;
            } else if shell::keeps_notes(stages.last().unwrap()) {
                lines.extend(notes);
            }
            o.text = lines.join("\n");
            o.status = status;
        }
        if target.is_some() {
            // 输出进了文件，屏幕上只剩旁白
            let notes: Vec<&str> = o.text.lines().filter(|l| shell::is_note(l)).collect();
            o.text = notes.join("\n");
        }
        o
    }

    /// 剧本里有没有能匹配这一行的命令（只看，不执行）。
    fn scenario_has(&self, text: &str) -> bool {
        let raw = self.normalize(text);
        let toks = tokenize(&raw);
        let ci = self.is_sql();
        !toks.is_empty()
            && self.sc.commands.iter().any(|c| {
                self.visible(c) && c.patterns.iter().any(|p| p.matches(&toks, ci).is_some())
            })
    }

    /// 剧本里有没有这条命令；有就执行。
    fn try_scenario(&mut self, text: &str) -> Option<Out> {
        let raw = self.normalize(text);
        if raw.is_empty() {
            return None;
        }
        let toks = tokenize(&raw);
        self.try_scenario_toks(&raw, &toks)
    }

    fn try_scenario_toks(&mut self, raw: &str, toks: &[String]) -> Option<Out> {
        let ci = self.is_sql();
        // 换了目录以后的裸 ls 不能用剧本里家目录的输出
        if !ci
            && toks.first().is_some_and(|t| t == "ls")
            && toks[1..].iter().all(|a| a.starts_with('-'))
            && self.cwd() != self.home()
        {
            return None;
        }
        let sc = self.sc.clone();
        for cmd in &sc.commands {
            if !self.visible(cmd) {
                continue;
            }
            for pat in &cmd.patterns {
                let Some(caps) = pat.matches(toks, ci) else {
                    continue;
                };
                let mut locals: Locals = vec![("input".into(), Value::Str(raw.to_string()))];
                let mut ok = true;
                for arg in &cmd.args {
                    if let Some((_, v)) = caps.iter().find(|(n, _)| *n == arg.name) {
                        let val = match arg.kind {
                            ArgKind::Int => match v.parse::<i64>() {
                                Ok(n) => Value::Num(n as f64),
                                Err(_) => {
                                    ok = false;
                                    break;
                                }
                            },
                            ArgKind::Str => Value::Str(v.clone()),
                        };
                        locals.push((arg.name.clone(), val));
                    }
                }
                if !ok {
                    continue;
                }
                return Some(self.run_command(cmd, raw, locals));
            }
        }
        None
    }

    /// 一条简单命令：剧本命令 → 内置命令 → usage → 兜底。
    fn run_simple(&mut self, text: &str) -> Out {
        let raw = self.normalize(text);
        if raw.is_empty() {
            return Out::ok("");
        }
        let toks = tokenize(&raw);
        if toks.is_empty() {
            return Out::ok("");
        }
        let ci = self.is_sql();
        let sc = self.sc.clone();

        // exit：优先于剧本命令（否则会被 SQL 客户端的兜底命令吞掉）
        if let Some(ctx) = sc.contexts.get(&self.context) {
            let w = toks[0].to_lowercase();
            if matches!(w.as_str(), "exit" | "quit" | "\\q" | "logout") && toks.len() <= 2 {
                if let Some(to) = &ctx.exit_to {
                    let out = match &ctx.exit_output {
                        Some(t) => self.render(t, &Vec::new()),
                        None => "Bye".into(),
                    };
                    self.context = to.clone();
                    self.refresh_prompt();
                    self.record_cmd(&raw, false);
                    return self.done(out, 0);
                }
            }
        }

        if !ci {
            // 常见别名
            if let Some((_, to)) = ALIASES.iter().find(|(a, _)| *a == toks[0]) {
                let rest = toks[1..].join(" ");
                return self.run_simple(&format!("{to} {rest}"));
            }
            // X --help：剧本没专门写的话，列出你记得的用法
            if toks.len() >= 2 && toks.last().is_some_and(|t| t == "--help") {
                let own = sc
                    .commands
                    .iter()
                    .any(|c| self.visible(c) && c.name.contains("--help"));
                if !own {
                    if let Some(page) = self.man_page(&toks[0]) {
                        return Out::ok(page);
                    }
                }
            }
        }

        if let Some(o) = self.try_scenario_toks(&raw, &toks) {
            return o;
        }

        // 换了目录以后的相对路径、写成绝对路径的家目录文件：换个写法再找一次
        if !ci {
            for alt in self.path_variants(&toks) {
                if let Some(o) = self.try_scenario_toks(&alt.join(" "), &alt) {
                    return o;
                }
            }
        }

        if let Some(o) = self.builtin(&raw, &toks) {
            return o;
        }
        let first = toks[0].as_str();

        // 第一个词对上了，但参数不对 → usage
        for cmd in &sc.commands {
            if !self.visible(cmd) {
                continue;
            }
            let hit = cmd.patterns.iter().any(|p| {
                p.first_lit().is_some_and(|l| {
                    if ci {
                        l.eq_ignore_ascii_case(first)
                    } else {
                        l == first
                    }
                })
            });
            if let (true, Some(u)) = (hit, &cmd.usage) {
                let locals = vec![("input".into(), Value::Str(raw.clone()))];
                let out = self.render(u, &locals);
                self.record_cmd(&raw, false);
                let mut o = self.done(out, 0);
                o.status = 2;
                return o;
            }
        }

        // 机器上肯定有、只读的诊断命令：关卡没写，说明这台机器上它看不出问题
        if !ci && READONLY_TOOLS.contains(&first) {
            self.record_cmd(&raw, false);
            let (_, host) = self.user_host();
            return self.done(
                format!("（{first} 的输出刷了一屏。你扫了一遍，{host} 上没看出什么异常。）"),
                0,
            );
        }

        // 兜底梗
        self.record_cmd(&raw, false);
        let out = if sc.fallback.is_empty() {
            format!("command not found: {first}")
        } else {
            let i = self.rng.int(0, sc.fallback.len() as i64 - 1) as usize;
            let locals = vec![
                ("input".into(), Value::Str(raw.clone())),
                ("cmd".into(), Value::Str(first.to_string())),
            ];
            self.render(&sc.fallback[i], &locals)
        };
        let mut o = self.done(out, 0);
        o.status = 127;
        o
    }

    fn record_cmd(&mut self, raw: &str, key: bool) {
        self.commands_run += 1;
        let text = self.record_as.take().unwrap_or_else(|| raw.to_string());
        self.timeline.push(TimelineEntry {
            minute: self.minute,
            clock: self.clock(),
            kind: "cmd".into(),
            text,
            key,
        });
    }

    fn run_command(&mut self, cmd: &CCommand, raw: &str, locals: Locals) -> Out {
        if let Some((cond, otherwise)) = &cmd.requires {
            if !self.ev(cond, &locals).truthy() {
                let out = self.render(otherwise, &locals);
                self.record_cmd(raw, false);
                let mut o = self.done(out, 0);
                o.status = 1;
                return o;
            }
        }
        let variant = cmd
            .variants
            .iter()
            .find(|v| v.when.as_ref().is_none_or(|w| self.ev(w, &locals).truthy()))
            .expect("编译时保证有默认分支");
        let output = match &variant.output {
            Some(t) => self.render(t, &locals),
            None => String::new(),
        };
        let key = cmd.tag.is_some()
            || cmd.clue.is_some()
            || variant.tag.is_some()
            || variant.clue.is_some();
        self.record_cmd(raw, key);
        for t in [&cmd.tag, &variant.tag].into_iter().flatten() {
            self.tags.push((t.clone(), self.minute));
        }
        self.apply(&variant.effects, &locals);
        for c in [&cmd.clue, &variant.clue].into_iter().flatten() {
            self.find_clue(c);
        }
        if let Some(ctx) = &variant.enter {
            // 新登录的会话从家目录开始
            self.cwds.remove(ctx);
            self.context = ctx.clone();
            self.refresh_prompt();
        }
        let status = error_status(&output);
        let mut o = self.done(output, variant.duration);
        o.status = status;
        o
    }

    /// 命令执行完：处理效果里的 skip / finish，然后让时间流逝。
    fn done(&mut self, output: String, duration: u32) -> Out {
        while self.pending_skip > 0 && !self.is_ended() {
            self.pending_skip -= 1;
            self.step();
        }
        self.pending_skip = 0;
        self.check_finish();
        self.last_duration += duration;
        match self.mode {
            Mode::Review => {
                for _ in 0..duration.max(1) {
                    if self.is_ended() {
                        break;
                    }
                    self.step();
                }
            }
            Mode::Oncall => self.busy_until = self.busy_until.max(self.minute) + duration,
        }
        Out::ok(output)
    }

    // ------------------------------------------------------------ shell 内置命令

    /// 内置命令。`help`/`clear`/`history`/`wait` 在所有上下文都能用，其余只在 shell 里。
    fn builtin(&mut self, raw: &str, toks: &[String]) -> Option<Out> {
        let sc = self.sc.clone();
        let first = toks[0].to_lowercase();
        let args = &toks[1..];
        match first.as_str() {
            "^c" => {
                self.history.pop();
                self.last_history.clear();
                return Some(Out::err("^C", 130));
            }
            "help" if args.is_empty() => {
                let mut lines = vec!["这台机器上你记得的命令：".to_string()];
                for c in &sc.commands {
                    if let (true, Some(h)) = (self.visible(c), &c.help) {
                        lines.push(format!("  {:<36} {}", c.name, h));
                    }
                }
                if self.is_sql() {
                    lines.push("  clear / history / help".into());
                } else {
                    lines.push("  cd / pwd / echo / export / history / man / which / clear".into());
                    lines.push(
                        "  | grep / head / tail / wc / sort / uniq / awk / cut   管道过滤".into(),
                    );
                    lines.push("  && / || / ;   串联命令      !! / !$ / ^旧^新   历史展开".into());
                }
                if sc
                    .contexts
                    .get(&self.context)
                    .and_then(|c| c.exit_to.as_ref())
                    .is_some()
                {
                    lines.push("  exit                                 退出当前客户端".into());
                }
                lines.push(
                    "（Tab 补全，Ctrl+R 搜历史。不是所有命令都写在这里，真实的值班也是这样。）"
                        .into(),
                );
                return Some(Out::ok(lines.join("\n")));
            }
            "clear" => return Some(Out::clear()),
            "history" => {
                if args.first().is_some_and(|a| a == "-c") {
                    self.history.clear();
                    return Some(Out::ok(""));
                }
                let n = args.first().and_then(|a| a.parse::<usize>().ok());
                let skip = n.map(|n| self.history.len().saturating_sub(n)).unwrap_or(0);
                let out = self
                    .history
                    .iter()
                    .enumerate()
                    .skip(skip)
                    .map(|(i, h)| format!("{:>5}  {h}", i + 1))
                    .collect::<Vec<_>>()
                    .join("\n");
                return Some(Out::ok(out));
            }
            "wait" | "sleep" => {
                let n: u32 = args
                    .first()
                    .and_then(|s| s.trim_end_matches('m').trim_end_matches('s').parse().ok())
                    .unwrap_or(1)
                    .clamp(1, 30);
                if self.mode == Mode::Review {
                    self.record_cmd(raw, false);
                    return Some(self.done(format!("（你盯着监控看了 {n} 分钟）"), n));
                }
                return Some(Out::ok("（值班模式下时间本来就在流逝……）"));
            }
            _ => {}
        }
        if self.is_sql() {
            return None;
        }
        let (user, host) = self.user_host();
        let home = self.home();
        let cwd = self.cwd();
        let positional: Vec<&String> = args
            .iter()
            .filter(|a| !a.starts_with('-') || a.as_str() == "-")
            .collect();
        let out = match first.as_str() {
            "help" => self
                .man_page(&args[0])
                .map(Out::ok)
                .unwrap_or_else(|| Out::err(format!("bash: help: no help topics match `{}'.", args[0]), 1)),
            "reset" => Out::clear(),
            "cd" => {
                if positional.len() > 1 {
                    return Some(Out::err("bash: cd: too many arguments", 1));
                }
                let arg = positional.first().map(|s| s.as_str()).unwrap_or("~");
                let (target, show) = if arg == "-" {
                    match self.oldpwd.get(&self.context).cloned() {
                        Some(p) => (p, true),
                        None => return Some(Out::err("bash: cd: OLDPWD not set", 1)),
                    }
                } else {
                    (shell::resolve_path(&cwd, &home, arg), false)
                };
                if !self.known_dir(&target) {
                    let why = if shell::looks_like_file(&target) && self.known_file(&target) {
                        "Not a directory"
                    } else {
                        "No such file or directory"
                    };
                    return Some(Out::err(format!("bash: cd: {arg}: {why}"), 1));
                }
                self.oldpwd.insert(self.context.clone(), cwd.clone());
                self.cwds.insert(self.context.clone(), target.clone());
                Out::ok(if show { target } else { String::new() })
            }
            "pwd" => Out::ok(cwd),
            "echo" => {
                let mut a = args;
                let mut newline = true;
                while let Some(f) = a.first() {
                    if f == "-n" {
                        newline = false;
                    } else if f != "-e" && f != "-E" {
                        break;
                    }
                    a = &a[1..];
                }
                let _ = newline;
                Out::ok(a.join(" "))
            }
            "export" | "declare" if args.is_empty() || args.iter().all(|a| a.starts_with('-')) => {
                Out::ok(
                    self.env_list()
                        .into_iter()
                        .map(|(k, v)| format!("declare -x {k}=\"{v}\""))
                        .collect::<Vec<_>>()
                        .join("\n"),
                )
            }
            "export" => {
                for a in args {
                    if let Some((k, v)) = a.split_once('=') {
                        if !k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') || k.is_empty() {
                            return Some(Out::err(format!("bash: export: `{a}': not a valid identifier"), 1));
                        }
                        self.env.insert(k.to_string(), v.to_string());
                    }
                }
                Out::ok("")
            }
            "unset" => {
                for a in args {
                    self.env.remove(a.as_str());
                }
                Out::ok("")
            }
            "env" | "printenv" if positional.is_empty() => Out::ok(
                self.env_list()
                    .into_iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            "printenv" => {
                let vals: Vec<String> = positional.iter().filter_map(|k| self.var(k)).collect();
                let st = if vals.len() == positional.len() { 0 } else { 1 };
                Out { text: vals.join("\n"), status: st, clear: false }
            }
            "hostname" => Out::ok(host.clone()),
            "whoami" => Out::ok(user.clone()),
            "logname" => Out::ok(user.clone()),
            "id" => Out::ok(if user == "root" {
                "uid=0(root) gid=0(root) groups=0(root)".to_string()
            } else {
                format!("uid=1000({user}) gid=1000({user}) groups=1000({user}),4(adm),27(sudo)")
            }),
            "uname" => Out::ok(match args.first().map(|s| s.as_str()) {
                Some("-a") => format!(
                    "Linux {host} 5.15.0-91-generic #101-Ubuntu SMP Tue Nov 14 13:30:08 UTC 2023 x86_64 x86_64 x86_64 GNU/Linux"
                ),
                Some("-r") => "5.15.0-91-generic".into(),
                Some("-n") => host.clone(),
                Some("-m") => "x86_64".into(),
                _ => "Linux".into(),
            }),
            "tty" => Out::ok("/dev/pts/0"),
            "who" | "w" => Out::ok(format!(
                "{user:<9}pts/0        {}  (10.8.0.23)",
                self.clock()
            )),
            "true" | ":" => Out::ok(""),
            "false" => Out::err("", 1),
            "which" | "whereis" => {
                let mut lines = Vec::new();
                let mut st = 0;
                for a in &positional {
                    if self.knows(a) && !SHELL_BUILTINS.contains(&a.as_str()) {
                        lines.push(if first == "whereis" {
                            format!("{a}: /usr/bin/{a} /usr/share/man/man1/{a}.1.gz")
                        } else {
                            format!("/usr/bin/{a}")
                        });
                    } else if first == "whereis" {
                        lines.push(format!("{a}:"));
                    } else {
                        st = 1;
                        if !SHELL_BUILTINS.contains(&a.as_str()) {
                            lines.push(format!(
                                "which: no {a} in (/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin)"
                            ));
                        }
                    }
                }
                Out { text: lines.join("\n"), status: st, clear: false }
            }
            "type" | "command" => {
                let verbose = first == "type";
                if !verbose && !args.iter().any(|a| a == "-v" || a == "-V") {
                    // command X：绕过别名直接执行
                    let rest = positional.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(" ");
                    return (!rest.is_empty()).then(|| self.run_pipeline(&rest));
                }
                let mut lines = Vec::new();
                let mut st = 0;
                for a in &positional {
                    let a = a.as_str();
                    if let Some((_, to)) = ALIASES.iter().find(|(x, _)| *x == a) {
                        lines.push(if verbose { format!("{a} is aliased to `{to}'") } else { format!("alias {a}='{to}'") });
                    } else if SHELL_BUILTINS.contains(&a) {
                        lines.push(if verbose { format!("{a} is a shell builtin") } else { a.to_string() });
                    } else if self.knows(a) {
                        lines.push(if verbose { format!("{a} is /usr/bin/{a}") } else { format!("/usr/bin/{a}") });
                    } else {
                        st = 1;
                        if verbose {
                            lines.push(format!("bash: type: {a}: not found"));
                        }
                    }
                }
                Out { text: lines.join("\n"), status: st, clear: false }
            }
            "alias" => Out::ok(
                ALIASES
                    .iter()
                    .map(|(a, b)| format!("alias {a}='{b}'"))
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            "unalias" => Out::ok(""),
            "man" | "info" => match positional.first() {
                None => Out::err("What manual page do you want?\nFor example, try 'man man'.", 1),
                Some(x) => match self.man_page(x) {
                    Some(p) => Out::ok(p),
                    None => Out::err(format!("No manual entry for {x}"), 16),
                },
            },
            "sudo" if args.is_empty() => Out::err(
                "usage: sudo -h | -K | -k | -V\nusage: sudo [-AbEHknPS] [-C num] [-D directory] [-g group] [-h host] [-p prompt] [-u user] [VAR=value] [-i|-s] [<command>]",
                1,
            ),
            "sudo" | "su" => Out::err(
                "（生产环境不许拿 root 交互式 shell，审计系统会直接给安全组发告警。需要权限就 sudo 单条命令。）",
                1,
            ),
            "bash" | "sh" | "zsh" => {
                if let Some(i) = args.iter().position(|a| a == "-c") {
                    let inner = args.get(i + 1).cloned().unwrap_or_default();
                    return Some(self.run_pipeline(&inner));
                }
                Out::ok("（又开了一层 shell。问题还在原地等你。）")
            }
            "exit" | "logout" => Out::err(
                "（这是你唯一连着生产的会话。真断开了，群里那几十号人就只能等你重新连 VPN 了。手停住了。）",
                1,
            ),
            "ls" | "dir" => {
                let flags: Vec<&String> = args.iter().filter(|a| a.starts_with('-')).collect();
                let paths: Vec<String> = positional
                    .iter()
                    .map(|p| shell::resolve_path(&cwd, &home, p))
                    .collect();
                let target = match paths.as_slice() {
                    [] if cwd == home => {
                        // 只带了参数的 ls：剧本里有不带参数的 ls 就用它
                        if flags.is_empty() {
                            return None;
                        }
                        return self.try_scenario("ls");
                    }
                    [] => cwd.clone(),
                    [p] => p.clone(),
                    _ => return None,
                };
                if target == home {
                    if let Some(o) = self.try_scenario("ls") {
                        return Some(o);
                    }
                }
                let shown = positional.first().map(|s| s.as_str()).unwrap_or(".");
                let fl = flags.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(" ");
                if !fl.is_empty() {
                    if let Some(o) = self.try_scenario(&format!("ls {fl} {target}")) {
                        return Some(o);
                    }
                }
                if let Some(o) = self.try_scenario(&format!("ls {target}")) {
                    return Some(o);
                }
                if target == "/" {
                    Out::ok("bin   data  etc   lib    media  opt   root  sbin  sys  usr\nboot  dev   home  lib64  mnt    proc  run   srv   tmp  var")
                } else if self.known_dir(&target) {
                    let kids = self.child_entries(&target);
                    Out::ok(kids.join("  "))
                } else if self.known_file(&target) {
                    Out::ok(shown.to_string())
                } else {
                    Out::err(format!("ls: cannot access '{shown}': No such file or directory"), 2)
                }
            }
            "cat" | "tac" | "less" | "more" | "head" | "tail" | "wc" | "file" | "stat" | "grep"
            | "egrep" | "vim" | "vi" | "nano" | "rm" | "cp" | "mv" | "chmod" | "chown" | "touch"
            | "mkdir" | "rmdir" => {
                let mut ps = positional.clone();
                if first.ends_with("grep") || first == "chmod" || first == "chown" {
                    if ps.is_empty() {
                        return None;
                    }
                    ps.remove(0);
                }
                let p = ps.first()?.as_str();
                let abs = shell::resolve_path(&cwd, &home, p);
                let is_dir = self.known_dir(&abs);
                let force = args.iter().any(|a| a.starts_with('-') && !a.starts_with("--") && a.contains('f'));
                let nf = "No such file or directory";
                match first.as_str() {
                    "touch" | "mkdir" => Out::ok(""),
                    "vim" | "vi" | "nano" => Out::ok(format!(
                        "（打开了 {p}，是个新的空文件。你盯着空白看了两秒，:q! 退出。）"
                    )),
                    "rm" | "rmdir" if force => Out::ok(""),
                    "rm" if is_dir => Out::err(format!("rm: cannot remove '{p}': Is a directory"), 1),
                    "rm" | "rmdir" => Out::err(format!("{first}: cannot remove '{p}': {nf}"), 1),
                    "cp" | "mv" => Out::err(format!("{first}: cannot stat '{p}': {nf}"), 1),
                    "chmod" | "chown" => Out::err(format!("{first}: cannot access '{p}': {nf}"), 1),
                    "stat" => Out::err(format!("stat: cannot statx '{p}': {nf}"), 1),
                    "file" => Out::ok(format!(
                        "{p}: {}",
                        if is_dir { "directory".into() } else { format!("cannot open `{p}' ({nf})") }
                    )),
                    "head" | "tail" if !is_dir => {
                        Out::err(format!("{first}: cannot open '{p}' for reading: {nf}"), 1)
                    }
                    "less" | "more" => Out::err(
                        if is_dir { format!("{p} is a directory") } else { format!("{p}: {nf}") },
                        1,
                    ),
                    _ => Out::err(
                        format!("{first}: {p}: {}", if is_dir { "Is a directory" } else { nf }),
                        if first.ends_with("grep") { 2 } else { 1 },
                    ),
                }
            }
            _ => return None,
        };
        Some(out)
    }

    /// `man X` / `X --help`：列出你记得的、以 X 开头的命令。
    fn man_page(&self, name: &str) -> Option<String> {
        let sc = self.sc.clone();
        let mut lines = Vec::new();
        for c in &sc.commands {
            if !self.visible(c) || c.hidden {
                continue;
            }
            if c.patterns.iter().any(|p| p.first_lit() == Some(name)) {
                let h = c.help.clone().unwrap_or_default();
                lines.push(format!("  {:<40} {h}", c.name).trim_end().to_string());
            }
        }
        if lines.is_empty() {
            if SHELL_BUILTINS.contains(&name) || shell::FILTERS.contains(&name) {
                return Some(format!(
                    "{name}: 标准用法，和你平时在 Linux 上用的一样。\n（管道里的 grep -i/-v/-c/-n/-E/-A/-B/-C、head/tail -n、sort -rn/-k、uniq -c、wc -l、awk '{{print $1}}'、cut -d -f 都能用。）"
                ));
            }
            return None;
        }
        lines.dedup();
        lines.insert(0, format!("{}(1)  ——  你记得的用法", name.to_uppercase()));
        lines.push("（完整手册几百页。凌晨三点，这几条够用了。）".into());
        Some(lines.join("\n"))
    }

    /// 这个命令在这台机器上「存在」吗？
    fn knows(&self, w: &str) -> bool {
        SHELL_BUILTINS.contains(&w)
            || shell::FILTERS.contains(&w)
            || COMMON_TOOLS.contains(&w)
            || BUILTIN_CMDS.contains(&w)
            || self
                .sc
                .commands
                .iter()
                .any(|c| self.visible(c) && c.patterns.iter().any(|p| p.first_lit() == Some(w)))
    }

    /// 剧本命令里出现过的绝对路径（`/var/log/nginx/access.log` 之类）。
    fn scenario_paths(&self) -> Vec<String> {
        let home = self.home();
        let mut out = Vec::new();
        for c in &self.sc.commands {
            if !self.visible(c) {
                continue;
            }
            for p in &c.patterns {
                for l in p.literals() {
                    if l.starts_with('/') {
                        out.push(l.trim_end_matches('/').to_string());
                    } else if let Some(r) = l.strip_prefix("~/") {
                        out.push(format!("{home}/{r}"));
                    } else if shell::looks_like_file(l) && !l.starts_with('-') && !l.contains('=') {
                        // 家目录下的文件，比如 runbook.md
                        out.push(format!("{home}/{l}"));
                    }
                }
            }
        }
        out
    }

    fn known_file(&self, path: &str) -> bool {
        self.scenario_paths().iter().any(|p| p == path)
    }

    fn known_dir(&self, path: &str) -> bool {
        if shell::COMMON_DIRS.contains(&path) || path == self.home() {
            return true;
        }
        let prefix = format!("{path}/");
        self.scenario_paths()
            .iter()
            .any(|p| p.starts_with(&prefix) || (p == path && !shell::looks_like_file(p)))
    }

    /// 某个目录下，剧本里出现过的子目录和文件。
    fn child_entries(&self, dir: &str) -> Vec<String> {
        let prefix = if dir == "/" {
            "/".to_string()
        } else {
            format!("{dir}/")
        };
        let mut kids: Vec<String> = self
            .scenario_paths()
            .iter()
            .filter_map(|p| p.strip_prefix(&prefix))
            .filter_map(|r| r.split('/').next())
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect();
        kids.sort();
        kids.dedup();
        kids
    }

    /// 相对路径和家目录路径的另一种写法，用来再匹配一次剧本命令。
    fn path_variants(&self, toks: &[String]) -> Vec<Vec<String>> {
        let home = self.home();
        let cwd = self.cwd();
        let mut out = Vec::new();
        let rewrite = |f: &dyn Fn(&str) -> Option<String>| -> Option<Vec<String>> {
            let mut changed = false;
            let v: Vec<String> = toks
                .iter()
                .enumerate()
                .map(|(i, t)| match (i > 0).then(|| f(t)).flatten() {
                    Some(n) if n != *t => {
                        changed = true;
                        n
                    }
                    _ => t.clone(),
                })
                .collect();
            changed.then_some(v)
        };
        // 在别的目录里写的相对路径 → 绝对路径
        if cwd != home {
            out.extend(rewrite(&|t: &str| {
                (!t.starts_with(['/', '-', '~']) && (t.contains('.') || t.contains('/')))
                    .then(|| shell::resolve_path(&cwd, &home, t))
            }));
        }
        // 绝对路径/相对路径 → 家目录下的相对写法
        out.extend(rewrite(&|t: &str| {
            if t.starts_with('-') {
                return None;
            }
            let rooted = t.starts_with('/') || t.starts_with('~');
            if !rooted && !(cwd != home && (t.contains('.') || t.contains('/'))) {
                return None;
            }
            let abs = shell::resolve_path(&cwd, &home, t);
            abs.strip_prefix(&format!("{home}/")).map(String::from)
        }));
        out
    }

    /// 提示符里的用户名和主机名。
    fn user_host(&self) -> (String, String) {
        let p = self.prompt_raw();
        let p = p.trim_start_matches('[');
        if let Some((u, rest)) = p.split_once('@') {
            let host: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '-' || *c == '.' || *c == '_')
                .collect();
            if !u.is_empty() && !u.contains(' ') && !host.is_empty() {
                return (u.to_string(), host);
            }
        }
        ("oncall".into(), "localhost".into())
    }

    fn home(&self) -> String {
        let (u, _) = self.user_host();
        if u == "root" {
            "/root".into()
        } else {
            format!("/home/{u}")
        }
    }

    fn cwd(&self) -> String {
        self.cwds
            .get(&self.context)
            .cloned()
            .unwrap_or_else(|| self.home())
    }

    fn var(&self, name: &str) -> Option<String> {
        let (user, host) = self.user_host();
        Some(match name {
            "?" => self.status.to_string(),
            "HOME" => self.home(),
            "USER" | "LOGNAME" => user,
            "HOSTNAME" => host,
            "PWD" => self.cwd(),
            "OLDPWD" => self.oldpwd.get(&self.context).cloned()?,
            "SHELL" => "/bin/bash".into(),
            "TERM" => "xterm-256color".into(),
            "LANG" => "en_US.UTF-8".into(),
            "PATH" => "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin".into(),
            "$" => (4000 + self.context.len() * 131).to_string(),
            _ => return self.env.get(name).cloned(),
        })
    }

    fn env_list(&self) -> Vec<(String, String)> {
        let mut v: Vec<(String, String)> = [
            "HOME", "HOSTNAME", "LANG", "LOGNAME", "OLDPWD", "PATH", "PWD", "SHELL", "TERM", "USER",
        ]
        .iter()
        .filter_map(|k| self.var(k).map(|v| (k.to_string(), v)))
        .collect();
        v.extend(self.env.iter().map(|(k, v)| (k.clone(), v.clone())));
        v.sort();
        v
    }

    /// `$VAR`、`${VAR}`、`$?`；单引号里的不展开。
    fn expand_vars(&self, line: &str) -> String {
        if !line.contains('$') {
            return line.to_string();
        }
        let c: Vec<char> = line.chars().collect();
        let mut out = String::new();
        let (mut single, mut double) = (false, false);
        let mut i = 0;
        while i < c.len() {
            let ch = c[i];
            if ch == '\\' && !single && i + 1 < c.len() {
                // \$ 是字面的 $
                if c[i + 1] != '$' {
                    out.push(ch);
                }
                out.push(c[i + 1]);
                i += 2;
                continue;
            }
            if ch == '\'' && !double {
                single = !single;
            } else if ch == '"' && !single {
                double = !double;
            }
            if ch != '$' || single {
                out.push(ch);
                i += 1;
                continue;
            }
            let next = c.get(i + 1).copied();
            let (name, len) = match next {
                Some('?') | Some('$') => (next.unwrap().to_string(), 2),
                Some('{') => match c[i + 2..].iter().position(|&x| x == '}') {
                    Some(e) => (c[i + 2..i + 2 + e].iter().collect(), e + 3),
                    None => {
                        out.push(ch);
                        i += 1;
                        continue;
                    }
                },
                Some(d) if d.is_ascii_digit() => (d.to_string(), 2),
                Some(a) if a.is_ascii_alphabetic() || a == '_' => {
                    let mut j = i + 1;
                    while j < c.len() && (c[j].is_ascii_alphanumeric() || c[j] == '_') {
                        j += 1;
                    }
                    (c[i + 1..j].iter().collect(), j - i)
                }
                _ => {
                    out.push(ch);
                    i += 1;
                    continue;
                }
            };
            out.push_str(&self.var(&name).unwrap_or_default());
            i += len;
        }
        out
    }

    // ------------------------------------------------------------ 自动补全

    pub fn complete(&mut self, line: &str) -> Vec<String> {
        if self.is_sql() {
            return self.complete_simple(line);
        }
        // 只补全最后一段（`|`、`&&`、`;` 后面的部分）
        let (at, after_pipe) = shell::last_segment(line);
        let (head, seg) = line.split_at(at);
        let body = seg.trim_start();
        let lead = &seg[..seg.len() - body.len()];
        let mut out = self.complete_simple(body);
        if !body.contains(' ') {
            if after_pipe {
                out.retain(|c| shell::FILTERS.contains(&c.as_str()) || self.knows(c));
                out.extend(
                    shell::FILTERS
                        .iter()
                        .filter(|f| f.starts_with(body) && **f != body)
                        .map(|f| f.to_string()),
                );
            } else {
                out.extend(
                    SHELL_COMPLETE
                        .iter()
                        .filter(|f| f.starts_with(body) && **f != body)
                        .map(|f| f.to_string()),
                );
            }
        } else if let Some(arg) = body.strip_prefix("cd ") {
            // cd 补全目录
            let (cwd, home) = (self.cwd(), self.home());
            let (dir_part, _) = arg
                .rsplit_once('/')
                .map(|(d, f)| (format!("{d}/"), f))
                .unwrap_or((String::new(), arg));
            let base = shell::resolve_path(
                &cwd,
                &home,
                if dir_part.is_empty() { "." } else { &dir_part },
            );
            for k in self.child_entries(&base) {
                let full = shell::resolve_path(&base, &home, &k);
                if self.known_dir(&full) {
                    let cand = format!("cd {dir_part}{k}/");
                    if cand.starts_with(body) && cand != body {
                        out.push(cand);
                    }
                }
            }
        }
        let mut seen = std::collections::HashSet::new();
        out.retain(|c| seen.insert(c.clone()));
        out.into_iter()
            .map(|c| format!("{head}{lead}{c}"))
            .collect()
    }

    fn complete_simple(&mut self, line: &str) -> Vec<String> {
        let ci = self.is_sql();
        let norm = |s: &str| if ci { s.to_lowercase() } else { s.to_string() };
        let input = norm(line.trim_start());
        let sc = self.sc.clone();
        let mut out: Vec<String> = Vec::new();

        for cmd in &sc.commands {
            if !self.visible(cmd) || cmd.hidden {
                continue;
            }
            for pat in &cmd.patterns {
                let prefix = pat.literal_prefix();
                let names = pat.arg_names();
                let arg_completion = (names.len() == 1)
                    .then(|| cmd.args.iter().find(|a| a.name == names[0]))
                    .flatten()
                    .and_then(|a| a.complete.as_ref());
                match arg_completion {
                    // 已经敲完固定部分，补全参数候选
                    Some(e) if input.starts_with(&norm(&prefix)) => {
                        if let Value::List(items) = self.ev(e, &Vec::new()) {
                            for it in items.iter().take(60) {
                                out.push(format!("{prefix}{it}"));
                            }
                        }
                    }
                    _ => {
                        if prefix.trim().is_empty() {
                            continue;
                        }
                        out.push(prefix);
                    }
                }
            }
        }
        let mut builtins: Vec<&str> = BUILTIN_CMDS.to_vec();
        if sc
            .contexts
            .get(&self.context)
            .and_then(|c| c.exit_to.as_ref())
            .is_some()
        {
            builtins.push("exit");
        }
        out.extend(builtins.iter().map(|s| s.to_string()));

        let mut seen = std::collections::HashSet::new();
        out.retain(|c| {
            let n = norm(c);
            n.starts_with(&input) && n != input && seen.insert(n)
        });
        out.truncate(60);
        out
    }

    // ------------------------------------------------------------ 结算

    pub fn report(&mut self) -> Option<Report> {
        let ended = self.ended.as_ref()?;
        let (id, end_minute) = (ended.id.clone(), ended.minute);
        let sc = self.sc.clone();
        let ending = sc.endings.iter().find(|e| e.def.id == id)?;
        let comment = self.render(&ending.comment, &Vec::new());
        let loss = self.ev(&sc.loss, &Vec::new()).as_num().unwrap_or(0.0);
        let r = &sc.src.rank;
        let to = (r.start + ending.def.rank).clamp(r.min, r.max);
        let stats = sc
            .stats
            .iter()
            .map(|(label, t)| StatItem {
                label: label.clone(),
                value: self.render(t, &Vec::new()),
            })
            .collect();
        let clues = sc
            .src
            .clues
            .iter()
            .map(|(cid, c)| ClueItem {
                id: cid.clone(),
                title: c.title.clone(),
                detail: c.detail.clone(),
                found_at: self
                    .clues
                    .iter()
                    .find(|(x, _)| x == cid)
                    .map(|(_, m)| self.clock_at(*m)),
            })
            .collect();
        Some(Report {
            scenario_id: sc.src.id.clone(),
            scenario_title: sc.src.title.clone(),
            ending_id: id,
            title: ending.def.title.clone(),
            badge: ending.def.badge.clone(),
            comment,
            good: ending.def.good,
            rank_from: format!("{}{}", r.prefix, r.start),
            rank_to: format!("{}{}", r.prefix, to),
            rank_delta: to - r.start,
            start_clock: self.clock_at_offset(-(sc.src.clock.already_elapsed as i64)),
            end_clock: self.clock_at(end_minute),
            duration_minutes: end_minute + sc.src.clock.already_elapsed,
            loss,
            loss_text: format!("¥{}", commas(loss)),
            clues_found: self.clues.len() as u32,
            clues_total: sc.src.clues.len() as u32,
            clues,
            timeline: self.timeline.clone(),
            stats,
            commands_run: self.commands_run,
            mode: self.mode.as_str().into(),
            seed: self.seed,
        })
    }
}

impl Env for Game {
    fn lookup(&self, name: &str) -> Option<Value> {
        match name {
            "minute" => Some(Value::Num(self.minute as f64)),
            "clock" => Some(Value::Str(self.clock())),
            "hour" => {
                let t = (self.sc.start_minute_of_day + self.minute) % 1440;
                Some(Value::Num(t as f64 / 60.0))
            }
            "mode" => Some(Value::Str(self.mode.as_str().into())),
            _ => self.vals.get(name).cloned(),
        }
    }

    fn call_host(&mut self, name: &str, a: &[Value]) -> Result<Value, String> {
        let num = |i: usize| {
            a.get(i)
                .ok_or(format!("{name} 缺少参数"))
                .and_then(|v| v.as_num())
        };
        let s = |i: usize| {
            a.get(i)
                .map(|v| v.to_string())
                .ok_or(format!("{name} 缺少参数"))
        };
        Ok(match name {
            "noise" => {
                let amp = num(0)?;
                Value::Num(self.rng.range(-amp, amp))
            }
            "rand" => Value::Num(self.rng.range(num(0)?, num(1)?)),
            "rand_int" => Value::Num(self.rng.int(num(0)? as i64, num(1)? as i64) as f64),
            "chance" => Value::Bool(self.rng.next_f64() < num(0)?),
            "did" => {
                let t = s(0)?;
                Value::Bool(self.tags.iter().any(|(x, _)| *x == t))
            }
            "count" => {
                let t = s(0)?;
                Value::Num(self.tags.iter().filter(|(x, _)| *x == t).count() as f64)
            }
            "since" => {
                let t = s(0)?;
                match self.tags.iter().rev().find(|(x, _)| *x == t) {
                    Some((_, m)) => Value::Num((self.minute - m) as f64),
                    None => Value::Num(99_999.0),
                }
            }
            "found" => {
                let c = s(0)?;
                Value::Bool(self.clues.iter().any(|(x, _)| *x == c))
            }
            _ => return Err(format!("未知函数 '{name}'")),
        })
    }
}
