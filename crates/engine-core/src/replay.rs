//! 通关录像：用来做回归测试，保证改规则不会悄悄破坏某条路线。
//!
//! ```text
//! # expect: root_cause_hunter    必填，期望的结局 id
//! # seed: 1                      可选，默认 1
//! # mode: review                 可选，review（默认）或 oncall
//! mysql -h prod-mysql-01 -uroot -p
//! SHOW FULL PROCESSLIST;
//! @wait 5                        让时间前进 5 分钟
//! ```

use crate::game::{Game, Mode};
use crate::types::{ExecResult, TickResult};

#[derive(Debug, Clone)]
pub enum Step {
    Exec(String),
    Wait(u32),
}

#[derive(Debug, Clone)]
pub struct Script {
    pub expect: String,
    pub seed: u64,
    pub mode: Mode,
    pub steps: Vec<Step>,
}

pub enum Event<'a> {
    /// (命令, 执行前的时钟, 执行前的提示符, 结果)
    Exec(&'a str, &'a str, &'a str, &'a ExecResult),
    Tick(&'a TickResult),
}

impl Script {
    pub fn parse(text: &str) -> Result<Script, String> {
        let header = |k: &str| {
            text.lines()
                .filter_map(|l| l.trim().strip_prefix('#'))
                .filter_map(|l| l.trim().strip_prefix(k))
                .filter_map(|v| v.trim_start().strip_prefix(':'))
                .map(|v| v.trim().to_string())
                .next()
        };
        let expect = header("expect").ok_or("缺少 `# expect: <结局 id>`")?;
        let seed = match header("seed") {
            Some(s) => s.parse().map_err(|_| format!("seed 不是数字：{s}"))?,
            None => 1,
        };
        let mode = match header("mode") {
            Some(m) => Mode::parse(&m).ok_or(format!("未知模式：{m}"))?,
            None => Mode::Review,
        };
        let mut steps = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(n) = line.strip_prefix("@wait") {
                let n = n
                    .trim()
                    .parse()
                    .map_err(|_| format!("@wait 后面要跟数字：{line}"))?;
                steps.push(Step::Wait(n));
            } else {
                steps.push(Step::Exec(line.to_string()));
            }
        }
        Ok(Script {
            expect,
            seed,
            mode,
            steps,
        })
    }

    /// 执行录像；录像结束还没结算的话让时间流逝到结束。返回实际结局 id。
    pub fn run(&self, g: &mut Game, on: &mut dyn FnMut(&Game, Event)) -> String {
        for step in &self.steps {
            if g.is_ended() {
                break;
            }
            match step {
                Step::Wait(n) => {
                    for _ in 0..*n {
                        let r = g.tick();
                        on(g, Event::Tick(&r));
                    }
                }
                Step::Exec(line) => {
                    let (clock, prompt) = (g.clock(), g.prompt());
                    let r = g.exec(line);
                    on(g, Event::Exec(line, &clock, &prompt, &r));
                    if g.mode() == Mode::Oncall {
                        for _ in 0..r.busy {
                            let r = g.tick();
                            on(g, Event::Tick(&r));
                        }
                    }
                }
            }
        }
        while !g.is_ended() {
            let r = g.tick();
            on(g, Event::Tick(&r));
        }
        g.ending_id().unwrap_or_default().to_string()
    }
}
