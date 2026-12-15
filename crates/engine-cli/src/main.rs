//! 3am —— 在终端里玩和调试「凌晨三点」关卡。
//!
//!   3am play   <scenario.yaml> [--mode review|oncall] [--seed N]
//!   3am check  <scenario.yaml>...
//!   3am replay <scenario.yaml> <solution.txt>... [-v]
//!   3am schema

use engine_core::replay::{Event as ReplayEvent, Script};
use engine_core::{Game, Mode, Notice, Report};
use std::io::{self, BufRead, Write};
use std::process::ExitCode;
use std::sync::mpsc;
use std::time::{Duration, Instant};

const RESET: &str = "\x1b[0m";
const DIM: &str = "\x1b[2m";
const BOLD: &str = "\x1b[1m";
const RED: &str = "\x1b[31m";
const GREEN: &str = "\x1b[32m";
const YELLOW: &str = "\x1b[33m";
const CYAN: &str = "\x1b[36m";
const MAGENTA: &str = "\x1b[35m";

fn usage() -> ExitCode {
    eprintln!(
        "用法：
  3am play   <scenario.yaml> [--mode review|oncall] [--seed N]   在终端里玩
  3am check  <scenario.yaml>...                                  校验剧本
  3am compile <scenario.yaml> [-o out.json]                      校验并编译成浏览器加载的 JSON
  3am replay <scenario.yaml> <solution.txt>... [-v]              回放通关录像并断言结局
  3am index  <scenario.yaml>... [-o index.json]                  生成选关页用的关卡目录
  3am schema                                                     输出剧本 JSON Schema

play 时以 : 开头的是调试命令：:state 查看全部状态，:panels 查看监控，:report 查看结算，:wait N 空等 N 分钟（录像里的 @wait 也认），:quit 退出"
    );
    ExitCode::from(2)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first() else {
        return usage();
    };
    match cmd.as_str() {
        "play" => play(&args[1..]),
        "check" => check(&args[1..]),
        "compile" => compile(&args[1..]),
        "index" => index(&args[1..]),
        "replay" => replay(&args[1..]),
        "schema" => {
            let s = engine_core::scenario_schema();
            println!("{}", serde_json::to_string_pretty(&s).unwrap());
            ExitCode::SUCCESS
        }
        _ => usage(),
    }
}

fn read(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("读取 {path} 失败：{e}"))
}

fn load_game(path: &str, seed: u64, mode: Mode) -> Result<Game, String> {
    let yaml = read(path)?;
    Game::from_yaml(&yaml, seed, mode).map_err(|errs| {
        let mut s = format!("{path} 校验失败：\n");
        for e in errs {
            s.push_str(&format!("  - {e}\n"));
        }
        s
    })
}

/// 头像引用的本地图片（assets/...）必须真的存在。
fn missing_assets(path: &str) -> Vec<String> {
    let Ok(yaml) = std::fs::read_to_string(path) else {
        return vec![];
    };
    let Ok(sc) = engine_core::parse_yaml(&yaml) else {
        return vec![];
    };
    let dir = std::path::Path::new(path)
        .parent()
        .unwrap_or(std::path::Path::new("."));
    let avatars = std::iter::once(("chat.me_avatar".to_string(), sc.chat.me_avatar.clone())).chain(
        sc.chat
            .people
            .iter()
            .map(|(id, p)| (format!("chat.people.{id}.avatar"), p.avatar.clone())),
    );
    avatars
        .filter(|(_, a)| {
            engine_core::model::avatar_kind(a) == Ok(engine_core::model::AvatarKind::File)
        })
        .filter(|(_, a)| !dir.join(a.trim()).is_file())
        .map(|(k, a)| format!("{k}: 找不到图片 {}", dir.join(a.trim()).display()))
        .collect()
}

fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(|s| s.as_str())
}

// ------------------------------------------------------------------ check

