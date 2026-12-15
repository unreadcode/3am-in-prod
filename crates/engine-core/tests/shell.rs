//! 终端的 shell 行为：管道、串联、历史展开、cd、内置命令。

use engine_core::{Game, Mode};

const SHELL: &str = r#"
schema_version: 1
id: shell
title: shell
clock: { start: "03:00", max_minutes: 60 }
intro: ""
chat: { group: 群, people: { boss: { name: 老板, avatar: "👔" } } }
state:
  loss: { init: 0 }
contexts:
  box: { prompt: "ops@box-01:~$ " }
  box2: { prompt: "ops@box-02:~$ ", exit_to: box, exit_output: "logout" }
commands:
  - name: ls
    output: "app.log  notes.txt"
  - name: cat app.log
    output: |
      INFO start
      ERROR db timeout
      INFO retry
      ERROR db timeout
      （日志刷得飞快。）
  - name: tail -f /var/log/app/error.log
    output: "ERROR from file"
  - name: top ** | **
    output: "top 的整条管道由关卡接管"
  - name: deploy
    duration: 2
    output: "deployed"
  - name: broken
    output: "ERROR: nope"
  - name: kubectl get pods
    help: 看 Pod
    output: "web-1  Running"
  - name: ssh box-02
    enter: box2
endings:
  - { id: meh, title: 一般, comment: "嗯" }
report: { loss: loss }
fallback: ["zsh: command not found: {{cmd}}"]
"#;

fn game(mode: Mode) -> Game {
    Game::from_yaml(SHELL, 1, mode).unwrap_or_else(|e| panic!("{}", e.join("\n")))
}

fn out(g: &mut Game, line: &str) -> String {
    g.exec(line).output
}

#[test]
fn pipes_filter_scenario_output_and_keep_narration() {
    let mut g = game(Mode::Review);
    assert_eq!(
        out(&mut g, "cat app.log | grep ERROR"),
        "ERROR db timeout\nERROR db timeout\n（日志刷得飞快。）"
    );
    assert_eq!(
        out(&mut g, "cat app.log|grep -c ERROR"),
        "2",
        "计数时不附旁白"
    );
    assert_eq!(
        out(&mut g, "cat app.log | sort | uniq -c | sort -rn | head -1"),
        "      2 ERROR db timeout\n（日志刷得飞快。）"
    );
    assert_eq!(
        out(&mut g, "cat app.log | awk '{print $1}' | sort -u | wc -l"),
        "2"
    );
    assert_eq!(out(&mut g, "top -b | head -3"), "top 的整条管道由关卡接管");
    assert!(out(&mut g, "ls | xargs rm").contains("模拟不了"));
    assert_eq!(
        out(&mut g, "ls | frobnicate"),
        "bash: frobnicate: command not found"
    );
    assert_eq!(
        out(&mut g, "ls |"),
        "bash: syntax error near unexpected token `|'"
    );
    assert_eq!(
        out(&mut g, "nosuch | wc -l"),
        "zsh: command not found: nosuch\n0",
        "找不到命令是 stderr"
    );
    assert_eq!(
        out(&mut g, "ls > /tmp/x"),
        "",
        "重定向到文件后屏幕上没有输出"
    );
    assert_eq!(
        out(
            &mut g,
            "tail -f /var/log/app/error.log 2>&1 | grep -i error"
        ),
        "ERROR from file"
    );
}

#[test]
fn chaining_follows_exit_status() {
    let mut g = game(Mode::Review);
    assert_eq!(out(&mut g, "ls && echo ok"), "app.log  notes.txt\nok");
    assert_eq!(out(&mut g, "broken && echo ok"), "ERROR: nope");
    assert_eq!(
        out(&mut g, "broken || echo fallback"),
        "ERROR: nope\nfallback"
    );
    assert_eq!(out(&mut g, "false; echo $?"), "1");
    assert_eq!(
        out(&mut g, "cat app.log | grep nothing; echo $?"),
        "（日志刷得飞快。）\n1",
        "没匹配上，旁白照样显示"
    );
    assert_eq!(
        out(&mut g, "echo 'a && b; c'"),
        "a && b; c",
        "引号里的不是操作符"
    );
}

#[test]
fn chained_commands_each_take_their_time() {
    let mut g = game(Mode::Review);
    let m = g.minute();
    g.exec("deploy && deploy");
    assert_eq!(g.minute(), m + 4);
    let mut g = game(Mode::Oncall);
    let r = g.exec("deploy; deploy");
    assert_eq!(r.busy, 4, "值班模式下耗时累加");
}

