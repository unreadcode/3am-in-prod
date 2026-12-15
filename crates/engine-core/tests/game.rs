//! 引擎运行时行为测试（用一个迷你剧本）。

use engine_core::{Game, Mode, Notice};

const MINI: &str = r#"
schema_version: 1
id: mini
title: 迷你关卡
clock: { start: "23:58", max_minutes: 30, already_elapsed: 5 }
intro: "cpu={{cpu}}"
chat:
  group: 测试群
  people:
    boss: { name: 老板, avatar: "👔" }
state:
  cpu: { init: 90, min: 0, max: 100 }
  replicas: { init: 2 }
  loss: { init: 0 }
flags:
  repaired: false
derived:
  bad: cpu > 50
rules:
  - id: heat
    when: "!repaired"
    do: [{ add: { cpu: 5, loss: 100 } }]
  - id: cool
    when: repaired
    do: [{ add: { cpu: -30 } }]
events:
  - at: 0
    chat: { from: boss, text: "开局 {{clock}}" }
  - at: 2
    chat: { from: boss, text: "第二分钟" }
  - id: delayed
    when: repaired
    chat: { from: boss, text: "修好了？", delay: 2 }
monitor:
  - { id: cpu, label: CPU, value: cpu, unit: "%" }
contexts:
  sh: { prompt: "$ " }
  sql: { prompt: "sql> ", sql: true, exit_to: sh }
commands:
  - name: fix
    tag: fix
    output: "fixed"
    do: [{ set: { repaired: true } }]
  - name: scale {n}
    args: { n: { type: int } }
    output: "{{replicas}} -> {{n}}"
    do: [{ set: { replicas: n } }]
  - name: restart {svc}
    args: { svc: {} }
    usage: "用法：restart <服务>"
    duration: 3
    output: "restarting {{svc}}"
  - name: db
    enter: sql
  - name: KILL {id}
    context: sql
    args: { id: { type: int, complete: "range(100, 103)" } }
    output: "killed {{id}}"
  - name: "**"
    context: sql
    hidden: true
    output: "syntax error"
  - name: sleep
    tag: sleep
    do:
      - skip: 10
      - after: 10
        do: [{ finish: slept }]
  - name: done
    do: [{ finish: true }]
endings:
  - { id: slept, when: "did('sleep')", title: 睡了, rank: -2, comment: "zzz" }
  - { id: good, when: "repaired && !bad", title: 好, rank: 1, comment: "损失 {{money(loss)}}" }
  - { id: meh, title: 一般, comment: "嗯" }
report: { loss: loss }
fallback: ["nope: {{cmd}}"]
"#;

fn game(mode: Mode) -> Game {
    Game::from_yaml(MINI, 1, mode).unwrap_or_else(|e| panic!("{}", e.join("\n")))
}