fn check(paths: &[String]) -> ExitCode {
    if paths.is_empty() {
        return usage();
    }
    let mut ok = true;
    for p in paths {
        let missing = missing_assets(p);
        if !missing.is_empty() {
            ok = false;
            println!("{RED}✗{RESET} {p}");
            for m in missing {
                println!("  - {m}");
            }
            continue;
        }
        match load_game(p, 1, Mode::Review) {
            Ok(mut g) => {
                // 空跑到结束，捕获运行时求值错误
                while !g.is_ended() {
                    g.tick();
                }
                if g.warnings().is_empty() {
                    println!("{GREEN}✓{RESET} {p}");
                } else {
                    ok = false;
                    println!("{RED}✗{RESET} {p}：空跑时出现运行时错误");
                    for w in g.warnings() {
                        println!("  - {w}");
                    }
                }
            }
            Err(e) => {
                ok = false;
                print!("{RED}✗{RESET} {e}");
            }
        }
    }
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

// ------------------------------------------------------------------ compile

fn compile(args: &[String]) -> ExitCode {
    let Some(path) = args.first() else {
        return usage();
    };
    let yaml = match read(path) {
        Ok(y) => y,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    // 先完整校验，再输出 JSON
    let sc = match engine_core::parse_yaml(&yaml).and_then(|sc| {
        engine_core::compile::compile(sc.clone())?;
        Ok(sc)
    }) {
        Ok(sc) => sc,
        Err(errs) => {
            eprintln!("{RED}✗{RESET} {path} 校验失败：");
            for e in errs {
                eprintln!("  - {e}");
            }
            return ExitCode::FAILURE;
        }
    };
    let missing = missing_assets(path);
    if !missing.is_empty() {
        eprintln!("{RED}✗{RESET} {path}");
        for m in missing {
            eprintln!("  - {m}");
        }
        return ExitCode::FAILURE;
    }
    let json = serde_json::to_string(&sc).expect("序列化剧本");
    // 回读一遍，确保浏览器里加载得了
    if let Err(e) = engine_core::load_json(&json) {
        eprintln!("{RED}✗{RESET} 编译出的 JSON 无法加载：{e:?}");
        return ExitCode::FAILURE;
    }
    match flag(args, "-o") {
        Some(out) => {
            if let Err(e) = std::fs::write(out, json) {
                eprintln!("写入 {out} 失败：{e}");
                return ExitCode::FAILURE;
            }
            eprintln!("{GREEN}✓{RESET} {path} → {out}");
        }
        None => println!("{json}"),
    }
    ExitCode::SUCCESS
}

// ------------------------------------------------------------------ index

fn index(args: &[String]) -> ExitCode {
    let out = flag(args, "-o");
    let paths: Vec<&String> = args
        .iter()
        .filter(|a| a.as_str() != "-o" && Some(a.as_str()) != out)
        .collect();
    if paths.is_empty() {
        return usage();
    }
    let mut entries = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for p in paths {
        let sc = match read(p).and_then(|y| {
            let sc = engine_core::parse_yaml(&y).map_err(|e| e.join("\n"))?;
            engine_core::compile::compile(sc.clone()).map_err(|e| e.join("\n"))?;
            Ok(sc)
        }) {
            Ok(sc) => sc,
            Err(e) => {
                eprintln!("{RED}✗{RESET} {p}：{e}");
                return ExitCode::FAILURE;
            }
        };
        if !seen.insert(sc.id.clone()) {
            eprintln!("{RED}✗{RESET} {p}：关卡 id '{}' 和别的关卡重复了", sc.id);
            return ExitCode::FAILURE;
        }
        let dir = std::path::Path::new(p)
            .parent()
            .and_then(|d| d.file_name())
            .map(|d| d.to_string_lossy().into_owned())
            .unwrap_or_default();
        entries.push(engine_core::LevelEntry::new(&dir, &sc));
    }
    entries.sort_by(|a, b| a.id.cmp(&b.id));
    let json = serde_json::to_string(&entries).expect("序列化目录");
    match out {
        Some(out) => {
            if let Err(e) = std::fs::write(out, json) {
                eprintln!("写入 {out} 失败：{e}");
                return ExitCode::FAILURE;
            }
            eprintln!("{GREEN}✓{RESET} {} 个关卡 → {out}", entries.len());
        }
        None => println!("{json}"),
    }
    ExitCode::SUCCESS
}

// ------------------------------------------------------------------ replay

fn replay(args: &[String]) -> ExitCode {
    let verbose = args.iter().any(|a| a == "-v");
    let files: Vec<&String> = args.iter().filter(|a| !a.starts_with('-')).collect();
    if files.len() < 2 {
        return usage();
    }
    let scenario = files[0];
    let mut failed = 0;
    for sol in &files[1..] {
        let script = match read(sol).and_then(|t| Script::parse(&t)) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("{RED}✗{RESET} {sol}: {e}");
                failed += 1;
                continue;
            }
        };
        let mut g = match load_game(scenario, script.seed, script.mode) {
            Ok(g) => g,
            Err(e) => {
                eprint!("{e}");
                return ExitCode::FAILURE;
            }
        };
        if verbose {
            println!("{BOLD}== {sol}{RESET}\n{}", g.intro());
            print_notices(&g.take_notices());
        }
        let got = script.run(&mut g, &mut |_, ev| {
            if !verbose {
                return;
            }
            match ev {
                ReplayEvent::Exec(line, clock, prompt, r) => {
                    println!("{DIM}[{clock}]{RESET} {prompt}{line}");
                    if !r.output.is_empty() {
                        println!("{}", r.output);
                    }
                    print_notices(&r.notices);
                }
                ReplayEvent::Tick(r) => print_notices(&r.notices),
            }
        });
        let report = g.report().expect("已结束");
        if !g.warnings().is_empty() {
            println!("{YELLOW}! {sol}: 运行时警告{RESET}");
            for w in g.warnings() {
                println!("  - {w}");
            }
            failed += 1;
        }
        if got == script.expect {
            println!(
                "{GREEN}✓{RESET} {sol}: {} {}（{} 分钟，{}，{} → {}）",
                report.badge,
                report.title,
                report.duration_minutes,
                report.loss_text,
                report.rank_from,
                report.rank_to
            );
        } else {
            println!(
                "{RED}✗{RESET} {sol}: 期望结局 {}，实际 {got}（{}）",
                script.expect, report.title
            );
            failed += 1;
        }
        if verbose {
            print_report(&report);
        }
    }
    if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

// ------------------------------------------------------------------ play

fn print_notices(ns: &[Notice]) {
    for n in ns {
        match n {
            Notice::Chat {
                clock,
                name,
                avatar,
                title,
                text,
                ..
            } => {
                let t = if title.is_empty() {
                    String::new()
                } else {
                    format!("（{title}）")
                };
                println!("{CYAN}  💬 [{clock}] {avatar} {name}{t}：{text}{RESET}");
            }
            Notice::Alert {
                clock, level, text, ..
            } => {
                let color = match level {
                    engine_core::model::AlertLevel::Resolved => GREEN,
                    engine_core::model::AlertLevel::P0 => RED,
                    _ => YELLOW,
                };
                println!("{color}  🚨 [{clock}] [{level:?}] {text}{RESET}");
            }
            Notice::Clue { title, detail, .. } => {
                println!("{MAGENTA}  🔍 发现线索：{title}{RESET}{DIM} —— {detail}{RESET}");
            }
            Notice::End { title, .. } => {
                println!("{BOLD}  🏁 事故结束：{title}{RESET}");
            }
        }
    }
}

fn print_report(r: &Report) {
    let line = "━".repeat(48);
    println!("\n{line}");
    println!("{BOLD}  事故复盘 & 职级评定 · {}{RESET}", r.scenario_title);
    println!("{line}");
    println!("  称号      {} {BOLD}{}{RESET}", r.badge, r.title);
    println!("  职级      {} → {BOLD}{}{RESET}", r.rank_from, r.rank_to);
    println!(
        "  持续时间  {} 分钟（{} → {}）",
        r.duration_minutes, r.start_clock, r.end_clock
    );
    println!("  公司损失  {RED}{}{RESET}", r.loss_text);
    println!("  线索      {}/{}", r.clues_found, r.clues_total);
    for s in &r.stats {
        println!("  {:<8}  {}", s.label, s.value);
    }
    println!("\n  {DIM}{}{RESET}", r.comment.trim().replace('\n', "\n  "));
    println!("\n  关键操作：");
    for t in r.timeline.iter().filter(|t| t.key) {
        println!("    {} {:<5} {}", t.clock, t.kind, t.text);
    }
    println!("{line}\n");
}

fn play(args: &[String]) -> ExitCode {
    let Some(path) = args.first() else {
        return usage();
    };
    let seed = flag(args, "--seed")
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(1)
        });
    let mode = flag(args, "--mode")
        .and_then(Mode::parse)
        .unwrap_or(Mode::Review);
    let mut g = match load_game(path, seed, mode) {
        Ok(g) => g,
        Err(e) => {
            eprint!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let info = g.info();
    println!(
        "{BOLD}{}{RESET}  {DIM}[{}模式 · seed {seed}]{RESET}\n",
        info.title,
        if mode == Mode::Review {
            "复盘"
        } else {
            "值班"
        }
    );
    println!("{}", g.intro());
    // 开局通知
    print_notices(&g.take_notices());

    let (tx, rx) = mpsc::channel::<Option<String>>();
    std::thread::spawn(move || {
        let stdin = io::stdin();
        for line in stdin.lock().lines() {
            if tx.send(line.ok()).is_err() {
                return;
            }
        }
        let _ = tx.send(None);
    });

    let tick_every = Duration::from_secs_f64(info.seconds_per_minute.max(0.2));
    let mut next_tick = Instant::now() + tick_every;
    let mut need_prompt = true;
    loop {
        if g.is_ended() {
            break;
        }
        if need_prompt {
            print!("{DIM}[{}]{RESET} {}", g.clock(), g.prompt());
            io::stdout().flush().ok();
            need_prompt = false;
        }
        let msg = if mode == Mode::Oncall {
            match rx.recv_timeout(next_tick.saturating_duration_since(Instant::now())) {
                Ok(m) => Some(m),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    next_tick += tick_every;
                    let r = g.tick();
                    if !r.notices.is_empty() {
                        println!();
                        print_notices(&r.notices);
                        need_prompt = true;
                    }
                    continue;
                }
                Err(_) => Some(None),
            }
        } else {
            rx.recv().ok()
        };
        let Some(Some(line)) = msg else { break };
        need_prompt = true;
        match line.trim() {
            ":quit" | ":q" => break,
            // 空等 N 分钟，和录像里的 @wait 一样
            w if w.starts_with(":wait") || w.starts_with("@wait") => {
                match w[5..].trim().parse::<u32>() {
                    Ok(n) => {
                        for _ in 0..n {
                            if g.is_ended() {
                                break;
                            }
                            print_notices(&g.tick().notices);
                        }
                    }
                    Err(_) => println!("用法：:wait <分钟数>"),
                }
                if g.is_ended() {
                    break;
                }
                continue;
            }
            ":state" => {
                for (k, v) in g.dump() {
                    println!("  {k:<20} {v}");
                }
                continue;
            }
            ":panels" => {
                for p in g.snapshot().panels {
                    println!("  {:<12} {:.2}{}", p.label, p.value, p.unit);
                }
                continue;
            }
            ":report" => {
                if let Some(r) = g.report() {
                    print_report(&r);
                }
                continue;
            }
            _ => {}
        }
        let r = g.exec(&line);
        if r.clear {
            print!("\x1b[2J\x1b[H");
        }
        if !r.output.is_empty() {
            println!("{}", r.output);
        }
        print_notices(&r.notices);
        for w in g.warnings() {
            eprintln!("{YELLOW}[warn] {w}{RESET}");
        }
    }
    if let Some(r) = g.report() {
        print_report(&r);
    }
    ExitCode::SUCCESS
}
