//! 命令匹配模式。

#[derive(Debug, Clone, PartialEq)]
pub enum PatTok {
    /// 字面量，词内可含 `*` 通配。
    Lit(String),
    /// `prefix{name}suffix`
    Arg {
        prefix: String,
        name: String,
        suffix: String,
    },
    /// `{name...}` 捕获剩余所有词。
    Rest(String),
    /// `*`
    Any,
    /// `**`
    AnyRest,
}

#[derive(Debug, Clone)]
pub struct Pattern {
    pub src: String,
    pub toks: Vec<PatTok>,
}

pub type Captures = Vec<(String, String)>;

/// 简单的 shell 风格分词：空白分隔，支持单双引号。
pub fn tokenize(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut has = false;
    for c in input.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => cur.push(c),
            None if c == '\'' || c == '"' => {
                quote = Some(c);
                has = true;
            }
            None if c.is_whitespace() => {
                if has || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                    has = false;
                }
            }
            None => cur.push(c),
        }
    }
    if has || !cur.is_empty() {
        out.push(cur);
    }
    out
}

impl Pattern {
    pub fn parse(src: &str) -> Result<Pattern, String> {
        let mut toks = Vec::new();
        for w in src.split_whitespace() {
            let t = if w == "*" {
                PatTok::Any
            } else if w == "**" {
                PatTok::AnyRest
            } else if let (Some(a), Some(b)) = (w.find('{'), w.find('}')) {
                if b < a {
                    return Err(format!("模式 '{src}' 中 '{w}' 的花括号不配对"));
                }
                let inner = &w[a + 1..b];
                if let Some(name) = inner.strip_suffix("...") {
                    if a != 0 || b != w.len() - 1 {
                        return Err(format!("模式 '{src}'：{{x...}} 必须是独立的一个词"));
                    }
                    PatTok::Rest(name.into())
                } else {
                    PatTok::Arg {
                        prefix: w[..a].into(),
                        name: inner.into(),
                        suffix: w[b + 1..].into(),
                    }
                }
            } else {
                PatTok::Lit(w.into())
            };
            toks.push(t);
        }
        if toks.is_empty() {
            return Err("命令模式不能为空".into());
        }
        if let Some(i) = toks.iter().position(|t| matches!(t, PatTok::Rest(_))) {
            if i != toks.len() - 1 {
                return Err(format!("模式 '{src}'：{{x...}} 必须在最后"));
            }
        }
        Ok(Pattern {
            src: src.into(),
            toks,
        })
    }

    pub fn arg_names(&self) -> Vec<&str> {
        self.toks
            .iter()
            .filter_map(|t| match t {
                PatTok::Arg { name, .. } | PatTok::Rest(name) => Some(name.as_str()),
                _ => None,
            })
            .collect()
    }

    /// 模式里所有不带通配的字面量（`cd` 用它来判断哪些目录「存在」）。
    pub fn literals(&self) -> impl Iterator<Item = &str> {
        self.toks.iter().filter_map(|t| match t {
            PatTok::Lit(s) if !s.contains('*') => Some(s.as_str()),
            _ => None,
        })
    }

    pub fn first_lit(&self) -> Option<&str> {
        match self.toks.first() {
            Some(PatTok::Lit(s)) => Some(s),
            _ => None,
        }
    }

    /// `ci` 为真表示 SQL 客户端里：不分大小写，而且 `<` `>` `|` 只是比较运算符，
    /// 通配符可以吞下它们（`WHERE created_at < '…'`）。
    pub fn matches(&self, input: &[String], ci: bool) -> Option<Captures> {
        let mut caps = Vec::new();
        if m(&self.toks, input, ci, ci, &mut caps) {
            Some(caps)
        } else {
            None
        }
    }

    /// 补全用：模式在第一个参数/通配符之前的部分。
    pub fn literal_prefix(&self) -> String {
        let mut out = Vec::new();
        for t in &self.toks {
            match t {
                PatTok::Lit(s) if !s.contains('*') => out.push(s.clone()),
                PatTok::Lit(s) => {
                    out.push(s[..s.find('*').unwrap()].to_string());
                    return out.join(" ");
                }
                PatTok::Arg { prefix, .. } => {
                    out.push(prefix.clone());
                    return out.join(" ");
                }
                _ => {
                    out.push(String::new());
                    return out.join(" ");
                }
            }
        }
        out.join(" ")
    }
}

fn eq(a: &str, b: &str, ci: bool) -> bool {
    if ci {
        a.eq_ignore_ascii_case(b) || a.to_lowercase() == b.to_lowercase()
    } else {
        a == b
    }
}

/// 词内通配：`*` 匹配任意字符串。
pub fn glob(pat: &str, s: &str, ci: bool) -> bool {
    let (p, s) = if ci {
        (pat.to_lowercase(), s.to_lowercase())
    } else {
        (pat.into(), s.into())
    };
    let p: Vec<char> = p.chars().collect();
    let s: Vec<char> = s.chars().collect();
    fn go(p: &[char], s: &[char]) -> bool {
        match p.first() {
            None => s.is_empty(),
            Some('*') => (0..=s.len()).any(|i| go(&p[1..], &s[i..])),
            Some(c) => s.first() == Some(c) && go(&p[1..], &s[1..]),
        }
    }
    go(&p, &s)
}

