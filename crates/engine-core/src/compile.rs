//! 把反序列化后的剧本编译成可执行结构，同时做语义校验
//! （JSON Schema 管不到的部分：变量是否存在、引用的 id 是否存在、表达式能否解析……）。

use crate::expr::{self, Expr, HOST_FUNCS, PURE_FUNCS};
use crate::model::*;
use crate::pattern::Pattern;
use crate::template::Template;
use indexmap::IndexMap;
use std::collections::HashSet;
use std::rc::Rc;

/// 引擎内置的只读变量。
pub const BUILTINS: &[&str] = &["minute", "clock", "hour", "mode"];

#[derive(Debug, Clone)]
pub enum CEffect {
    Set(Vec<(String, Expr)>),
    Add(Vec<(String, Expr)>),
    Tag(String),
    Clue(String),
    Chat {
        from: String,
        text: Template,
    },
    Alert {
        level: AlertLevel,
        text: Template,
    },
    After {
        delay: u32,
        effects: Rc<Vec<CEffect>>,
    },
    When(Expr, Vec<CEffect>),
    Skip(u32),
    Finish(Option<String>),
}

#[derive(Debug)]
pub struct CRule {
    pub when: Option<Expr>,
    pub every: Option<u32>,
    pub effects: Vec<CEffect>,
}

#[derive(Debug)]
pub struct CEvent {
    pub at: Option<u32>,
    pub when: Option<Expr>,
    pub once: bool,
    pub cooldown: u32,
    pub effects: Vec<CEffect>,
}

#[derive(Debug)]
pub struct CPanel {
    pub def: Panel,
    pub value: Expr,
}

#[derive(Debug)]
pub struct CContext {
    pub prompt: Template,
    pub sql: bool,
    pub exit_to: Option<String>,
    pub exit_output: Option<Template>,
}

#[derive(Debug)]
pub struct CVariant {
    pub when: Option<Expr>,
    pub output: Option<Template>,
    pub effects: Vec<CEffect>,
    pub tag: Option<String>,
    pub clue: Option<String>,
    pub enter: Option<String>,
    pub duration: u32,
}

#[derive(Debug)]
pub struct CArg {
    pub name: String,
    pub kind: ArgKind,
    pub complete: Option<Expr>,
}

#[derive(Debug)]
pub struct CCommand {
    pub name: String,
    pub patterns: Vec<Pattern>,
    /// None 表示任意上下文。
    pub context: Option<String>,
    pub help: Option<String>,
    pub hidden: bool,
    pub usage: Option<Template>,
    pub args: Vec<CArg>,
    pub requires: Option<(Expr, Template)>,
    pub tag: Option<String>,
    pub clue: Option<String>,
    pub variants: Vec<CVariant>,
}

#[derive(Debug)]
pub struct CEnding {
    pub def: Ending,
    pub when: Option<Expr>,
    pub comment: Template,
}

#[derive(Debug)]
pub struct Compiled {
    pub src: Scenario,
    pub start_minute_of_day: u32,
    pub derived: Vec<(String, Expr)>,
    pub rules: Vec<CRule>,
    pub events: Vec<CEvent>,
    pub panels: Vec<CPanel>,
    pub contexts: IndexMap<String, CContext>,
    pub commands: Vec<CCommand>,
    pub finish: Vec<(Expr, Option<String>)>,
    pub endings: Vec<CEnding>,
    pub intro: Template,
    pub loss: Expr,
    pub stats: Vec<(String, Template)>,
    pub fallback: Vec<Template>,
}

struct Checker<'a> {
    sc: &'a Scenario,
    errors: Vec<String>,
    names: HashSet<String>,
    produced_tags: HashSet<String>,
    /// (位置, 标签) —— 所有 did/count/since 的引用，最后统一检查。
    used_tags: Vec<(String, String)>,
}

impl<'a> Checker<'a> {
    fn err(&mut self, path: &str, msg: impl AsRef<str>) {
        self.errors.push(format!("{path}: {}", msg.as_ref()));
    }

