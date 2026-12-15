//! 终端里的 shell 行为：命令串联、管道过滤、重定向、历史展开、路径。
//!
//! 这里都是纯函数，不碰游戏状态。关卡只需要写「命令 → 输出」，
//! `| grep`、`| head`、`&&` 这些通用的东西由引擎统一处理。

use crate::pattern::tokenize;

// ---------------------------------------------------------------- 分词

/// 按引号切出原始的词（保留引号），用来重新拼接命令。
pub fn words(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut esc = false;
    for c in line.chars() {
        if esc {
            cur.push(c);
            esc = false;
            continue;
        }
        match quote {
            Some(q) => {
                cur.push(c);
                if c == q {
                    quote = None;
                }
            }
            None if c == '\\' => {
                cur.push(c);
                esc = true;
            }
            None if c == '\'' || c == '"' => {
                cur.push(c);
                quote = Some(c);
            }
            None if c.is_whitespace() => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            None => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// 每个字符是否在引号或转义里。
fn quoted_mask(line: &str) -> Vec<(char, bool)> {
    let mut out = Vec::new();
    let mut quote: Option<char> = None;
    let mut esc = false;
    for c in line.chars() {
        if esc {
            out.push((c, true));
            esc = false;
            continue;
        }
        match quote {
            Some(q) => {
                out.push((c, true));
                if c == q {
                    quote = None;
                }
            }
            None if c == '\\' => {
                out.push((c, true));
                esc = true;
            }
            None if c == '\'' || c == '"' => {
                out.push((c, true));
                quote = Some(c);
            }
            None => out.push((c, false)),
        }
    }
    out
}

/// 串联符。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Join {
    /// `;` 或者第一条
    Seq,
    /// `&&`
    And,
    /// `||`
    Or,
}

/// 按 `;`、`&&`、`||` 切开（引号里的不算）。
pub fn split_chain(line: &str) -> Vec<(Join, String)> {
    let m = quoted_mask(line);
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut join = Join::Seq;
    let mut i = 0;
    while i < m.len() {
        let (c, q) = m[i];
        let next = m.get(i + 1).map(|x| x.0);
        let op = match (q, c, next) {
            (false, ';', _) => Some((Join::Seq, 1)),
            (false, '&', Some('&')) => Some((Join::And, 2)),
            (false, '|', Some('|')) => Some((Join::Or, 2)),
            _ => None,
        };
        match op {
            Some((j, n)) => {
                let t = cur.trim().to_string();
                if !t.is_empty() {
                    out.push((join, t));
                }
                cur.clear();
                join = j;
                i += n;
            }
            None => {
                cur.push(c);
                i += 1;
            }
        }
    }
    let t = cur.trim().to_string();
    if !t.is_empty() {
        out.push((join, t));
    }
    out
}

/// `while/for/until … done`、`if … fi` 里的 `;` 不是命令分隔：把它们重新拼成一段。
pub fn join_compound(parts: Vec<(Join, String)>) -> Vec<(Join, String)> {
    let first = |p: &str| p.split_whitespace().next().unwrap_or("").to_string();
    let mut out: Vec<(Join, String)> = Vec::new();
    let mut depth = 0i32;
    for (j, p) in parts {
        let w = first(&p);
        let opens = matches!(w.as_str(), "while" | "for" | "until" | "if") as i32;
        let closes =
            (w == "done" || w == "fi" || p.ends_with(" done") || p.ends_with(" fi")) as i32;
        if depth > 0 {
            let last = out.last_mut().expect("depth > 0 时一定有前一段");
            let sep = match j {
                Join::Seq => "; ",
                Join::And => " && ",
                Join::Or => " || ",
            };
            last.1.push_str(sep);
            last.1.push_str(&p);
        } else {
            out.push((j, p));
        }
        depth = (depth + opens - closes).max(0);
    }
    out
}

/// 按管道 `|` 切开（引号里的不算；`||` 应该已经被 [`split_chain`] 处理掉了）。
pub fn split_pipe(part: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for (c, q) in quoted_mask(part) {
        if c == '|' && !q {
            out.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(c);
        }
    }
    out.push(cur.trim().to_string());
    out
}

/// 补全用：最后一段命令从哪个字节开始，以及它是不是接在管道后面。
pub fn last_segment(line: &str) -> (usize, bool) {
    let mut at = 0;
    let mut pipe = false;
    let mut prev = ' ';
    let mut byte = 0;
    for (c, q) in quoted_mask(line) {
        byte += c.len_utf8();
        if !q && (c == '|' || c == ';' || c == '&') {
            at = byte;
            pipe = c == '|' && prev != '|';
        }
        prev = c;
    }
    (at, pipe)
}

/// 管道两边补上空格：`a|b` → `a | b`，让关卡模式里的 `|` 能匹配上。
pub fn space_pipes(part: &str) -> String {
    split_pipe(part).join(" | ")
}

/// 这一行有没有不在引号里的某个字符。
pub fn has_unquoted(line: &str, ch: char) -> bool {
    quoted_mask(line).iter().any(|&(c, q)| c == ch && !q)
}

/// 去掉 stderr 重定向（`2>&1`、`2>/dev/null`），它们对模拟没有影响。
pub fn strip_stderr(part: &str) -> String {
    let ws = words(part);
    let mut out = Vec::new();
    let mut skip_next = false;
    for w in ws {
        if skip_next {
            skip_next = false;
            continue;
        }
        if w == "2>" || w == "2>>" {
            skip_next = true;
            continue;
        }
        if w.starts_with("2>") || w == "1>&2" {
            continue;
        }
        out.push(w);
    }
    out.join(" ")
}

/// 拆出标准输出重定向：返回（命令，目标文件）。
pub fn split_redirect(part: &str) -> (String, Option<String>) {
    let ws = words(part);
    let mut out = Vec::new();
    let mut target = None;
    let mut i = 0;
    while i < ws.len() {
        let w = &ws[i];
        let op = [">>", "1>>", "&>>", ">", "1>", "&>"]
            .iter()
            .find(|o| w.starts_with(**o));
        match op {
            Some(o) => {
                let rest = &w[o.len()..];
                if rest.is_empty() {
                    target = ws.get(i + 1).cloned();
                    i += 2;
                } else {
                    target = Some(rest.to_string());
                    i += 1;
                }
            }
            None => {
                out.push(w.clone());
                i += 1;
            }
        }
    }
    (out.join(" "), target.map(|t| unquote(&t)))
}

/// 去掉一层引号。
pub fn unquote(s: &str) -> String {
    tokenize(s).join(" ")
}

/// 旁白行：（……）。过滤管道时它们不参与，原样附在后面。
pub fn is_note(line: &str) -> bool {
    let t = line.trim();
    t.starts_with('（') && t.ends_with('）')
}

// ---------------------------------------------------------------- 历史展开

/// bash 的历史展开：`!!`、`!n`、`!-n`、`!前缀`、`!$`、`^旧^新`。
/// 没有展开时返回 `Ok(None)`。
pub fn expand_history(line: &str, hist: &[String]) -> Result<Option<String>, String> {
    let last = hist.last();
    if let Some(rest) = line.strip_prefix('^') {
        let mut it = rest.splitn(3, '^');
        let (old, new) = (it.next().unwrap_or(""), it.next().unwrap_or(""));
        let Some(prev) = last else {
            return Err("bash: :s^: no previous substitution".into());
        };
        if old.is_empty() || !prev.contains(old) {
            return Err(format!("bash: :s^{old}^{new}^: substitution failed"));
        }
        return Ok(Some(prev.replacen(old, new, 1)));
    }
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::new();
    let mut changed = false;
    let mut in_single = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\'' {
            in_single = !in_single;
        }
        if c != '!' || in_single {
            out.push(c);
            i += 1;
            continue;
        }
        let next = chars.get(i + 1).copied();
        let (event, len): (Option<String>, usize) = match next {
            Some('!') => (last.cloned(), 2),
            Some('$') => (last.and_then(|l| words(l).last().cloned()), 2),
            Some(d) if d.is_ascii_digit() || d == '-' => {
                let neg = d == '-';
                let start = i + 1 + neg as usize;
                let mut j = start;
                while j < chars.len() && chars[j].is_ascii_digit() {
                    j += 1;
                }
                if j == start {
                    out.push(c);
                    i += 1;
                    continue;
                }
                let n: usize = chars[start..j]
                    .iter()
                    .collect::<String>()
                    .parse()
                    .unwrap_or(0);
                let idx = if neg {
                    hist.len().checked_sub(n)
                } else {
                    n.checked_sub(1)
                };
                (idx.and_then(|k| hist.get(k)).cloned(), j - i)
            }
            Some(a) if !a.is_whitespace() && !"=(;&|<>\"".contains(a) => {
                let mut j = i + 1;
                while j < chars.len() && !chars[j].is_whitespace() && !";&|<>".contains(chars[j]) {
                    j += 1;
                }
                let prefix: String = chars[i + 1..j].iter().collect();
                (
                    hist.iter().rev().find(|h| h.starts_with(&prefix)).cloned(),
                    j - i,
                )
            }
            _ => {
                out.push(c);
                i += 1;
                continue;
            }
        };
        let token: String = chars[i..i + len].iter().collect();
        match event {
            Some(e) => out.push_str(&e),
            None => return Err(format!("bash: {token}: event not found")),
        }
        changed = true;
        i += len;
    }
    Ok(changed.then_some(out))
}

// ---------------------------------------------------------------- 路径

/// 把 `cd` 的参数解析成绝对路径。
pub fn resolve_path(cwd: &str, home: &str, arg: &str) -> String {
    let arg = if arg == "~" {
        home.to_string()
    } else if let Some(r) = arg.strip_prefix("~/") {
        format!("{home}/{r}")
    } else {
        arg.to_string()
    };
    let base = if arg.starts_with('/') {
        String::new()
    } else {
        cwd.to_string()
    };
    let mut parts: Vec<&str> = Vec::new();
    for seg in base.split('/').chain(arg.split('/')) {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    format!("/{}", parts.join("/"))
}

/// 提示符里显示的路径：家目录显示成 `~`。
pub fn display_path(path: &str, home: &str) -> String {
    if path == home {
        "~".into()
    } else if let Some(r) = path.strip_prefix(&format!("{home}/")) {
        format!("~/{r}")
    } else {
        path.into()
    }
}

/// 看起来像文件而不是目录（`cd runbook.md`）。
pub fn looks_like_file(path: &str) -> bool {
    let last = path.rsplit('/').next().unwrap_or("");
    !last.starts_with('.') && last.contains('.') && last != ".."
}

/// 这些目录在任何一台 Linux 机器上都有。
pub const COMMON_DIRS: &[&str] = &[
    "/",
    "/bin",
    "/boot",
    "/dev",
    "/etc",
    "/home",
    "/lib",
    "/opt",
    "/proc",
    "/root",
    "/run",
    "/sbin",
    "/srv",
    "/sys",
    "/tmp",
    "/usr",
    "/usr/bin",
    "/usr/local",
    "/usr/local/bin",
    "/var",
    "/var/log",
    "/var/lib",
    "/var/tmp",
    "/data",
];

// ---------------------------------------------------------------- 过滤器

/// 管道里能用的过滤命令。
pub const FILTERS: &[&str] = &[
    "grep", "egrep", "fgrep", "head", "tail", "wc", "sort", "uniq", "cut", "awk", "column", "less",
    "more", "most", "cat", "tee", "nl", "tac",
];

pub fn is_filter(stage: &str) -> bool {
    tokenize(stage)
        .first()
        .is_some_and(|w| FILTERS.contains(&w.as_str()))
}

/// 管道末尾是计数类的命令时，旁白就不附上了（`wc -l` 后面跟一句旁白很怪）。
pub fn keeps_notes(stage: &str) -> bool {
    let t = tokenize(stage);
    match t.first().map(|s| s.as_str()) {
        Some("wc") => false,
        Some("grep" | "egrep" | "fgrep") => !t.iter().any(|a| {
            a == "--count"
                || a == "--quiet"
                || (a.starts_with('-')
                    && !a.starts_with("--")
                    && (a.contains('c') || a.contains('q')))
        }),
        _ => true,
    }
}

/// 执行一个过滤命令：返回（输出行，退出码）。出错时返回错误信息（显示在 stderr）。
pub fn apply_filter(stage: &str, input: Vec<String>) -> Result<(Vec<String>, i32), String> {
    let t = tokenize(stage);
    let (name, args) = t.split_first().ok_or("空命令")?;
    match name.as_str() {
        "grep" | "egrep" | "fgrep" => grep(name, args, input),
        "head" => {
            let n = count_arg(args, 10)?;
            Ok((head(input, n), 0))
        }
        "tail" => tail(args, input),
        "wc" => Ok((vec![wc(args, &input)], 0)),
        "sort" => Ok((sort(args, input)?, 0)),
        "uniq" => Ok((uniq(args, input), 0)),
        "cut" => Ok((cut(args, input)?, 0)),
        "awk" => awk(args, input),
        "column" => Ok((column(input), 0)),
        "nl" => Ok((number(input, false), 0)),
        "cat" if args.iter().any(|a| a == "-n") => Ok((number(input, true), 0)),
        "tac" => Ok((input.into_iter().rev().collect(), 0)),
        _ => Ok((input, 0)), // less / more / cat / tee：原样输出
    }
}

/// `-n N`、`-N`、`-nN`、`--lines=N`。负数表示「除了最后 N 行」。
fn count_arg(args: &[String], default: i64) -> Result<i64, String> {
    let mut n = default;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        let v = if a == "-n" || a == "--lines" {
            i += 1;
            args.get(i).cloned()
        } else if let Some(v) = a.strip_prefix("--lines=") {
            Some(v.into())
        } else if let Some(v) = a.strip_prefix("-n") {
            Some(v.into())
        } else if a.len() > 1
            && (a.starts_with('-') || a.starts_with('+'))
            && a[1..].chars().all(|c| c.is_ascii_digit())
        {
            Some(a[1..].into())
        } else {
            None
        };
        if let Some(v) = v {
            n = v
                .trim_start_matches('+')
                .parse()
                .map_err(|_| format!("invalid number of lines: '{v}'"))?;
        }
        i += 1;
    }
    Ok(n)
}

fn head(input: Vec<String>, n: i64) -> Vec<String> {
    if n >= 0 {
        input.into_iter().take(n as usize).collect()
    } else {
        let keep = input.len().saturating_sub((-n) as usize);
        input.into_iter().take(keep).collect()
    }
}

fn tail(args: &[String], input: Vec<String>) -> Result<(Vec<String>, i32), String> {
    let from_start = args.iter().enumerate().any(|(i, a)| {
        a.starts_with("-n+")
            || a.starts_with('+')
            || (a == "-n" && args.get(i + 1).is_some_and(|v| v.starts_with('+')))
    });
    let n = count_arg(args, 10)?.max(0) as usize;
    let out = if from_start {
        input.into_iter().skip(n.saturating_sub(1)).collect()
    } else {
        let skip = input.len().saturating_sub(n);
        input.into_iter().skip(skip).collect()
    };
    Ok((out, 0))
}

fn wc(args: &[String], input: &[String]) -> String {
    let lines = input.len();
    let words: usize = input.iter().map(|l| l.split_whitespace().count()).sum();
    let bytes: usize = input.iter().map(|l| l.len() + 1).sum();
    let chars: usize = input.iter().map(|l| l.chars().count() + 1).sum();
    let mut flags = String::new();
    for a in args {
        match a.as_str() {
            "--lines" => flags.push('l'),
            "--words" => flags.push('w'),
            "--bytes" => flags.push('c'),
            "--chars" => flags.push('m'),
            s if s.starts_with('-') && !s.starts_with("--") => flags.push_str(&s[1..]),
            _ => {}
        }
    }
    let mut vals = Vec::new();
    if flags.is_empty() {
        vals = vec![lines, words, bytes];
    } else {
        if flags.contains('l') {
            vals.push(lines);
        }
        if flags.contains('w') {
            vals.push(words);
        }
        if flags.contains('m') {
            vals.push(chars);
        }
        if flags.contains('c') {
            vals.push(bytes);
        }
    }
    if vals.len() == 1 {
        vals[0].to_string()
    } else {
        vals.iter()
            .map(|v| format!("{v:>7}"))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// 行首的数字（`sort -n`）；`-h` 时认 K/M/G/T 后缀。
fn leading_num(s: &str, human: bool) -> f64 {
    let t = s.trim_start();
    let end = t
        .char_indices()
        .find(|&(i, c)| !(c.is_ascii_digit() || c == '.' || (i == 0 && c == '-')))
        .map(|(i, _)| i)
        .unwrap_or(t.len());
    let n: f64 = t[..end].parse().unwrap_or(0.0);
    if !human {
        return n;
    }
    let mult = match t[end..].chars().next().map(|c| c.to_ascii_uppercase()) {
        Some('K') => 1e3,
        Some('M') => 1e6,
        Some('G') => 1e9,
        Some('T') => 1e12,
        _ => 1.0,
    };
    n * mult
}

fn field_of(line: &str, k: usize, sep: Option<char>) -> String {
    match sep {
        Some(c) => line
            .split(c)
            .skip(k.saturating_sub(1))
            .collect::<Vec<_>>()
            .join(&c.to_string()),
        None => line
            .split_whitespace()
            .skip(k.saturating_sub(1))
            .collect::<Vec<_>>()
            .join(" "),
    }
}

/// `-k 2`、`-k2,2n`、`-k3nr`：返回（第几列，是否按数字，是否倒序）。
fn sort_key(v: &str) -> (Option<usize>, bool, bool) {
    let first = v.split(',').next().unwrap_or("");
    let digits: String = first.chars().take_while(|c| c.is_ascii_digit()).collect();
    (
        digits.parse().ok(),
        v.contains('n') || v.contains('h'),
        v.contains('r'),
    )
}

fn sort(args: &[String], mut input: Vec<String>) -> Result<Vec<String>, String> {
    let (mut rev, mut num, mut human, mut uniq, mut fold) = (false, false, false, false, false);
    let mut key: Option<usize> = None;
    let mut sep: Option<char> = None;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "-k" || a == "-t" {
            let v = args.get(i + 1).cloned().unwrap_or_default();
            if a == "-k" {
                let (k, n, r) = sort_key(&v);
                key = k;
                num |= n;
                rev |= r;
            } else {
                sep = v.chars().next();
            }
            i += 2;
            continue;
        }
        if let Some(v) = a.strip_prefix("-k") {
            let (k, n, r) = sort_key(v);
            key = k;
            num |= n;
            rev |= r;
        } else if let Some(v) = a.strip_prefix("-t") {
            sep = v.chars().next();
        } else if a.starts_with("--") {
            match a {
                "--reverse" => rev = true,
                "--numeric-sort" => num = true,
                "--human-numeric-sort" => human = true,
                "--unique" => uniq = true,
                "--ignore-case" => fold = true,
                _ => {}
            }
        } else if let Some(fl) = a.strip_prefix('-') {
            for c in fl.chars() {
                match c {
                    'r' => rev = true,
                    'n' | 'g' => num = true,
                    'h' => human = true,
                    'u' => uniq = true,
                    'f' => fold = true,
                    _ => {}
                }
            }
        }
        i += 1;
    }
    let keyed = |l: &String| match key {
        Some(k) => field_of(l, k, sep),
        None => l.clone(),
    };
    input.sort_by(|a, b| {
        let (ka, kb) = (keyed(a), keyed(b));
        let o = if num || human {
            leading_num(&ka, human)
                .partial_cmp(&leading_num(&kb, human))
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.cmp(b))
        } else if fold {
            ka.to_lowercase().cmp(&kb.to_lowercase())
        } else {
            ka.cmp(&kb)
        };
        if rev {
            o.reverse()
        } else {
            o
        }
    });
    if uniq {
        input.dedup_by(|a, b| keyed(a) == keyed(b));
    }
    Ok(input)
}

fn uniq(args: &[String], input: Vec<String>) -> Vec<String> {
    let flags: String = args
        .iter()
        .filter(|a| a.starts_with('-') && !a.starts_with("--"))
        .map(|a| a[1..].to_string())
        .collect();
    let long = |n: &str| args.iter().any(|a| a == n);
    let count = flags.contains('c') || long("--count");
    let only_dup = flags.contains('d') || long("--repeated");
    let only_uniq = flags.contains('u') || long("--unique");
    let fold = flags.contains('i') || long("--ignore-case");
    let mut groups: Vec<(String, usize)> = Vec::new();
    for l in input {
        let same = groups.last().is_some_and(|(g, _)| {
            if fold {
                g.to_lowercase() == l.to_lowercase()
            } else {
                *g == l
            }
        });
        if same {
            groups.last_mut().unwrap().1 += 1;
        } else {
            groups.push((l, 1));
        }
    }
    groups
        .into_iter()
        .filter(|(_, n)| (!only_dup || *n > 1) && (!only_uniq || *n == 1))
        .map(|(l, n)| if count { format!("{n:>7} {l}") } else { l })
        .collect()
}

/// `1,3-5,7-` → 判断第 k 个（从 1 开始）是否选中。
fn parse_list(spec: &str) -> Result<Vec<(usize, usize)>, String> {
    spec.split(',')
        .map(|p| {
            let bad = || format!("cut: invalid field value '{p}'");
            match p.split_once('-') {
                Some((a, b)) => {
                    let a = if a.is_empty() {
                        1
                    } else {
                        a.parse().map_err(|_| bad())?
                    };
                    let b = if b.is_empty() {
                        usize::MAX
                    } else {
                        b.parse().map_err(|_| bad())?
                    };
                    Ok((a, b))
                }
                None => {
                    let n = p.parse().map_err(|_| bad())?;
                    Ok((n, n))
                }
            }
        })
        .collect()
}

fn cut(args: &[String], input: Vec<String>) -> Result<Vec<String>, String> {
    let mut delim = '\t';
    let mut fields = None;
    let mut chars = None;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        let mut take = |flag: &str| -> Option<String> {
            if a == flag {
                i += 1;
                args.get(i).cloned()
            } else {
                a.strip_prefix(flag).map(|s| s.to_string())
            }
        };
        if let Some(d) = take("-d") {
            delim = if d == "\\t" {
                '\t'
            } else {
                d.chars().next().unwrap_or('\t')
            };
        } else if let Some(f) = take("-f") {
            fields = Some(parse_list(&f)?);
        } else if let Some(c) = take("-c") {
            chars = Some(parse_list(&c)?);
        }
        i += 1;
    }
    let pick =
        |ranges: &Vec<(usize, usize)>, k: usize| ranges.iter().any(|&(a, b)| k >= a && k <= b);
    match (fields, chars) {
        (Some(f), _) => Ok(input
            .into_iter()
            .map(|l| {
                if !l.contains(delim) {
                    return l;
                }
                l.split(delim)
                    .enumerate()
                    .filter(|(k, _)| pick(&f, k + 1))
                    .map(|(_, s)| s)
                    .collect::<Vec<_>>()
                    .join(&delim.to_string())
            })
            .collect()),
        (None, Some(c)) => Ok(input
            .into_iter()
            .map(|l| {
                l.chars()
                    .enumerate()
                    .filter(|(k, _)| pick(&c, k + 1))
                    .map(|(_, ch)| ch)
                    .collect()
            })
            .collect()),
        _ => Err("cut: you must specify a list of bytes, characters, or fields".into()),
    }
}