fn strip_affix<'a>(w: &'a str, prefix: &str, suffix: &str, ci: bool) -> Option<&'a str> {
    if w.len() < prefix.len() + suffix.len() {
        return None;
    }
    let (head, rest) = (w.get(..prefix.len())?, w.get(prefix.len()..)?);
    if !eq(head, prefix, ci) {
        return None;
    }
    let cut = rest.len() - suffix.len();
    let (mid, tail) = (rest.get(..cut)?, rest.get(cut..)?);
    if !eq(tail, suffix, ci) || mid.is_empty() {
        return None;
    }
    Some(mid)
}

/// shell 的操作符：管道、串联、重定向。通配符和参数不会吞掉它们，
/// 只有模式里写明的字面量才能匹配（比如 `awk ** | **`）；
/// 模式里写明的操作符之后，通配符就可以吞掉后面的所有内容了。
pub fn is_op(w: &str) -> bool {
    matches!(w, "|" | "||" | "&&" | ";" | "&" | "<" | "<<")
        || ["&>", ">", "1>", "2>"].iter().any(|p| w.starts_with(p))
}

fn m(p: &[PatTok], s: &[String], ci: bool, ops: bool, caps: &mut Captures) -> bool {
    let Some(first) = p.first() else {
        return s.is_empty();
    };
    let free = if ops {
        s.len()
    } else {
        s.iter().position(|w| is_op(w)).unwrap_or(s.len())
    };
    match first {
        PatTok::AnyRest => (0..=free).any(|i| {
            let mark = caps.len();
            if m(&p[1..], &s[i..], ci, ops, caps) {
                true
            } else {
                caps.truncate(mark);
                false
            }
        }),
        PatTok::Rest(name) => {
            if s.is_empty() || free < s.len() {
                return false;
            }
            caps.push((name.clone(), s.join(" ")));
            true
        }
        _ if s.is_empty() => false,
        PatTok::Any | PatTok::Arg { .. } if free == 0 => false,
        PatTok::Any => m(&p[1..], &s[1..], ci, ops, caps),
        PatTok::Lit(l) => {
            let ok = if l.contains('*') {
                glob(l, &s[0], ci)
            } else {
                eq(l, &s[0], ci)
            };
            ok && m(&p[1..], &s[1..], ci, ops || is_op(l), caps)
        }
        PatTok::Arg {
            prefix,
            name,
            suffix,
        } => match strip_affix(&s[0], prefix, suffix, ci) {
            Some(v) => {
                caps.push((name.clone(), v.to_string()));
                if m(&p[1..], &s[1..], ci, ops, caps) {
                    true
                } else {
                    caps.pop();
                    false
                }
            }
            None => false,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> Vec<String> {
        tokenize(s)
    }

    #[test]
    fn tokenizer_quotes() {
        assert_eq!(
            t(r#"incident update "数据库 已恢复""#),
            vec!["incident", "update", "数据库 已恢复"]
        );
        assert_eq!(t("  top   -c "), vec!["top", "-c"]);
    }

    #[test]
    fn literal_case() {
        let p = Pattern::parse("SHOW PROCESSLIST").unwrap();
        assert!(p.matches(&t("show processlist"), true).is_some());
        assert!(p.matches(&t("show processlist"), false).is_none());
    }

    #[test]
    fn args_with_affix() {
        let p = Pattern::parse("kubectl scale deploy/order-api --replicas={n}").unwrap();
        let c = p
            .matches(&t("kubectl scale deploy/order-api --replicas=12"), false)
            .unwrap();
        assert_eq!(c, vec![("n".to_string(), "12".to_string())]);
        assert!(p
            .matches(&t("kubectl scale deploy/order-api --replicas="), false)
            .is_none());
    }

    #[test]
    fn globs_and_rest() {
        let p = Pattern::parse("tail ** /opt/jobs/logs/*.log").unwrap();
        assert!(p
            .matches(&t("tail -n 200 /opt/jobs/logs/daily_report.log"), false)
            .is_some());
        assert!(p
            .matches(&t("tail /opt/jobs/logs/daily_report.log"), false)
            .is_some());
        assert!(p.matches(&t("tail /var/log/x"), false).is_none());

        let p = Pattern::parse("incident update {msg...}").unwrap();
        let c = p.matches(&t("incident update 正在 排查"), false).unwrap();
        assert_eq!(c[0].1, "正在 排查");
    }

    #[test]
    fn prefix_for_completion() {
        assert_eq!(
            Pattern::parse("KILL {id}").unwrap().literal_prefix(),
            "KILL "
        );
        assert_eq!(
            Pattern::parse("kubectl scale deploy/order-api --replicas={n}")
                .unwrap()
                .literal_prefix(),
            "kubectl scale deploy/order-api --replicas="
        );
        assert_eq!(
            Pattern::parse("crontab -l").unwrap().literal_prefix(),
            "crontab -l"
        );
    }

    #[test]
    fn wildcards_stop_at_shell_operators() {
        let p = |s: &str| Pattern::parse(s).unwrap();
        assert!(p("kubectl logs **")
            .matches(&t("kubectl logs x"), false)
            .is_some());
        assert!(p("kubectl logs **")
            .matches(&t("kubectl logs x | grep e"), false)
            .is_none());
        assert!(p("echo {x...}").matches(&t("echo a > f"), false).is_none());
        assert!(p("cat {f}").matches(&t("cat |"), false).is_none());
        // 模式里写明了 | 以后，后面的通配符可以吞掉整条管道
        assert!(p("awk ** | **")
            .matches(&t("awk x f | sort | uniq -c"), false)
            .is_some());
        assert!(p("echo ** >> /etc/x")
            .matches(&t("echo a >> /etc/x"), false)
            .is_some());
    }
}