fn chats(ns: &[Notice]) -> Vec<String> {
    ns.iter()
        .filter_map(|n| match n {
            Notice::Chat { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn start_events_and_clock_wraps_midnight() {
    let mut g = game(Mode::Oncall);
    assert_eq!(chats(&g.take_notices()), vec!["开局 23:58"]);
    g.tick();
    g.tick();
    assert_eq!(g.clock(), "00:00");
    g.tick();
    assert_eq!(g.minute(), 3);
}

#[test]
fn rules_evolve_state_with_clamp() {
    let mut g = game(Mode::Oncall);
    for _ in 0..5 {
        g.tick();
    }
    assert_eq!(g.value("cpu").unwrap().to_string(), "100");
    assert_eq!(g.value("bad").unwrap().to_string(), "true");
}

#[test]
fn bare_n_in_yaml_is_an_expression_not_false() {
    let mut g = game(Mode::Oncall);
    let r = g.exec("scale 7");
    assert_eq!(r.output, "2 -> 7");
    assert_eq!(g.value("replicas").unwrap().to_string(), "7");
}

#[test]
fn int_args_reject_non_numbers_and_show_usage() {
    let mut g = game(Mode::Oncall);
    assert!(g.exec("scale lots").output.starts_with("nope"));
    assert_eq!(g.exec("restart").output, "用法：restart <服务>");
}

#[test]
fn sudo_is_stripped_in_shell() {
    let mut g = game(Mode::Oncall);
    assert_eq!(g.exec("sudo fix").output, "fixed");
}

#[test]
fn sql_context_is_case_insensitive_and_exit_beats_catch_all() {
    let mut g = game(Mode::Oncall);
    g.exec("db");
    assert_eq!(g.prompt(), "sql> ");
    assert_eq!(g.exec("kill 101;").output, "killed 101");
    assert_eq!(g.exec("select 1").output, "syntax error");
    g.exec("exit");
    assert_eq!(g.prompt(), "$ ");
}

#[test]
fn completion() {
    let mut g = game(Mode::Oncall);
    assert!(g.complete("fi").contains(&"fix".to_string()));
    assert!(g.complete("sca").contains(&"scale ".to_string()));
    g.exec("db");
    let c = g.complete("kill ");
    assert_eq!(c, vec!["KILL 100", "KILL 101", "KILL 102"]);
    assert!(!g.complete("").iter().any(|c| c.contains("**")));
}

#[test]
fn oncall_duration_blocks_terminal() {
    let mut g = game(Mode::Oncall);
    let r = g.exec("restart api");
    assert_eq!(r.busy, 3);
    assert!(g.exec("fix").output.contains("还在执行"));
    for _ in 0..3 {
        g.tick();
    }
    assert_eq!(g.exec("fix").output, "fixed");
}

#[test]
fn review_mode_commands_advance_time() {
    let mut g = game(Mode::Review);
    g.exec("fix");
    assert_eq!(g.minute(), 1);
    g.exec("restart api");
    assert_eq!(g.minute(), 4);
    g.exec("help");
    assert_eq!(g.minute(), 4, "help 不消耗时间");
}

#[test]
fn delayed_chat_and_good_ending() {
    let mut g = game(Mode::Oncall);
    g.exec("fix");
    let mut all = Vec::new();
    for _ in 0..4 {
        all.extend(chats(&g.tick().notices));
    }
    assert!(all.contains(&"修好了？".to_string()));
    let r = g.exec("done");
    assert!(r.ended);
    let rep = g.report().unwrap();
    assert_eq!(rep.ending_id, "good");
    assert_eq!(rep.rank_from, "P7");
    assert_eq!(rep.rank_to, "P8");
    assert_eq!(rep.duration_minutes, 4 + 5, "包含醒来前已经过去的 5 分钟");
    assert_eq!(rep.start_clock, "23:53");
    assert!(rep.comment.starts_with("损失 ¥"));
    assert!(rep.timeline.iter().any(|t| t.key && t.text == "fix"));
}

#[test]
fn skip_fast_forwards_then_finishes() {
    let mut g = game(Mode::Oncall);
    let r = g.exec("sleep");
    assert!(r.ended);
    assert_eq!(g.minute(), 10);
    assert_eq!(g.ending_id(), Some("slept"));
    assert!(
        chats(&r.notices).contains(&"第二分钟".to_string()),
        "睡着时群消息照样刷屏"
    );
}

#[test]
fn timeout_ends_with_fallback_ending() {
    let mut g = game(Mode::Oncall);
    while !g.is_ended() {
        g.tick();
    }
    assert_eq!(g.minute(), 30);
    assert_eq!(g.ending_id(), Some("meh"));
    assert!(g.exec("fix").output.contains("结束"));
}

#[test]
fn validation_reports_semantic_errors() {
    let bad = MINI
        .replace("value: cpu,", "value: cpuu,")
        .replace(
            "from: boss, text: \"第二分钟\"",
            "from: ghost, text: \"第二分钟\"",
        )
        .replace("did('sleep')", "did('nap')")
        .replace("{ id: meh, title", "{ id: meh, when: cpu > 1, title");
    let errs = Game::from_yaml(&bad, 1, Mode::Oncall)
        .err()
        .expect("应当校验失败");
    let all = errs.join("\n");
    assert!(all.contains("未知变量 'cpuu'"), "{all}");
    assert!(all.contains("未知发送者 'ghost'"), "{all}");
    assert!(all.contains("标签 'nap'"), "{all}");
    assert!(all.contains("最后一个结局不能有 when"), "{all}");
}

#[test]
fn yaml_errors_are_reported() {
    assert!(Game::from_yaml("schema_version: [", 1, Mode::Oncall).is_err());
    assert!(Game::from_yaml(
        &MINI.replace("title: 迷你关卡", "title: 迷你关卡\nbogus: 1"),
        1,
        Mode::Oncall
    )
    .is_err());
}