fn column(input: Vec<String>) -> Vec<String> {
    let rows: Vec<Vec<&str>> = input
        .iter()
        .map(|l| l.split_whitespace().collect())
        .collect();
    let ncol = rows.iter().map(|r| r.len()).max().unwrap_or(0);
    let mut w = vec![0usize; ncol];
    for r in &rows {
        for (k, c) in r.iter().enumerate() {
            w[k] = w[k].max(crate::expr::display_width(c));
        }
    }
    rows.iter()
        .map(|r| {
            let mut s = String::new();
            for (k, c) in r.iter().enumerate() {
                s.push_str(c);
                if k + 1 < r.len() {
                    s.push_str(&" ".repeat(w[k] - crate::expr::display_width(c) + 2));
                }
            }
            s
        })
        .collect()
}

fn number(input: Vec<String>, all: bool) -> Vec<String> {
    let mut n = 0;
    input
        .into_iter()
        .map(|l| {
            if l.trim().is_empty() && !all {
                l
            } else {
                n += 1;
                format!("{n:>6}\t{l}")
            }
        })
        .collect()
}

// ---------------------------------------------------------------- grep

type Matcher = Box<dyn Fn(&str) -> bool>;

fn grep(name: &str, args: &[String], input: Vec<String>) -> Result<(Vec<String>, i32), String> {
    let mut ere = name == "egrep";
    let mut fixed = name == "fgrep";
    let (mut ci, mut inv, mut count, mut num, mut quiet, mut word) =
        (false, false, false, false, false, false);
    let (mut before, mut after) = (0usize, 0usize);
    let mut max: Option<usize> = None;
    let mut pats: Vec<String> = Vec::new();
    let mut rest: Vec<String> = Vec::new();
    let mut i = 0;
    let num_arg = |v: Option<&String>| -> Result<usize, String> {
        v.and_then(|s| s.parse().ok())
            .ok_or_else(|| "grep: invalid context length argument".to_string())
    };
    while i < args.len() {
        let a = args[i].as_str();
        if !rest.is_empty() || !a.starts_with('-') || a == "-" {
            rest.push(a.into());
            i += 1;
            continue;
        }
        if a == "--" {
            rest.extend(args[i + 1..].iter().cloned());
            break;
        }
        if let Some(long) = a.strip_prefix("--") {
            let (k, v) = long
                .split_once('=')
                .map(|(k, v)| (k, Some(v.to_string())))
                .unwrap_or((long, None));
            match k {
                "ignore-case" => ci = true,
                "invert-match" => inv = true,
                "count" => count = true,
                "line-number" => num = true,
                "quiet" | "silent" => quiet = true,
                "extended-regexp" => ere = true,
                "fixed-strings" => fixed = true,
                "word-regexp" => word = true,
                "regexp" => pats.push(v.unwrap_or_default()),
                "after-context" => after = num_arg(v.as_ref())?,
                "before-context" => before = num_arg(v.as_ref())?,
                "context" => {
                    after = num_arg(v.as_ref())?;
                    before = after;
                }
                "max-count" => max = Some(num_arg(v.as_ref())?),
                _ => {} // --color 等
            }
            i += 1;
            continue;
        }
        let fl: Vec<char> = a[1..].chars().collect();
        if fl.iter().all(|c| c.is_ascii_digit()) {
            let n: usize = a[1..].parse().unwrap_or(0);
            before = n;
            after = n;
            i += 1;
            continue;
        }
        let mut k = 0;
        while k < fl.len() {
            let c = fl[k];
            if "eABCm".contains(c) {
                let attached: String = fl[k + 1..].iter().collect();
                let v = if attached.is_empty() {
                    i += 1;
                    args.get(i).cloned()
                } else {
                    Some(attached)
                };
                match c {
                    'e' => pats.push(v.unwrap_or_default()),
                    'A' => after = num_arg(v.as_ref())?,
                    'B' => before = num_arg(v.as_ref())?,
                    'C' => {
                        after = num_arg(v.as_ref())?;
                        before = after;
                    }
                    _ => max = Some(num_arg(v.as_ref())?),
                }
                break;
            }
            match c {
                'i' | 'y' => ci = true,
                'v' => inv = true,
                'c' => count = true,
                'n' => num = true,
                'q' | 's' => quiet = true,
                'E' => ere = true,
                'F' => fixed = true,
                'w' => word = true,
                _ => {} // -o -h -H -r 之类，影响不大
            }
            k += 1;
        }
        i += 1;
    }
    if pats.is_empty() {
        if rest.is_empty() {
            return Err("Usage: grep [OPTION]... PATTERNS [FILE]...\nTry 'grep --help' for more information.".into());
        }
        pats.push(rest.remove(0));
    }
    let matchers: Vec<Matcher> = pats
        .iter()
        .map(|p| -> Result<Matcher, String> {
            if fixed {
                let p = if ci { p.to_lowercase() } else { p.clone() };
                Ok(Box::new(move |s: &str| {
                    let s = if ci { s.to_lowercase() } else { s.to_string() };
                    if word {
                        word_find(&s, &p)
                    } else {
                        s.contains(&p)
                    }
                }))
            } else {
                let src = if word {
                    format!("\\b{p}\\b")
                } else {
                    p.clone()
                };
                let re = Regex::new(&src, ere, ci)?;
                Ok(Box::new(move |s: &str| re.is_match(s)))
            }
        })
        .collect::<Result<_, _>>()?;
    let hits: Vec<bool> = input
        .iter()
        .map(|l| matchers.iter().any(|m| m(l)) != inv)
        .collect();
    let mut chosen: Vec<usize> = hits
        .iter()
        .enumerate()
        .filter(|(_, h)| **h)
        .map(|(k, _)| k)
        .collect();
    if let Some(m) = max {
        chosen.truncate(m);
    }
    let status = if chosen.is_empty() { 1 } else { 0 };
    if quiet {
        return Ok((vec![], status));
    }
    if count {
        return Ok((vec![chosen.len().to_string()], status));
    }
    let mut show = vec![0u8; input.len()]; // 0 不显示，1 上下文，2 命中
    for &k in &chosen {
        let hi = (k + after).min(input.len().saturating_sub(1));
        for v in &mut show[k.saturating_sub(before)..=hi] {
            *v = (*v).max(1);
        }
        show[k] = 2;
    }
    let mut out = Vec::new();
    let mut prev: Option<usize> = None;
    for (k, l) in input.iter().enumerate() {
        if show[k] == 0 {
            continue;
        }
        if (before > 0 || after > 0) && prev.is_some_and(|p| k > p + 1) {
            out.push("--".to_string());
        }
        prev = Some(k);
        if num {
            let sep = if show[k] == 2 { ':' } else { '-' };
            out.push(format!("{}{sep}{l}", k + 1));
        } else {
            out.push(l.clone());
        }
    }
    Ok((out, status))
}

