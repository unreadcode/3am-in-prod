//! 对仓库里所有关卡：校验剧本、空跑到结束无运行时错误、回放每一条通关录像并断言结局。

use engine_core::replay::Script;
use engine_core::{Game, Mode};
use std::path::{Path, PathBuf};

fn scenario_dirs() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios");
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(&root)
        .expect("scenarios/ 目录")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.join("scenario.yaml").exists())
        .collect();
    dirs.sort();
    assert!(!dirs.is_empty(), "没有找到任何关卡");
    dirs
}

#[test]
fn every_scenario_compiles_and_runs_clean() {
    for dir in scenario_dirs() {
        let yaml = std::fs::read_to_string(dir.join("scenario.yaml")).unwrap();
        // 仓库里的关卡要在选关页上正常显示：领域、锁屏都要写
        let sc = engine_core::parse_yaml(&yaml).unwrap();
        assert_ne!(
            sc.domain,
            engine_core::model::Domain::Other,
            "{}: 请写 domain",
            dir.display()
        );
        assert!(
            sc.teaser.is_some(),
            "{}: 请写 teaser（开始页锁屏）",
            dir.display()
        );
        for mode in [Mode::Review, Mode::Oncall] {
            let mut g = Game::from_yaml(&yaml, 7, mode)
                .unwrap_or_else(|e| panic!("{}: {}", dir.display(), e.join("\n")));
            g.intro();
            g.snapshot();
            while !g.is_ended() {
                g.tick();
            }
            assert!(g.report().is_some());
            assert!(
                g.warnings().is_empty(),
                "{}: {:?}",
                dir.display(),
                g.warnings()
            );
        }
    }
}

#[test]
fn every_solution_reaches_its_ending() {
    for dir in scenario_dirs() {
        let yaml = std::fs::read_to_string(dir.join("scenario.yaml")).unwrap();
        let json = serde_json::to_string(&engine_core::parse_yaml(&yaml).unwrap()).unwrap();
        let sol_dir = dir.join("solutions");
        let Ok(entries) = std::fs::read_dir(&sol_dir) else {
            continue;
        };
        let mut endings_hit = std::collections::HashSet::new();
        for e in entries.flatten() {
            let path = e.path();
            if path.extension().is_none_or(|x| x != "txt") {
                continue;
            }
            let script = Script::parse(&std::fs::read_to_string(&path).unwrap())
                .unwrap_or_else(|m| panic!("{}: {m}", path.display()));
            let mut g = Game::from_yaml(&yaml, script.seed, script.mode).unwrap();
            let got = script.run(&mut g, &mut |_, _| {});
            assert_eq!(got, script.expect, "{}", path.display());
            // 浏览器加载的是 JSON：同一份录像走 JSON 路径必须得到同一个结局和同一份报告
            let mut gj = Game::from_json(&json, script.seed, script.mode).unwrap();
            assert_eq!(
                script.run(&mut gj, &mut |_, _| {}),
                got,
                "{} (json)",
                path.display()
            );
            assert_eq!(
                serde_json::to_string(&g.report()).unwrap(),
                serde_json::to_string(&gj.report()).unwrap(),
                "{} (json report)",
                path.display()
            );
            assert!(
                g.warnings().is_empty(),
                "{}: {:?}",
                path.display(),
                g.warnings()
            );
            endings_hit.insert(got);
        }
        // 第一关要求至少 4 个结局可达
        assert!(
            endings_hit.len() >= 4,
            "{}: 只覆盖了 {:?}",
            dir.display(),
            endings_hit
        );
    }
}

#[test]
fn same_seed_same_story() {
    let dir = &scenario_dirs()[0];
    let yaml = std::fs::read_to_string(dir.join("scenario.yaml")).unwrap();
    let run = || {
        let mut g = Game::from_yaml(&yaml, 42, Mode::Oncall).unwrap();
        let mut trace = Vec::new();
        for i in 0..60 {
            if i == 10 {
                g.exec("mysql");
            }
            g.tick();
            trace.push(format!(
                "{:?}",
                g.snapshot()
                    .panels
                    .iter()
                    .map(|p| p.value)
                    .collect::<Vec<_>>()
            ));
        }
        trace
    };
    assert_eq!(run(), run());
}