    fn check_expr(&mut self, e: &Expr, path: &str, locals: &[&str]) {
        let mut ids = Vec::new();
        e.idents(&mut ids);
        for id in ids {
            if !self.names.contains(id) && !locals.contains(&id) {
                self.err(path, format!("未知变量 '{id}'"));
            }
        }
        let mut calls = Vec::new();
        e.calls(&mut calls);
        for (f, lit) in calls {
            if !PURE_FUNCS.contains(&f) && !HOST_FUNCS.contains(&f) {
                self.err(path, format!("未知函数 '{f}'"));
                continue;
            }
            match (f, lit) {
                ("did" | "count" | "since", Some(t)) => {
                    self.used_tags.push((path.to_string(), t.to_string()))
                }
                ("did" | "count" | "since", None) => {
                    self.err(path, format!("{f}() 的参数必须是字符串字面量"))
                }
                ("found", Some(c)) if !self.sc.clues.contains_key(c) => {
                    self.err(path, format!("found('{c}') 引用了不存在的线索"))
                }
                _ => {}
            }
        }
    }

    fn expr(&mut self, src: &str, path: &str, locals: &[&str]) -> Expr {
        match expr::parse(src) {
            Ok(e) => {
                self.check_expr(&e, path, locals);
                e
            }
            Err(m) => {
                self.err(path, format!("表达式 `{src}` 解析失败：{m}"));
                Expr::Lit(crate::value::Value::Num(0.0))
            }
        }
    }

    fn template(&mut self, src: &str, path: &str, locals: &[&str]) -> Template {
        match Template::parse(src) {
            Ok(t) => {
                let mut found = Vec::new();
                t.visit(&mut |e, scope| found.push((e.clone(), scope.to_vec())));
                for (e, scope) in found {
                    let mut l: Vec<&str> = locals.to_vec();
                    l.extend(scope.iter().copied());
                    self.check_expr(&e, path, &l);
                }
                t
            }
            Err(m) => {
                self.err(path, format!("模板解析失败：{m}"));
                Template::default()
            }
        }
    }

    fn effects(&mut self, list: &[Effect], path: &str, locals: &[&str]) -> Vec<CEffect> {
        let mut out = Vec::new();
        for (i, e) in list.iter().enumerate() {
            out.extend(self.effect(e, &format!("{path}[{i}]"), locals));
        }
        out
    }

    fn assigns(
        &mut self,
        m: &IndexMap<String, ExprSrc>,
        path: &str,
        locals: &[&str],
        allow_flags: bool,
    ) -> Vec<(String, Expr)> {
        let mut v = Vec::new();
        for (k, src) in m {
            let is_var = self.sc.state.contains_key(k);
            let is_flag = self.sc.flags.contains_key(k);
            if !(is_var || (allow_flags && is_flag)) {
                if is_flag {
                    self.err(path, format!("'{k}' 是布尔变量，不能用 add"));
                } else if self.sc.derived.contains_key(k) {
                    self.err(path, format!("'{k}' 是派生指标，只读"));
                } else {
                    self.err(path, format!("未知状态变量 '{k}'"));
                }
            }
            let e = self.expr(&src.0, &format!("{path}.{k}"), locals);
            v.push((k.clone(), e));
        }
        v
    }

    fn effect(&mut self, e: &Effect, path: &str, locals: &[&str]) -> Vec<CEffect> {
        let mut out = Vec::new();
        if let Some(m) = &e.set {
            out.push(CEffect::Set(self.assigns(
                m,
                &format!("{path}.set"),
                locals,
                true,
            )));
        }
        if let Some(m) = &e.add {
            out.push(CEffect::Add(self.assigns(
                m,
                &format!("{path}.add"),
                locals,
                false,
            )));
        }
        if let Some(t) = &e.tag {
            self.produced_tags.insert(t.clone());
            out.push(CEffect::Tag(t.clone()));
        }
        if let Some(c) = &e.clue {
            if !self.sc.clues.contains_key(c) {
                self.err(path, format!("未知线索 '{c}'"));
            }
            out.push(CEffect::Clue(c.clone()));
        }
        if let Some(c) = &e.chat {
            out.push(self.chat(c, &format!("{path}.chat"), locals));
        }
        if let Some(a) = &e.alert {
            let text = self.template(&a.text, &format!("{path}.alert"), locals);
            out.push(CEffect::Alert {
                level: a.level,
                text,
            });
        }
        match (e.after, &e.then) {
            (Some(delay), Some(then)) => {
                let inner = self.effects(then, &format!("{path}.do"), locals);
                out.push(CEffect::After {
                    delay,
                    effects: Rc::new(inner),
                });
            }
            (Some(_), None) => self.err(path, "after 需要配合 do 使用"),
            (None, Some(then)) => {
                if e.when.is_none() {
                    self.err(path, "嵌套的 do 需要配合 after 或 when 使用");
                }
                out.extend(self.effects(then, &format!("{path}.do"), locals));
            }
            (None, None) => {}
        }
        if let Some(n) = e.skip {
            out.push(CEffect::Skip(n));
        }
        if let Some(f) = &e.finish {
            match f {
                FinishTarget::Judge(true) => out.push(CEffect::Finish(None)),
                FinishTarget::Judge(false) => {}
                FinishTarget::Ending(id) => {
                    self.check_ending_ref(id, path);
                    out.push(CEffect::Finish(Some(id.clone())));
                }
            }
        }
        if out.is_empty() {
            self.err(path, "空效果");
        }
        match &e.when {
            Some(w) => {
                let cond = self.expr(&w.0, &format!("{path}.when"), locals);
                vec![CEffect::When(cond, out)]
            }
            None => out,
        }
    }