fn word_find(s: &str, w: &str) -> bool {
    let is_w = |c: char| c.is_alphanumeric() || c == '_';
    let mut start = 0;
    while let Some(pos) = s[start..].find(w) {
        let a = start + pos;
        let b = a + w.len();
        let before_ok = s[..a].chars().next_back().is_none_or(|c| !is_w(c));
        let after_ok = s[b..].chars().next().is_none_or(|c| !is_w(c));
        if before_ok && after_ok {
            return true;
        }
        start = a + w.len().max(1);
        if start > s.len() {
            break;
        }
    }
    false
}

// ---------------------------------------------------------------- 小正则

/// 够 grep 用的正则：`. * + ? ^ $ [] [^] | () {n,m}`、`\d \w \s \b`。
/// `ere` 为 false 时按 grep 默认的基本正则：`+ ? | ( )` 要加反斜杠才是元字符。
#[derive(Debug, Clone)]
pub struct Regex {
    alts: Vec<Vec<Piece>>,
    ci: bool,
}

#[derive(Debug, Clone)]
enum Node {
    Lit(char),
    Any,
    Class(Vec<(char, char)>, bool),
    Start,
    End,
    WordB,
    Group(Vec<Vec<Piece>>),
}

#[derive(Debug, Clone)]
struct Piece {
    node: Node,
    min: u32,
    max: u32,
}