#[test]
fn history_expansion() {
    let mut g = game(Mode::Review);
    g.exec("kubectl get pods");
    let r = g.exec("!!");
    assert_eq!(
        r.output, "kubectl get pods\nweb-1  Running",
        "先回显展开后的命令"
    );
    assert_eq!(r.history, "kubectl get pods");
    assert_eq!(out(&mut g, "!kub | wc -l"), "kubectl get pods | wc -l\n1");
    assert_eq!(out(&mut g, "echo !$"), "echo -l\n-l");
    assert_eq!(out(&mut g, "^-l^-c"), "echo -c\n-c");
    assert_eq!(out(&mut g, "!nope"), "bash: !nope: event not found");
    assert!(out(&mut g, "history 2").ends_with("history 2"));
}

#[test]
fn cd_pwd_and_prompt() {
    let mut g = game(Mode::Review);
    assert_eq!(out(&mut g, "pwd"), "/home/ops");
    let r = g.exec("cd /var/log/app");
    assert_eq!(r.output, "");
    assert_eq!(r.prompt, "ops@box-01:/var/log/app$ ");
    assert_eq!(
        out(&mut g, "tail -f error.log"),
        "ERROR from file",
        "相对路径换成绝对路径再匹配"
    );
    assert_eq!(
        out(&mut g, "ls"),
        "error.log",
        "在别的目录里 ls 不用家目录的输出"
    );
    assert_eq!(
        out(&mut g, "cd nope"),
        "bash: cd: nope: No such file or directory"
    );
    assert_eq!(
        out(&mut g, "cd ~/app.log"),
        "bash: cd: ~/app.log: Not a directory"
    );
    assert_eq!(
        out(&mut g, "cat ~/app.log | head -1"),
        "INFO start\n（日志刷得飞快。）",
        "家目录绝对路径换成相对路径"
    );
    assert_eq!(out(&mut g, "cd -"), "/home/ops");
    g.exec("cd /tmp");
    assert_eq!(
        g.exec("ssh box-02").prompt,
        "ops@box-02:~$ ",
        "新登录从家目录开始"
    );
    assert_eq!(
        g.exec("exit").prompt,
        "ops@box-01:/tmp$ ",
        "回来时还在原来的目录"
    );
}

#[test]
fn builtins() {
    let mut g = game(Mode::Review);
    assert_eq!(out(&mut g, "whoami; hostname"), "ops\nbox-01");
    assert_eq!(
        out(&mut g, "export POD=web-1; echo \"pod=$POD\" '$POD'"),
        "pod=web-1 $POD"
    );
    assert_eq!(out(&mut g, "which kubectl"), "/usr/bin/kubectl");
    assert_eq!(out(&mut g, "type cd"), "cd is a shell builtin");
    assert!(out(&mut g, "man kubectl").contains("kubectl get pods"));
    assert!(out(&mut g, "kubectl --help").contains("看 Pod"));
    assert!(out(&mut g, "sudo -i").contains("root"));
    assert_eq!(out(&mut g, "sudo kubectl get pods"), "web-1  Running");
    assert_eq!(
        out(&mut g, "ll"),
        "app.log  notes.txt",
        "别名展开后退回到 ls"
    );
    assert_eq!(
        out(&mut g, "cat /etc/nope"),
        "cat: /etc/nope: No such file or directory"
    );
    assert!(out(&mut g, "time ls").contains("\n\nreal\t0m"));
    assert!(out(&mut g, "watch -n 5 kubectl get pods").starts_with("Every 5.0s: kubectl get pods"));
    assert!(g.exec("clear").clear);
}

#[test]
fn completion_after_pipe_and_chain() {
    let mut g = game(Mode::Review);
    assert!(g
        .complete("cat app.log | gr")
        .contains(&"cat app.log | grep".to_string()));
    assert!(g
        .complete("ls && kub")
        .contains(&"ls && kubectl get pods".to_string()));
    assert!(g
        .complete("cd /var/l")
        .contains(&"cd /var/log/".to_string()));
}

#[test]
fn report_timeline_keeps_whole_pipeline() {
    let mut g = game(Mode::Review);
    g.exec("cat app.log | grep ERROR && deploy");
    let texts: Vec<&str> = g.timeline().iter().map(|t| t.text.as_str()).collect();
    assert_eq!(texts, vec!["cat app.log | grep ERROR", "deploy"]);
}

#[test]
fn loops_and_readonly_tools() {
    let mut g = game(Mode::Review);
    assert!(
        out(&mut g, "while true; do ls; sleep 1; done").contains("一条一条敲"),
        "关卡没写循环就不执行"
    );
    assert_eq!(
        out(&mut g, "echo a; for i in 1 2; do ls; done"),
        "a\n（凌晨三点，不是写 shell 脚本的时候。一条一条敲吧。）"
    );
    assert!(
        out(&mut g, "free -m").contains("没看出什么异常"),
        "只读命令不走 fallback"
    );
    assert_eq!(
        out(&mut g, "frobnicate"),
        "zsh: command not found: frobnicate"
    );
}