    fn chat(&mut self, c: &ChatMsg, path: &str, locals: &[&str]) -> CEffect {
        if c.from != "me" && c.from != "system" && !self.sc.chat.people.contains_key(&c.from) {
            self.err(path, format!("未知发送者 '{}'", c.from));
        }
        let text = self.template(&c.text, path, locals);
        let msg = CEffect::Chat {
            from: c.from.clone(),
            text,
        };
        if c.delay > 0 {
            CEffect::After {
                delay: c.delay,
                effects: Rc::new(vec![msg]),
            }
        } else {
            msg
        }
    }

    fn check_ending_ref(&mut self, id: &str, path: &str) {
        if !self.sc.endings.iter().any(|e| e.id == id) {
            self.err(path, format!("未知结局 '{id}'"));
        }
    }

    fn check_context(&mut self, ctx: &str, path: &str) {
        if !self.sc.contexts.contains_key(ctx) {
            self.err(path, format!("未知上下文 '{ctx}'"));
        }
    }
}

fn parse_hhmm(s: &str) -> Option<u32> {
    let (h, m) = s.split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

pub fn compile(sc: Scenario) -> Result<Compiled, Vec<String>> {
    let mut ck = Checker {
        sc: &sc,
        errors: Vec::new(),
        names: HashSet::new(),
        produced_tags: HashSet::new(),
        used_tags: Vec::new(),
    };

    if sc.schema_version != 1 {
        ck.err("schema_version", "目前只支持 1");
    }
    let start = parse_hhmm(&sc.clock.start).unwrap_or_else(|| {
        ck.err("clock.start", "格式应为 HH:MM");
        0
    });
    if sc.clock.max_minutes == 0 {
        ck.err("clock.max_minutes", "必须大于 0");
    }
    if !(1..=5).contains(&sc.difficulty) {
        ck.err("difficulty", "必须是 1 到 5");
    }
    if let Some(t) = &sc.teaser {
        if t.notifications.is_empty() || t.notifications.len() > 4 {
            ck.err("teaser.notifications", "需要 1 到 4 条");
        }
    }
    if let Err(e) = crate::model::avatar_kind(&sc.chat.me_avatar) {
        ck.err("chat.me_avatar", e);
    }
    for (id, p) in &sc.chat.people {
        if let Err(e) = crate::model::avatar_kind(&p.avatar) {
            ck.err(&format!("chat.people.{id}.avatar"), e);
        }
    }

    // 名字表
    let mut seen = HashSet::new();
    for b in BUILTINS {
        seen.insert(b.to_string());
    }
    let all_names = sc
        .state
        .keys()
        .map(|k| ("state", k))
        .chain(sc.flags.keys().map(|k| ("flags", k)))
        .chain(sc.derived.keys().map(|k| ("derived", k)));
    for (sect, k) in all_names {
        if !seen.insert(k.clone()) {
            ck.err(&format!("{sect}.{k}"), "名字重复或与内置变量冲突");
        }
        if PURE_FUNCS.contains(&k.as_str()) || HOST_FUNCS.contains(&k.as_str()) {
            ck.err(&format!("{sect}.{k}"), "名字与内置函数冲突");
        }
    }
    for (k, v) in &sc.state {
        if let (Some(lo), Some(hi)) = (v.min, v.max) {
            if lo > hi {
                ck.err(&format!("state.{k}"), "min 大于 max");
            }
        }
    }
    for b in BUILTINS {
        ck.names.insert(b.to_string());
    }
    for k in sc.state.keys().chain(sc.flags.keys()) {
        ck.names.insert(k.clone());
    }

    // 派生指标只能引用它之前的派生指标
    let mut derived = Vec::new();
    for (k, src) in &sc.derived {
        let e = ck.expr(&src.0, &format!("derived.{k}"), &[]);
        derived.push((k.clone(), e));
        ck.names.insert(k.clone());
    }

    let intro = ck.template(&sc.intro, "intro", &[]);

    let rules = sc
        .rules
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let p = format!("rules[{i}]({})", r.id);
            if r.every == Some(0) {
                ck.err(&p, "every 必须大于 0");
            }
            CRule {
                when: r
                    .when
                    .as_ref()
                    .map(|w| ck.expr(&w.0, &format!("{p}.when"), &[])),
                every: r.every,
                effects: ck.effects(&r.effects, &format!("{p}.do"), &[]),
            }
        })
        .collect();

    let events = sc
        .events
        .iter()
        .enumerate()
        .map(|(i, ev)| {
            let p = format!(
                "events[{i}]{}",
                ev.id.as_ref().map(|s| format!("({s})")).unwrap_or_default()
            );
            if ev.at.is_none() && ev.when.is_none() {
                ck.err(&p, "需要 at 或 when");
            }
            let mut effects = Vec::new();
            if let Some(c) = &ev.chat {
                effects.push(ck.chat(c, &format!("{p}.chat"), &[]));
            }
            if let Some(a) = &ev.alert {
                let text = ck.template(&a.text, &format!("{p}.alert"), &[]);
                effects.push(CEffect::Alert {
                    level: a.level,
                    text,
                });
            }
            effects.extend(ck.effects(&ev.effects, &format!("{p}.do"), &[]));
            if effects.is_empty() {
                ck.err(&p, "事件没有任何效果");
            }
            CEvent {
                at: ev.at,
                when: ev
                    .when
                    .as_ref()
                    .map(|w| ck.expr(&w.0, &format!("{p}.when"), &[])),
                once: ev.once,
                cooldown: ev.cooldown.unwrap_or(1).max(1),
                effects,
            }
        })
        .collect();

    let panels = sc
        .monitor
        .iter()
        .map(|p| CPanel {
            value: ck.expr(&p.value.0, &format!("monitor.{}", p.id), &[]),
            def: p.clone(),
        })
        .collect();

    if sc.contexts.is_empty() {
        ck.err("contexts", "至少需要一个上下文");
    }
    let mut contexts = IndexMap::new();
    for (k, c) in &sc.contexts {
        let p = format!("contexts.{k}");
        if let Some(to) = &c.exit_to {
            ck.check_context(to, &p);
        }
        contexts.insert(
            k.clone(),
            CContext {
                prompt: ck.template(&c.prompt, &format!("{p}.prompt"), &[]),
                sql: c.sql,
                exit_to: c.exit_to.clone(),
                exit_output: c.exit_output.as_ref().map(|t| ck.template(t, &p, &[])),
            },
        );
    }
    let default_ctx = sc.contexts.keys().next().cloned().unwrap_or_default();

    let mut commands = Vec::new();
    for (i, c) in sc.commands.iter().enumerate() {
        let p = format!("commands[{i}]({})", c.name);
        let mut patterns = Vec::new();
        for src in std::iter::once(&c.name).chain(&c.aliases) {
            match Pattern::parse(src) {
                Ok(pat) => {
                    for a in pat.arg_names() {
                        if !c.args.contains_key(a) {
                            ck.err(
                                &p,
                                format!("模式 '{src}' 中的参数 {{{a}}} 没有在 args 里定义"),
                            );
                        }
                    }
                    patterns.push(pat);
                }
                Err(m) => ck.err(&p, m),
            }
        }
        let context = match c.context.as_deref() {
            Some("*") => None,
            Some(ctx) => {
                ck.check_context(ctx, &p);
                Some(ctx.to_string())
            }
            None => Some(default_ctx.clone()),
        };
        let mut locals: Vec<&str> = vec!["input"];
        locals.extend(c.args.keys().map(|s| s.as_str()));

        let args = c
            .args
            .iter()
            .map(|(name, a)| CArg {
                name: name.clone(),
                kind: a.kind,
                complete: a
                    .complete
                    .as_ref()
                    .map(|e| ck.expr(&e.0, &format!("{p}.args.{name}"), &[])),
            })
            .collect();

        for t in [&c.tag].into_iter().flatten() {
            ck.produced_tags.insert(t.clone());
        }
        if let Some(cl) = &c.clue {
            if !sc.clues.contains_key(cl) {
                ck.err(&p, format!("未知线索 '{cl}'"));
            }
        }
        if let Some(e) = &c.enter {
            ck.check_context(e, &p);
        }

        let mut variants = Vec::new();
        for (j, v) in c.variants.iter().enumerate() {
            let vp = format!("{p}.variants[{j}]");
            if let Some(t) = &v.tag {
                ck.produced_tags.insert(t.clone());
            }
            if let Some(cl) = &v.clue {
                if !sc.clues.contains_key(cl) {
                    ck.err(&vp, format!("未知线索 '{cl}'"));
                }
            }
            if let Some(e) = &v.enter {
                ck.check_context(e, &vp);
            }
            variants.push(CVariant {
                when: Some(ck.expr(&v.when.0, &format!("{vp}.when"), &locals)),
                output: v
                    .output
                    .as_ref()
                    .map(|t| ck.template(t, &format!("{vp}.output"), &locals)),
                effects: ck.effects(&v.effects, &format!("{vp}.do"), &locals),
                tag: v.tag.clone(),
                clue: v.clue.clone(),
                enter: v.enter.clone(),
                duration: v.duration.unwrap_or(0),
            });
        }
        variants.push(CVariant {
            when: None,
            output: c
                .output
                .as_ref()
                .map(|t| ck.template(t, &format!("{p}.output"), &locals)),
            effects: ck.effects(&c.effects, &format!("{p}.do"), &locals),
            tag: c.tag.clone(),
            clue: c.clue.clone(),
            enter: c.enter.clone(),
            duration: c.duration.unwrap_or(0),
        });

        commands.push(CCommand {
            name: c.name.clone(),
            patterns,
            context,
            help: c.help.clone(),
            hidden: c.hidden,
            usage: c
                .usage
                .as_ref()
                .map(|t| ck.template(t, &format!("{p}.usage"), &locals)),
            args,
            requires: c.requires.as_ref().map(|r| {
                (
                    ck.expr(&r.when.0, &format!("{p}.requires.when"), &locals),
                    ck.template(&r.otherwise, &format!("{p}.requires.else"), &locals),
                )
            }),
            tag: None,
            clue: None,
            variants,
        });
    }

    let finish = sc
        .finish
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let p = format!("finish[{i}]");
            if let Some(id) = &f.ending {
                ck.check_ending_ref(id, &p);
            }
            (
                ck.expr(&f.when.0, &format!("{p}.when"), &[]),
                f.ending.clone(),
            )
        })
        .collect();

    if sc.endings.is_empty() {
        ck.err("endings", "至少需要一个结局");
    } else {
        if sc.endings.last().unwrap().when.is_some() {
            ck.err("endings", "最后一个结局不能有 when（作为兜底）");
        }
        for e in &sc.endings[..sc.endings.len() - 1] {
            if e.when.is_none() {
                ck.err(
                    &format!("endings({})", e.id),
                    "只有最后一个结局可以省略 when",
                );
            }
        }
    }
    let mut ending_ids = HashSet::new();
    let endings = sc
        .endings
        .iter()
        .map(|e| {
            let p = format!("endings({})", e.id);
            if !ending_ids.insert(e.id.clone()) {
                ck.err(&p, "结局 id 重复");
            }
            CEnding {
                when: e
                    .when
                    .as_ref()
                    .map(|w| ck.expr(&w.0, &format!("{p}.when"), &[])),
                comment: ck.template(&e.comment, &format!("{p}.comment"), &[]),
                def: e.clone(),
            }
        })
        .collect();

    let loss = ck.expr(&sc.report.loss.0, "report.loss", &[]);
    let stats = sc
        .report
        .stats
        .iter()
        .map(|s| {
            (
                s.label.clone(),
                ck.template(&s.value, &format!("report.stats({})", s.label), &[]),
            )
        })
        .collect();
    let fallback = sc
        .fallback
        .iter()
        .enumerate()
        .map(|(i, t)| ck.template(t, &format!("fallback[{i}]"), &["input", "cmd"]))
        .collect();

    for (path, t) in std::mem::take(&mut ck.used_tags) {
        if !ck.produced_tags.contains(&t) {
            ck.err(&path, format!("标签 '{t}' 没有任何命令或效果会产生"));
        }
    }

    if !ck.errors.is_empty() {
        return Err(ck.errors);
    }
    drop(ck);
    Ok(Compiled {
        start_minute_of_day: start,
        derived,
        rules,
        events,
        panels,
        contexts,
        commands,
        finish,
        endings,
        intro,
        loss,
        stats,
        fallback,
        src: sc,
    })
}