const UNMATCHED_PAREN: &str = "grep: Unmatched ( or \\(";

impl Regex {
    pub fn new(pat: &str, ere: bool, ci: bool) -> Result<Regex, String> {
        let chars: Vec<char> = pat.chars().collect();
        let mut p = Parser {
            c: &chars,
            i: 0,
            ere,
        };
        let alts = p.alts(0)?;
        if p.i < chars.len() {
            return Err("grep: Unmatched ) or \\)".into());
        }
        Ok(Regex { alts, ci })
    }

    pub fn is_match(&self, s: &str) -> bool {
        let t: Vec<char> = s.chars().collect();
        (0..=t.len()).any(|st| self.alts.iter().any(|a| self.seq(a, &t, st, &|_| true)))
    }

    fn eqc(&self, a: char, b: char) -> bool {
        a == b || (self.ci && a.to_lowercase().eq(b.to_lowercase()))
    }

    fn in_class(&self, ranges: &[(char, char)], neg: bool, c: char) -> bool {
        let test = |c: char| ranges.iter().any(|&(a, b)| c >= a && c <= b);
        let hit =
            test(c) || (self.ci && (c.to_lowercase().any(test) || c.to_uppercase().any(test)));
        hit != neg
    }

    fn seq(&self, p: &[Piece], t: &[char], i: usize, k: &dyn Fn(usize) -> bool) -> bool {
        match p.split_first() {
            None => k(i),
            Some((first, rest)) => self.rep(first, 0, t, i, &|j| self.seq(rest, t, j, k)),
        }
    }

    fn rep(&self, pc: &Piece, n: u32, t: &[char], i: usize, k: &dyn Fn(usize) -> bool) -> bool {
        if n < pc.max
            && self.node(&pc.node, t, i, &|j| {
                if j == i && n >= pc.min {
                    false
                } else {
                    self.rep(pc, n + 1, t, j, k)
                }
            })
        {
            return true;
        }
        n >= pc.min && k(i)
    }

    fn node(&self, nd: &Node, t: &[char], i: usize, k: &dyn Fn(usize) -> bool) -> bool {
        let is_w = |c: char| c.is_alphanumeric() || c == '_';
        match nd {
            Node::Lit(c) => i < t.len() && self.eqc(t[i], *c) && k(i + 1),
            Node::Any => i < t.len() && k(i + 1),
            Node::Class(r, neg) => i < t.len() && self.in_class(r, *neg, t[i]) && k(i + 1),
            Node::Start => i == 0 && k(i),
            Node::End => i == t.len() && k(i),
            Node::WordB => {
                let a = i > 0 && is_w(t[i - 1]);
                let b = i < t.len() && is_w(t[i]);
                a != b && k(i)
            }
            Node::Group(alts) => alts.iter().any(|a| self.seq(a, t, i, k)),
        }
    }
}

struct Parser<'a> {
    c: &'a [char],
    i: usize,
    ere: bool,
}

impl Parser<'_> {
    fn peek(&self, n: usize) -> Option<char> {
        self.c.get(self.i + n).copied()
    }

    /// 当前位置是不是某个元字符（考虑 BRE 的反斜杠写法）。
    fn at_meta(&self, m: char) -> bool {
        if self.ere {
            self.peek(0) == Some(m)
        } else {
            self.peek(0) == Some('\\') && self.peek(1) == Some(m)
        }
    }

    fn eat_meta(&mut self, m: char) -> bool {
        if self.at_meta(m) {
            self.i += if self.ere { 1 } else { 2 };
            true
        } else {
            false
        }
    }

    fn alts(&mut self, depth: usize) -> Result<Vec<Vec<Piece>>, String> {
        let mut alts = vec![self.seq(depth)?];
        while self.eat_meta('|') {
            alts.push(self.seq(depth)?);
        }
        Ok(alts)
    }

    fn seq(&mut self, depth: usize) -> Result<Vec<Piece>, String> {
        let mut out: Vec<Piece> = Vec::new();
        loop {
            if self.i >= self.c.len() || self.at_meta('|') || (depth > 0 && self.at_meta(')')) {
                return Ok(out);
            }
            if depth == 0 && self.at_meta(')') {
                return Err("grep: Unmatched ) or \\)".into());
            }
            let c = self.c[self.i];
            // 量词
            let quant = if c == '*' && !out.is_empty() {
                self.i += 1;
                Some((0, u32::MAX))
            } else if !out.is_empty() && self.at_meta('+') {
                self.eat_meta('+');
                Some((1, u32::MAX))
            } else if !out.is_empty() && self.at_meta('?') {
                self.eat_meta('?');
                Some((0, 1))
            } else if self.ere && c == '{' && !out.is_empty() {
                self.interval()
            } else {
                None
            };
            if let Some((min, max)) = quant {
                let last = out.last_mut().unwrap();
                last.min = min;
                last.max = max;
                continue;
            }
            let node = if self.eat_meta('(') {
                let g = self.alts(depth + 1)?;
                if !self.eat_meta(')') {
                    return Err(UNMATCHED_PAREN.into());
                }
                Node::Group(g)
            } else {
                self.i += 1;
                match c {
                    '.' => Node::Any,
                    '^' if out.is_empty() => Node::Start,
                    '$' if self.i >= self.c.len() || self.at_meta('|') || self.at_meta(')') => {
                        Node::End
                    }
                    '[' => self.class()?,
                    '\\' => {
                        let e = self.peek(0).ok_or("grep: Trailing backslash")?;
                        self.i += 1;
                        match e {
                            'd' => Node::Class(vec![('0', '9')], false),
                            'D' => Node::Class(vec![('0', '9')], true),
                            'w' => Node::Class(WORD.to_vec(), false),
                            'W' => Node::Class(WORD.to_vec(), true),
                            's' => Node::Class(SPACE.to_vec(), false),
                            'S' => Node::Class(SPACE.to_vec(), true),
                            'b' => Node::WordB,
                            't' => Node::Lit('\t'),
                            x => Node::Lit(x),
                        }
                    }
                    x => Node::Lit(x),
                }
            };
            out.push(Piece {
                node,
                min: 1,
                max: 1,
            });
        }
    }

    /// `{n}`、`{n,}`、`{n,m}`；写得不对就当普通字符。
    fn interval(&mut self) -> Option<(u32, u32)> {
        let rest: String = self.c[self.i..].iter().collect();
        let end = rest.find('}')?;
        let body = &rest[1..end];
        let (a, b) = match body.split_once(',') {
            Some((a, b)) => (
                a.parse().ok()?,
                if b.is_empty() {
                    u32::MAX
                } else {
                    b.parse().ok()?
                },
            ),
            None => {
                let n = body.parse().ok()?;
                (n, n)
            }
        };
        self.i += rest[..=end].chars().count();
        Some((a, b))
    }

    fn class(&mut self) -> Result<Node, String> {
        let err = "grep: Unmatched [, [^, [:, [., or [=";
        let mut neg = false;
        if self.peek(0) == Some('^') {
            neg = true;
            self.i += 1;
        }
        let mut ranges = Vec::new();
        let mut first = true;
        loop {
            let c = self.peek(0).ok_or(err)?;
            if c == ']' && !first {
                self.i += 1;
                break;
            }
            first = false;
            if c == '[' && self.peek(1) == Some(':') {
                let rest: String = self.c[self.i..].iter().collect();
                let end = rest.find(":]").ok_or(err)?;
                let name = &rest[2..end];
                ranges.extend_from_slice(match name {
                    "digit" => &[('0', '9')][..],
                    "alpha" => &[('a', 'z'), ('A', 'Z')][..],
                    "alnum" => &[('a', 'z'), ('A', 'Z'), ('0', '9')][..],
                    "upper" => &[('A', 'Z')][..],
                    "lower" => &[('a', 'z')][..],
                    "space" => SPACE,
                    "xdigit" => &[('0', '9'), ('a', 'f'), ('A', 'F')][..],
                    "punct" => &[('!', '/'), (':', '@'), ('[', '`'), ('{', '~')][..],
                    _ => return Err("grep: Invalid character class name".into()),
                });
                self.i += rest[..end + 2].chars().count();
                continue;
            }
            self.i += 1;
            if self.peek(0) == Some('-') && self.peek(1).is_some_and(|n| n != ']') {
                let hi = self.peek(1).unwrap();
                self.i += 2;
                ranges.push((c, hi));
            } else {
                ranges.push((c, c));
            }
        }
        Ok(Node::Class(ranges, neg))
    }
}

const WORD: &[(char, char)] = &[('a', 'z'), ('A', 'Z'), ('0', '9'), ('_', '_')];
const SPACE: &[(char, char)] = &[(' ', ' '), ('\t', '\t'), ('\r', '\r'), ('\n', '\n')];

// ---------------------------------------------------------------- awk

/// 值班时常用的那点 awk：`{print $1}`、`-F:`、`/re/`、`$3 > 100`、`NR>1`、
/// `{s+=$2} END {print s}`、`{print $NF}`。
fn awk(args: &[String], input: Vec<String>) -> Result<(Vec<String>, i32), String> {
    let mut fs: Option<String> = None;
    let mut prog: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "-F" {
            fs = args.get(i + 1).cloned();
            i += 2;
            continue;
        }
        if let Some(v) = a.strip_prefix("-F") {
            fs = Some(v.into());
        } else if a == "-v" {
            i += 1; // 变量赋值，忽略
        } else if prog.is_none() {
            prog = Some(a.clone());
        }
        i += 1;
    }
    let prog = prog.ok_or("usage: awk [-F fs][-v var=value][prog | -f progfile][file ...]")?;
    let fs = fs.map(|f| if f == "\\t" { "\t".to_string() } else { f });
    let rules = awk_parse(&prog).map_err(|e| {
        format!("awk: syntax error at source line 1\n context is\n\t{prog}\nawk: {e}")
    })?;
    let mut env = AwkEnv {
        vars: Default::default(),
        out: Vec::new(),
        fs,
        fields: vec![],
        nr: 0,
    };
    for r in rules.iter().filter(|r| matches!(r.pat, AwkPat::Begin)) {
        env.run(&r.body, "");
    }
    for line in &input {
        env.nr += 1;
        env.split(line);
        for r in &rules {
            let hit = match &r.pat {
                AwkPat::Begin | AwkPat::End => false,
                AwkPat::All => true,
                AwkPat::Expr(e) => env.eval(e, line).truthy(),
            };
            if hit {
                env.run(&r.body, line);
            }
        }
    }
    for r in rules.iter().filter(|r| matches!(r.pat, AwkPat::End)) {
        env.run(&r.body, "");
    }
    Ok((env.out, 0))
}

#[derive(Debug, Clone)]
enum AwkPat {
    Begin,
    End,
    All,
    Expr(AExpr),
}

#[derive(Debug, Clone)]
struct AwkRule {
    pat: AwkPat,
    body: Vec<AStmt>,
}

#[derive(Debug, Clone)]
enum AStmt {
    Print(Vec<AExpr>),
    Assign(String, Option<char>, AExpr),
    Incr(String, f64),
}

#[derive(Debug, Clone)]
enum AExpr {
    Num(f64),
    Str(String),
    Var(String),
    Field(Box<AExpr>),
    Re(String),
    Not(Box<AExpr>),
    Bin(Box<AExpr>, String, Box<AExpr>),
    Concat(Vec<AExpr>),
}

#[derive(Debug, Clone)]
enum AVal {
    N(f64),
    S(String),
}

impl AVal {
    fn num(&self) -> f64 {
        match self {
            AVal::N(n) => *n,
            AVal::S(s) => leading_num(s, false),
        }
    }
    fn text(&self) -> String {
        match self {
            AVal::N(n) => fmt_num(*n),
            AVal::S(s) => s.clone(),
        }
    }
    fn truthy(&self) -> bool {
        match self {
            AVal::N(n) => *n != 0.0,
            AVal::S(s) => !s.is_empty(),
        }
    }
    fn looks_num(&self) -> bool {
        match self {
            AVal::N(_) => true,
            AVal::S(s) => !s.trim().is_empty() && s.trim().parse::<f64>().is_ok(),
        }
    }
}

fn fmt_num(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e16 {
        format!("{}", n as i64)
    } else {
        let s = format!("{n:.6}");
        let s = s.trim_end_matches('0').trim_end_matches('.');
        s.to_string()
    }
}

struct AwkEnv {
    vars: std::collections::HashMap<String, AVal>,
    out: Vec<String>,
    fs: Option<String>,
    fields: Vec<String>,
    nr: usize,
}

impl AwkEnv {
    fn split(&mut self, line: &str) {
        self.fields = match &self.fs {
            Some(f) if f != " " => line.split(f.as_str()).map(String::from).collect(),
            _ => line.split_whitespace().map(String::from).collect(),
        };
    }

    fn run(&mut self, body: &[AStmt], line: &str) {
        for s in body {
            match s {
                AStmt::Print(es) => {
                    let text = if es.is_empty() {
                        line.to_string()
                    } else {
                        es.iter()
                            .map(|e| self.eval(e, line).text())
                            .collect::<Vec<_>>()
                            .join(" ")
                    };
                    self.out.push(text);
                }
                AStmt::Assign(v, op, e) => {
                    let rhs = self.eval(e, line);
                    let cur = self.vars.get(v).cloned().unwrap_or(AVal::N(0.0));
                    let val = match op {
                        None => rhs,
                        Some('+') => AVal::N(cur.num() + rhs.num()),
                        Some('-') => AVal::N(cur.num() - rhs.num()),
                        Some('*') => AVal::N(cur.num() * rhs.num()),
                        Some(_) => AVal::N(cur.num() / rhs.num()),
                    };
                    self.vars.insert(v.clone(), val);
                }
                AStmt::Incr(v, d) => {
                    let cur = self.vars.get(v).map(|x| x.num()).unwrap_or(0.0);
                    self.vars.insert(v.clone(), AVal::N(cur + d));
                }
            }
        }
    }

    fn eval(&self, e: &AExpr, line: &str) -> AVal {
        match e {
            AExpr::Num(n) => AVal::N(*n),
            AExpr::Str(s) => AVal::S(s.clone()),
            AExpr::Var(v) => match v.as_str() {
                "NR" => AVal::N(self.nr as f64),
                "NF" => AVal::N(self.fields.len() as f64),
                _ => self.vars.get(v).cloned().unwrap_or(AVal::S(String::new())),
            },
            AExpr::Field(k) => {
                let k = self.eval(k, line).num() as usize;
                if k == 0 {
                    AVal::S(line.into())
                } else {
                    AVal::S(self.fields.get(k - 1).cloned().unwrap_or_default())
                }
            }
            AExpr::Re(r) => {
                AVal::N(Regex::new(r, true, false).is_ok_and(|re| re.is_match(line)) as i32 as f64)
            }
            AExpr::Not(x) => AVal::N(!self.eval(x, line).truthy() as i32 as f64),
            AExpr::Concat(xs) => AVal::S(xs.iter().map(|x| self.eval(x, line).text()).collect()),
            AExpr::Bin(a, op, b) => {
                if op == "~" || op == "!~" {
                    let s = self.eval(a, line).text();
                    let pat = match &**b {
                        AExpr::Re(r) => r.clone(),
                        other => self.eval(other, line).text(),
                    };
                    let hit = Regex::new(&pat, true, false).is_ok_and(|re| re.is_match(&s));
                    return AVal::N((hit == (op == "~")) as i32 as f64);
                }
                if op == "&&" || op == "||" {
                    let l = self.eval(a, line).truthy();
                    let r = || self.eval(b, line).truthy();
                    let v = if op == "&&" { l && r() } else { l || r() };
                    return AVal::N(v as i32 as f64);
                }
                let (x, y) = (self.eval(a, line), self.eval(b, line));
                let n = |f: fn(f64, f64) -> f64| AVal::N(f(x.num(), y.num()));
                let cmp = |o: std::cmp::Ordering| {
                    let ord = if x.looks_num() && y.looks_num() {
                        x.num()
                            .partial_cmp(&y.num())
                            .unwrap_or(std::cmp::Ordering::Equal)
                    } else {
                        x.text().cmp(&y.text())
                    };
                    ord == o
                };
                match op.as_str() {
                    "+" => n(|a, b| a + b),
                    "-" => n(|a, b| a - b),
                    "*" => n(|a, b| a * b),
                    "/" => n(|a, b| if b == 0.0 { 0.0 } else { a / b }),
                    "%" => n(|a, b| if b == 0.0 { 0.0 } else { a % b }),
                    "==" => AVal::N(cmp(std::cmp::Ordering::Equal) as i32 as f64),
                    "!=" => AVal::N(!cmp(std::cmp::Ordering::Equal) as i32 as f64),
                    "<" => AVal::N(cmp(std::cmp::Ordering::Less) as i32 as f64),
                    ">" => AVal::N(cmp(std::cmp::Ordering::Greater) as i32 as f64),
                    "<=" => AVal::N(!cmp(std::cmp::Ordering::Greater) as i32 as f64),
                    ">=" => AVal::N(!cmp(std::cmp::Ordering::Less) as i32 as f64),
                    _ => AVal::N(0.0),
                }
            }
        }
    }
}

fn awk_parse(src: &str) -> Result<Vec<AwkRule>, String> {
    let mut p = AwkParser {
        c: src.chars().collect(),
        i: 0,
    };
    let mut rules = Vec::new();
    loop {
        p.ws();
        if p.i >= p.c.len() {
            break;
        }
        let pat = if p.kw("BEGIN") {
            AwkPat::Begin
        } else if p.kw("END") {
            AwkPat::End
        } else if p.peek() == Some('{') {
            AwkPat::All
        } else {
            AwkPat::Expr(p.expr()?)
        };
        p.ws();
        let body = if p.peek() == Some('{') {
            p.i += 1;
            let b = p.stmts()?;
            p.ws();
            if p.peek() != Some('}') {
                return Err("missing }".into());
            }
            p.i += 1;
            b
        } else {
            vec![AStmt::Print(vec![])]
        };
        rules.push(AwkRule { pat, body });
        p.ws();
        while p.peek() == Some(';') {
            p.i += 1;
            p.ws();
        }
    }
    if rules.is_empty() {
        return Err("empty program".into());
    }
    Ok(rules)
}

struct AwkParser {
    c: Vec<char>,
    i: usize,
}

impl AwkParser {
    fn peek(&self) -> Option<char> {
        self.c.get(self.i).copied()
    }
    fn ws(&mut self) {
        while self
            .peek()
            .is_some_and(|c| c == ' ' || c == '\t' || c == '\n')
        {
            self.i += 1;
        }
    }
    fn starts(&self, s: &str) -> bool {
        let t: String = self.c[self.i..].iter().take(s.chars().count()).collect();
        t == s
    }
    fn kw(&mut self, k: &str) -> bool {
        if self.starts(k)
            && !self
                .c
                .get(self.i + k.len())
                .is_some_and(|c| c.is_alphanumeric() || *c == '_')
        {
            self.i += k.len();
            true
        } else {
            false
        }
    }
    fn ident(&mut self) -> Option<String> {
        let st = self.i;
        while self
            .peek()
            .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            self.i += 1;
        }
        let s: String = self.c[st..self.i].iter().collect();
        if s.is_empty() || s.starts_with(|c: char| c.is_ascii_digit()) {
            self.i = st;
            return None;
        }
        Some(s)
    }

    fn stmts(&mut self) -> Result<Vec<AStmt>, String> {
        let mut out = Vec::new();
        loop {
            self.ws();
            match self.peek() {
                None | Some('}') => return Ok(out),
                Some(';') => {
                    self.i += 1;
                    continue;
                }
                _ => {}
            }
            if self.kw("print") {
                self.ws();
                let mut es = Vec::new();
                while !matches!(self.peek(), None | Some('}') | Some(';')) {
                    es.push(self.expr()?);
                    self.ws();
                    if self.peek() == Some(',') {
                        self.i += 1;
                        self.ws();
                    }
                }
                out.push(AStmt::Print(es));
                continue;
            }
            let st = self.i;
            if self.kw("printf") {
                return Err("printf is not supported, use print".into());
            }
            if let Some(v) = self.ident() {
                self.ws();
                if self.starts("++") || self.starts("--") {
                    let d = if self.starts("++") { 1.0 } else { -1.0 };
                    self.i += 2;
                    out.push(AStmt::Incr(v, d));
                    continue;
                }
                let mut done = false;
                for op in ["+=", "-=", "*=", "/=", "="] {
                    if self.starts(op) && !self.starts("==") {
                        self.i += op.len();
                        let e = self.expr()?;
                        let o = (op.len() == 2).then(|| op.chars().next().unwrap());
                        out.push(AStmt::Assign(v.clone(), o, e));
                        done = true;
                        break;
                    }
                }
                if !done {
                    self.i = st;
                    return Err(format!("unsupported statement near '{v}'"));
                }
                continue;
            }
            return Err(format!("unexpected '{}'", self.peek().unwrap_or(' ')));
        }
    }

    fn expr(&mut self) -> Result<AExpr, String> {
        self.logic()
    }

    fn logic(&mut self) -> Result<AExpr, String> {
        let mut l = self.cmp()?;
        loop {
            self.ws();
            let op = if self.starts("&&") {
                "&&"
            } else if self.starts("||") {
                "||"
            } else {
                return Ok(l);
            };
            self.i += 2;
            self.ws();
            let r = self.cmp()?;
            l = AExpr::Bin(Box::new(l), op.into(), Box::new(r));
        }
    }

    fn cmp(&mut self) -> Result<AExpr, String> {
        let l = self.concat()?;
        self.ws();
        for op in ["==", "!=", "<=", ">=", "!~", "~", "<", ">"] {
            if self.starts(op) {
                self.i += op.len();
                self.ws();
                let r = self.concat()?;
                return Ok(AExpr::Bin(Box::new(l), op.into(), Box::new(r)));
            }
        }
        Ok(l)
    }

    fn concat(&mut self) -> Result<AExpr, String> {
        let mut parts = vec![self.add()?];
        loop {
            let save = self.i;
            self.ws();
            match self.peek() {
                Some(c) if c == '$' || c == '"' || c == '(' || c.is_ascii_alphanumeric() => {
                    if self.starts("in ") {
                        self.i = save;
                        break;
                    }
                    parts.push(self.add()?);
                }
                _ => {
                    self.i = save;
                    break;
                }
            }
        }
        Ok(if parts.len() == 1 {
            parts.pop().unwrap()
        } else {
            AExpr::Concat(parts)
        })
    }

    fn add(&mut self) -> Result<AExpr, String> {
        let mut l = self.mul()?;
        loop {
            let save = self.i;
            self.ws();
            match self.peek() {
                Some(c @ ('+' | '-'))
                    if !self.starts("++")
                        && !self.starts("--")
                        && !self.starts("+=")
                        && !self.starts("-=") =>
                {
                    self.i += 1;
                    self.ws();
                    let r = self.mul()?;
                    l = AExpr::Bin(Box::new(l), c.to_string(), Box::new(r));
                }
                _ => {
                    self.i = save;
                    return Ok(l);
                }
            }
        }
    }

    fn mul(&mut self) -> Result<AExpr, String> {
        let mut l = self.unary()?;
        loop {
            let save = self.i;
            self.ws();
            match self.peek() {
                Some(c @ ('*' | '/' | '%')) if !self.starts("*=") && !self.starts("/=") => {
                    self.i += 1;
                    self.ws();
                    let r = self.unary()?;
                    l = AExpr::Bin(Box::new(l), c.to_string(), Box::new(r));
                }
                _ => {
                    self.i = save;
                    return Ok(l);
                }
            }
        }
    }

    fn unary(&mut self) -> Result<AExpr, String> {
        self.ws();
        match self.peek() {
            Some('!') => {
                self.i += 1;
                Ok(AExpr::Not(Box::new(self.unary()?)))
            }
            Some('-') => {
                self.i += 1;
                let x = self.unary()?;
                Ok(AExpr::Bin(
                    Box::new(AExpr::Num(0.0)),
                    "-".into(),
                    Box::new(x),
                ))
            }
            _ => self.primary(),
        }
    }

    fn primary(&mut self) -> Result<AExpr, String> {
        self.ws();
        let c = self.peek().ok_or("unexpected end of program")?;
        match c {
            '$' => {
                self.i += 1;
                let k = if self.peek() == Some('(') {
                    self.i += 1;
                    let e = self.expr()?;
                    self.ws();
                    if self.peek() != Some(')') {
                        return Err("missing )".into());
                    }
                    self.i += 1;
                    e
                } else {
                    self.primary()?
                };
                Ok(AExpr::Field(Box::new(k)))
            }
            '"' => {
                self.i += 1;
                let mut s = String::new();
                while let Some(ch) = self.peek() {
                    self.i += 1;
                    match ch {
                        '"' => return Ok(AExpr::Str(s)),
                        '\\' => {
                            let e = self.peek().unwrap_or('\\');
                            self.i += 1;
                            s.push(match e {
                                't' => '\t',
                                'n' => '\n',
                                x => x,
                            });
                        }
                        x => s.push(x),
                    }
                }
                Err("non-terminated string".into())
            }
            '/' => {
                self.i += 1;
                let mut s = String::new();
                while let Some(ch) = self.peek() {
                    self.i += 1;
                    if ch == '\\' && self.peek() == Some('/') {
                        s.push('/');
                        self.i += 1;
                    } else if ch == '/' {
                        return Ok(AExpr::Re(s));
                    } else {
                        s.push(ch);
                    }
                }
                Err("non-terminated regular expression".into())
            }
            '(' => {
                self.i += 1;
                let e = self.expr()?;
                self.ws();
                if self.peek() != Some(')') {
                    return Err("missing )".into());
                }
                self.i += 1;
                Ok(e)
            }
            d if d.is_ascii_digit() || d == '.' => {
                let st = self.i;
                while self.peek().is_some_and(|c| c.is_ascii_digit() || c == '.') {
                    self.i += 1;
                }
                let s: String = self.c[st..self.i].iter().collect();
                s.parse()
                    .map(AExpr::Num)
                    .map_err(|_| format!("bad number {s}"))
            }
            _ => match self.ident() {
                Some(v) => Ok(AExpr::Var(v)),
                None => Err(format!("unexpected '{c}'")),
            },
        }
    }
}

// ---------------------------------------------------------------- 测试

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(s: &str) -> Vec<String> {
        s.lines().map(String::from).collect()
    }
    fn run(stage: &str, input: &str) -> Vec<String> {
        apply_filter(stage, lines(input)).unwrap().0
    }

    #[test]
    fn chain_and_pipe_split() {
        let c = split_chain("cd /tmp && ls; echo 'a && b' || true");
        assert_eq!(
            c,
            vec![
                (Join::Seq, "cd /tmp".into()),
                (Join::And, "ls".into()),
                (Join::Seq, "echo 'a && b'".into()),
                (Join::Or, "true".into()),
            ]
        );
        assert_eq!(
            split_pipe("ps aux|grep 'a|b' | wc -l"),
            vec!["ps aux", "grep 'a|b'", "wc -l"]
        );
        assert_eq!(space_pipes("a|b"), "a | b");
    }

    #[test]
    fn loops_stay_together() {
        let c = join_compound(split_chain(
            "ls; while true; do renew x; sleep 60; done; echo hi",
        ));
        assert_eq!(
            c,
            vec![
                (Join::Seq, "ls".into()),
                (Join::Seq, "while true; do renew x; sleep 60; done".into()),
                (Join::Seq, "echo hi".into()),
            ]
        );
    }

    #[test]
    fn redirects() {
        assert_eq!(strip_stderr("kubectl logs x 2>&1"), "kubectl logs x");
        assert_eq!(strip_stderr("cmd 2> /dev/null"), "cmd");
        assert_eq!(
            split_redirect("echo hi > /tmp/a"),
            ("echo hi".into(), Some("/tmp/a".into()))
        );
        assert_eq!(
            split_redirect("ls >/dev/null"),
            ("ls".into(), Some("/dev/null".into()))
        );
    }

    #[test]
    fn regex_basics() {
        let r = |p: &str, ere: bool| Regex::new(p, ere, false).unwrap();
        assert!(r("err", false).is_match("an error"));
        assert!(r("^an", false).is_match("an error"));
        assert!(!r("^err", false).is_match("an error"));
        assert!(r("or$", false).is_match("an error"));
        assert!(r("e.r", false).is_match("eXr"));
        assert!(r("ab*c", false).is_match("ac"));
        assert!(r("a+", false).is_match("a+"));
        assert!(r("a+", true).is_match("aaa"));
        assert!(r("ERROR|WARN", true).is_match("x WARN y"));
        assert!(r("ERROR\\|WARN", false).is_match("x WARN y"));
        assert!(!r("ERROR|WARN", false).is_match("x WARN y"));
        assert!(r("(foo|bar)baz", true).is_match("barbaz"));
        assert!(r("[0-9]{3}", true).is_match("id 123"));
        assert!(!r("[0-9]{3}", true).is_match("id 12"));
        assert!(r("[[:digit:]]+", true).is_match("x9"));
        assert!(r("\\bkill\\b", false).is_match("pt kill now"));
        assert!(!r("\\bkill\\b", false).is_match("pt-killer"));
        assert!(Regex::new("error", false, true).unwrap().is_match("ERROR"));
        assert!(Regex::new("[abc", false, false).is_err());
        assert!(Regex::new("(a", true, false).is_err());
    }

    #[test]
    fn grep_options() {
        let input = "a ERROR 1\nb ok\nc error 2\nd ok\ne ok";
        assert_eq!(run("grep ERROR", input), vec!["a ERROR 1"]);
        assert_eq!(run("grep -i error", input), vec!["a ERROR 1", "c error 2"]);
        assert_eq!(run("grep -vi error", input), vec!["b ok", "d ok", "e ok"]);
        assert_eq!(run("grep -c ok", input), vec!["3"]);
        assert_eq!(
            run("grep -n -i error", input),
            vec!["1:a ERROR 1", "3:c error 2"]
        );
        assert_eq!(run("grep -A1 ERROR", input), vec!["a ERROR 1", "b ok"]);
        assert_eq!(
            run("grep -n -C1 'c error'", input),
            vec!["2-b ok", "3:c error 2", "4-d ok"]
        );
        assert_eq!(run("grep -E 'ERROR|error'", input).len(), 2);
        assert_eq!(run("grep -e ERROR -e 'd ok'", input).len(), 2);
        let (_, st) = apply_filter("grep nothing", lines(input)).unwrap();
        assert_eq!(st, 1);
        assert!(apply_filter("grep", lines(input)).is_err());
    }

    #[test]
    fn text_tools() {
        let input = "b 2\na 10\nc 1\na 10";
        assert_eq!(run("head -n 2", input), vec!["b 2", "a 10"]);
        assert_eq!(run("head -1", input), vec!["b 2"]);
        assert_eq!(run("tail -2", input), vec!["c 1", "a 10"]);
        assert_eq!(run("tail -n +3", input), vec!["c 1", "a 10"]);
        assert_eq!(run("wc -l", input), vec!["4"]);
        assert_eq!(run("sort", input), vec!["a 10", "a 10", "b 2", "c 1"]);
        assert_eq!(
            run("sort -k2 -n", input),
            vec!["c 1", "b 2", "a 10", "a 10"]
        );
        assert_eq!(run("sort -rn -k 2", input)[0], "a 10");
        assert_eq!(run("sort -u", input), vec!["a 10", "b 2", "c 1"]);
        assert_eq!(run("uniq -c", "x\nx\ny"), vec!["      2 x", "      1 y"]);
        assert_eq!(
            run("cut -d: -f1,3", "root:x:0:0\nbin:x:1:1"),
            vec!["root:0", "bin:1"]
        );
        assert_eq!(run("cut -c1-3", "abcdef"), vec!["abc"]);
        assert_eq!(run("column -t", "a bb\nccc d"), vec!["a    bb", "ccc  d"]);
        assert_eq!(run("sort -h", "1G\n10K\n2M"), vec!["10K", "2M", "1G"]);
    }

    #[test]
    fn awk_programs() {
        let input = "u1 GET 200 12\nu2 POST 500 30\nu1 GET 200 8";
        assert_eq!(run("awk '{print $1}'", input), vec!["u1", "u2", "u1"]);
        assert_eq!(run("awk '{print $NF, $1}'", input)[1], "30 u2");
        assert_eq!(run("awk '$3 == 500'", input), vec!["u2 POST 500 30"]);
        assert_eq!(run("awk '$4 > 10 {print $1}'", input), vec!["u1", "u2"]);
        assert_eq!(run("awk '/POST/ {print $2}'", input), vec!["POST"]);
        assert_eq!(run("awk '{s+=$4} END {print s}'", input), vec!["50"]);
        assert_eq!(
            run("awk '{s+=$4} END {print s/NR}'", input),
            vec!["16.666667"]
        );
        assert_eq!(
            run("awk 'NR>1 {print $1\":\"$3}'", input),
            vec!["u2:500", "u1:200"]
        );
        assert_eq!(run("awk -F: '{print $2}'", "a:b:c"), vec!["b"]);
        assert_eq!(run("awk 'END {print NR}'", input), vec!["3"]);
        assert_eq!(run("awk '$2 ~ /PO/ {print $(NF-1)}'", input), vec!["500"]);
        assert!(apply_filter("awk '{print $1'", lines(input)).is_err());
    }

    #[test]
    fn history_expansion() {
        let h: Vec<String> = vec![
            "ssh db".into(),
            "top".into(),
            "kubectl get pods -n prod".into(),
        ];
        assert_eq!(
            expand_history("!!", &h).unwrap().unwrap(),
            "kubectl get pods -n prod"
        );
        assert_eq!(
            expand_history("sudo !!", &h).unwrap().unwrap(),
            "sudo kubectl get pods -n prod"
        );
        assert_eq!(expand_history("!1", &h).unwrap().unwrap(), "ssh db");
        assert_eq!(expand_history("!-2", &h).unwrap().unwrap(), "top");
        assert_eq!(expand_history("!ss", &h).unwrap().unwrap(), "ssh db");
        assert_eq!(expand_history("echo !$", &h).unwrap().unwrap(), "echo prod");
        assert_eq!(
            expand_history("^get^describe", &h).unwrap().unwrap(),
            "kubectl describe pods -n prod"
        );
        assert!(expand_history("!nope", &h).is_err());
        assert_eq!(expand_history("echo 'hi!'", &h).unwrap(), None);
        assert_eq!(expand_history("a != b", &h).unwrap(), None);
    }

    #[test]
    fn paths() {
        let home = "/home/oncall";
        assert_eq!(resolve_path(home, home, "/var/log"), "/var/log");
        assert_eq!(resolve_path("/var/log", home, ".."), "/var");
        assert_eq!(
            resolve_path("/var/log", home, "nginx/../mysql"),
            "/var/log/mysql"
        );
        assert_eq!(resolve_path("/tmp", home, "~"), home);
        assert_eq!(
            resolve_path("/tmp", home, "~/scripts"),
            "/home/oncall/scripts"
        );
        assert_eq!(resolve_path("/", home, ".."), "/");
        assert_eq!(display_path("/home/oncall/scripts", home), "~/scripts");
        assert!(looks_like_file("runbook.md"));
        assert!(!looks_like_file("/var/log"));
    }
}
