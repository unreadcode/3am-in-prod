//! 剧本里使用的小型表达式语言。
//!
//! 语法：数字、'字符串' / "字符串"、true/false、变量名、
//! `+ - * / %`、`== != < <= > >=`、`&& || !`、`cond ? a : b`、函数调用 `f(a, b)`。
//! 加载剧本时解析为 AST，运行时求值；宿主（游戏）通过 [`Env`] 提供变量和带副作用的函数。

use crate::value::{fmt_num, Value};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UnOp {
    Neg,
    Not,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Lit(Value),
    Ident(String),
    Unary(UnOp, Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Ternary(Box<Expr>, Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
}

/// 纯函数（由表达式语言自身实现）。
pub const PURE_FUNCS: &[&str] = &[
    "min", "max", "clamp", "abs", "floor", "ceil", "round", "pow", "sqrt", "fixed", "pad", "padr",
    "zpad", "money", "int", "range", "len", "contains", "lower", "upper", "str", "commas", "hhmm",
    "mb",
];

/// 宿主函数（由游戏实现，可能读取历史或消耗随机数）。
pub const HOST_FUNCS: &[&str] = &[
    "noise", "rand", "rand_int", "chance", "did", "count", "since", "found",
];

pub trait Env {
    fn lookup(&self, name: &str) -> Option<Value>;
    fn call_host(&mut self, name: &str, args: &[Value]) -> Result<Value, String>;
}

pub type Locals = Vec<(String, Value)>;

// ---------------------------------------------------------------- 词法

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Str(String),
    Ident(String),
    Op(&'static str),
    Eof,
}

fn lex(src: &str) -> Result<Vec<Tok>, String> {
    let chars: Vec<char> = src.chars().collect();
    let mut i = 0;
    let mut out = Vec::new();
    const OPS: &[&str] = &[
        "==", "!=", "<=", ">=", "&&", "||", "+", "-", "*", "/", "%", "<", ">", "!", "(", ")", ",",
        "?", ":",
    ];
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c.is_ascii_digit() || (c == '.' && chars.get(i + 1).is_some_and(|d| d.is_ascii_digit()))
        {
            let start = i;
            while i < chars.len()
                && (chars[i].is_ascii_digit() || chars[i] == '.' || chars[i] == '_')
            {
                i += 1;
            }
            let s: String = chars[start..i].iter().filter(|c| **c != '_').collect();
            let n = s.parse::<f64>().map_err(|_| format!("无效数字 '{s}'"))?;
            out.push(Tok::Num(n));
            continue;
        }
        if c == '\'' || c == '"' {
            let q = c;
            i += 1;
            let mut s = String::new();
            loop {
                match chars.get(i) {
                    None => return Err("字符串缺少结束引号".into()),
                    Some(&ch) if ch == q => {
                        i += 1;
                        break;
                    }
                    Some('\\') => {
                        match chars.get(i + 1) {
                            Some('n') => s.push('\n'),
                            Some(&e) => s.push(e),
                            None => return Err("字符串缺少结束引号".into()),
                        }
                        i += 2;
                    }
                    Some(&ch) => {
                        s.push(ch);
                        i += 1;
                    }
                }
            }
            out.push(Tok::Str(s));
            continue;
        }
        if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            out.push(Tok::Ident(chars[start..i].iter().collect()));
            continue;
        }
        let rest: String = chars[i..chars.len().min(i + 2)].iter().collect();
        if let Some(op) = OPS.iter().find(|op| rest.starts_with(**op)) {
            out.push(Tok::Op(op));
            i += op.chars().count();
            continue;
        }
        return Err(format!("无法识别的字符 '{c}'"));
    }
    out.push(Tok::Eof);
    Ok(out)
}

// ---------------------------------------------------------------- 语法（Pratt）

struct Parser {
    toks: Vec<Tok>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> &Tok {
        &self.toks[self.pos]
    }
    fn next(&mut self) -> Tok {
        let t = self.toks[self.pos].clone();
        if self.pos < self.toks.len() - 1 {
            self.pos += 1;
        }
        t
    }
    fn expect_op(&mut self, op: &str) -> Result<(), String> {
        match self.next() {
            Tok::Op(o) if o == op => Ok(()),
            t => Err(format!("期望 '{op}'，得到 {t:?}")),
        }
    }

    fn expr(&mut self) -> Result<Expr, String> {
        let cond = self.binary(0)?;
        if self.peek() == &Tok::Op("?") {
            self.next();
            let a = self.expr()?;
            self.expect_op(":")?;
            let b = self.expr()?;
            return Ok(Expr::Ternary(Box::new(cond), Box::new(a), Box::new(b)));
        }
        Ok(cond)
    }

    fn binary(&mut self, min_prec: u8) -> Result<Expr, String> {
        let mut lhs = self.unary()?;
        loop {
            let (op, prec) = match self.peek() {
                Tok::Op("||") => (BinOp::Or, 1),
                Tok::Op("&&") => (BinOp::And, 2),
                Tok::Op("==") => (BinOp::Eq, 3),
                Tok::Op("!=") => (BinOp::Ne, 3),
                Tok::Op("<") => (BinOp::Lt, 4),
                Tok::Op("<=") => (BinOp::Le, 4),
                Tok::Op(">") => (BinOp::Gt, 4),
                Tok::Op(">=") => (BinOp::Ge, 4),
                Tok::Op("+") => (BinOp::Add, 5),
                Tok::Op("-") => (BinOp::Sub, 5),
                Tok::Op("*") => (BinOp::Mul, 6),
                Tok::Op("/") => (BinOp::Div, 6),
                Tok::Op("%") => (BinOp::Rem, 6),
                _ => break,
            };
            if prec < min_prec {
                break;
            }
            self.next();
            let rhs = self.binary(prec + 1)?;
            lhs = Expr::Binary(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn unary(&mut self) -> Result<Expr, String> {
        match self.peek() {
            Tok::Op("-") => {
                self.next();
                Ok(Expr::Unary(UnOp::Neg, Box::new(self.unary()?)))
            }
            Tok::Op("!") => {
                self.next();
                Ok(Expr::Unary(UnOp::Not, Box::new(self.unary()?)))
            }
            _ => self.primary(),
        }
    }

    fn primary(&mut self) -> Result<Expr, String> {
        match self.next() {
            Tok::Num(n) => Ok(Expr::Lit(Value::Num(n))),
            Tok::Str(s) => Ok(Expr::Lit(Value::Str(s))),
            Tok::Ident(id) if id == "true" => Ok(Expr::Lit(Value::Bool(true))),
            Tok::Ident(id) if id == "false" => Ok(Expr::Lit(Value::Bool(false))),
            Tok::Ident(id) => {
                if self.peek() == &Tok::Op("(") {
                    self.next();
                    let mut args = Vec::new();
                    if self.peek() != &Tok::Op(")") {
                        loop {
                            args.push(self.expr()?);
                            if self.peek() == &Tok::Op(",") {
                                self.next();
                            } else {
                                break;
                            }
                        }
                    }
                    self.expect_op(")")?;
                    Ok(Expr::Call(id, args))
                } else {
                    Ok(Expr::Ident(id))
                }
            }
            Tok::Op("(") => {
                let e = self.expr()?;
                self.expect_op(")")?;
                Ok(e)
            }
            t => Err(format!("意外的符号 {t:?}")),
        }
    }
}

pub fn parse(src: &str) -> Result<Expr, String> {
    let toks = lex(src)?;
    let mut p = Parser { toks, pos: 0 };
    let e = p.expr()?;
    if p.peek() != &Tok::Eof {
        return Err(format!("表达式末尾有多余内容：{:?}", p.peek()));
    }
    Ok(e)
}

// ---------------------------------------------------------------- 静态检查辅助

impl Expr {
    /// 收集所有变量名引用。
    pub fn idents<'a>(&'a self, out: &mut Vec<&'a str>) {
        match self {
            Expr::Lit(_) => {}
            Expr::Ident(n) => out.push(n),
            Expr::Unary(_, e) => e.idents(out),
            Expr::Binary(_, a, b) => {
                a.idents(out);
                b.idents(out);
            }
            Expr::Ternary(c, a, b) => {
                c.idents(out);
                a.idents(out);
                b.idents(out);
            }
            Expr::Call(_, args) => args.iter().for_each(|a| a.idents(out)),
        }
    }

    /// 收集所有函数调用：(函数名, 第一个参数若为字符串字面量)。
    pub fn calls<'a>(&'a self, out: &mut Vec<(&'a str, Option<&'a str>)>) {
        match self {
            Expr::Lit(_) | Expr::Ident(_) => {}
            Expr::Unary(_, e) => e.calls(out),
            Expr::Binary(_, a, b) => {
                a.calls(out);
                b.calls(out);
            }
            Expr::Ternary(c, a, b) => {
                c.calls(out);
                a.calls(out);
                b.calls(out);
            }
            Expr::Call(name, args) => {
                let lit = match args.first() {
                    Some(Expr::Lit(Value::Str(s))) => Some(s.as_str()),
                    _ => None,
                };
                out.push((name, lit));
                args.iter().for_each(|a| a.calls(out));
            }
        }
    }
}

// ---------------------------------------------------------------- 求值

pub fn eval(e: &Expr, env: &mut dyn Env, locals: &Locals) -> Result<Value, String> {
    match e {
        Expr::Lit(v) => Ok(v.clone()),
        Expr::Ident(name) => {
            if let Some((_, v)) = locals.iter().rev().find(|(n, _)| n == name) {
                return Ok(v.clone());
            }
            env.lookup(name).ok_or_else(|| format!("未知变量 '{name}'"))
        }
        Expr::Unary(op, inner) => {
            let v = eval(inner, env, locals)?;
            Ok(match op {
                UnOp::Neg => Value::Num(-v.as_num()?),
                UnOp::Not => Value::Bool(!v.truthy()),
            })
        }
        Expr::Binary(BinOp::And, a, b) => {
            let l = eval(a, env, locals)?;
            if !l.truthy() {
                return Ok(Value::Bool(false));
            }
            Ok(Value::Bool(eval(b, env, locals)?.truthy()))
        }
        Expr::Binary(BinOp::Or, a, b) => {
            let l = eval(a, env, locals)?;
            if l.truthy() {
                return Ok(Value::Bool(true));
            }
            Ok(Value::Bool(eval(b, env, locals)?.truthy()))
        }
        Expr::Binary(op, a, b) => {
            let l = eval(a, env, locals)?;
            let r = eval(b, env, locals)?;
            binary(*op, l, r)
        }
        Expr::Ternary(c, a, b) => {
            if eval(c, env, locals)?.truthy() {
                eval(a, env, locals)
            } else {
                eval(b, env, locals)
            }
        }
        Expr::Call(name, args) => {
            let mut vals = Vec::with_capacity(args.len());
            for a in args {
                vals.push(eval(a, env, locals)?);
            }
            if HOST_FUNCS.contains(&name.as_str()) {
                env.call_host(name, &vals)
            } else {
                call_pure(name, &vals)
            }
        }
    }
}

fn binary(op: BinOp, l: Value, r: Value) -> Result<Value, String> {
    use BinOp::*;
    match op {
        Add => match (&l, &r) {
            (Value::Str(_), _) | (_, Value::Str(_)) => Ok(Value::Str(format!("{l}{r}"))),
            _ => Ok(Value::Num(l.as_num()? + r.as_num()?)),
        },
        Sub => Ok(Value::Num(l.as_num()? - r.as_num()?)),
        Mul => Ok(Value::Num(l.as_num()? * r.as_num()?)),
        Div => {
            let d = r.as_num()?;
            Ok(Value::Num(if d == 0.0 { 0.0 } else { l.as_num()? / d }))
        }
        Rem => {
            let d = r.as_num()?;
            Ok(Value::Num(if d == 0.0 {
                0.0
            } else {
                l.as_num()?.rem_euclid(d)
            }))
        }
        Eq | Ne => {
            let eq = match (&l, &r) {
                (Value::Str(a), Value::Str(b)) => a == b,
                (Value::Str(_), _) | (_, Value::Str(_)) => false,
                _ => (l.as_num()? - r.as_num()?).abs() < 1e-9,
            };
            Ok(Value::Bool(if op == Eq { eq } else { !eq }))
        }
        Lt => Ok(Value::Bool(l.as_num()? < r.as_num()?)),
        Le => Ok(Value::Bool(l.as_num()? <= r.as_num()?)),
        Gt => Ok(Value::Bool(l.as_num()? > r.as_num()?)),
        Ge => Ok(Value::Bool(l.as_num()? >= r.as_num()?)),
        And | Or => unreachable!(),
    }
}

fn arity(name: &str, args: &[Value], min: usize, max: usize) -> Result<(), String> {
    if args.len() < min || args.len() > max {
        Err(format!("函数 {name} 的参数个数不对（{} 个）", args.len()))
    } else {
        Ok(())
    }
}

/// 千分位：1234567.8 → "1,234,568"
pub fn commas(n: f64) -> String {
    let neg = n < 0.0;
    let digits = format!("{}", n.abs().round() as u64);
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if neg {
        format!("-{out}")
    } else {
        out
    }
}

fn call_pure(name: &str, a: &[Value]) -> Result<Value, String> {
    let num = |i: usize| -> Result<f64, String> { a[i].as_num() };
    let v = match name {
        "min" | "max" => {
            if a.is_empty() {
                return Err(format!("{name} 至少需要一个参数"));
            }
            let mut acc = num(0)?;
            for i in 1..a.len() {
                let x = num(i)?;
                acc = if name == "min" {
                    acc.min(x)
                } else {
                    acc.max(x)
                };
            }
            Value::Num(acc)
        }
        "clamp" => {
            arity(name, a, 3, 3)?;
            Value::Num(num(0)?.max(num(1)?).min(num(2)?))
        }
        "abs" => {
            arity(name, a, 1, 1)?;
            Value::Num(num(0)?.abs())
        }
        "floor" => {
            arity(name, a, 1, 1)?;
            Value::Num(num(0)?.floor())
        }
        "ceil" => {
            arity(name, a, 1, 1)?;
            Value::Num(num(0)?.ceil())
        }
        "round" | "int" => {
            arity(name, a, 1, 1)?;
            Value::Num(num(0)?.round())
        }
        "pow" => {
            arity(name, a, 2, 2)?;
            Value::Num(num(0)?.powf(num(1)?))
        }
        "sqrt" => {
            arity(name, a, 1, 1)?;
            Value::Num(num(0)?.max(0.0).sqrt())
        }
        "fixed" => {
            arity(name, a, 2, 2)?;
            let d = num(1)?.clamp(0.0, 10.0) as usize;
            Value::Str(format!("{:.*}", d, num(0)?))
        }
        "pad" | "padr" => {
            arity(name, a, 2, 2)?;
            let s = a[0].to_string();
            let w = num(1)?.max(0.0) as usize;
            let len = display_width(&s);
            let fill = " ".repeat(w.saturating_sub(len));
            Value::Str(if name == "pad" {
                format!("{fill}{s}")
            } else {
                format!("{s}{fill}")
            })
        }
        // 补零的整数：时间里的秒、分（zpad(7, 2) → "07"）
        "zpad" => {
            arity(name, a, 2, 2)?;
            let n = num(0)?.round() as i64;
            let w = num(1)?.clamp(0.0, 20.0) as usize;
            let sign = if n < 0 { "-" } else { "" };
            Value::Str(format!("{sign}{:0w$}", n.unsigned_abs()))
        }
        "money" => {
            arity(name, a, 1, 1)?;
            Value::Str(format!("¥{}", commas(num(0)?)))
        }
        "commas" => {
            arity(name, a, 1, 1)?;
            Value::Str(commas(num(0)?))
        }
        // 把「16gb」「512MB」「17179869184」这样的容量换算成 MB（纯数字按字节，和 Redis 一致）；解析不了返回 -1
        "mb" => {
            arity(name, a, 1, 1)?;
            Value::Num(match &a[0] {
                Value::Num(n) => n / 1048576.0,
                v => parse_size_mb(&v.to_string()).unwrap_or(-1.0),
            })
        }
        "range" => {
            arity(name, a, 1, 2)?;
            let (lo, hi) = if a.len() == 1 {
                (0.0, num(0)?)
            } else {
                (num(0)?, num(1)?)
            };
            let (lo, hi) = (lo.floor() as i64, hi.floor() as i64);
            if hi - lo > 10_000 {
                return Err("range 过大".into());
            }
            Value::List((lo..hi).map(|i| Value::Num(i as f64)).collect())
        }
        "len" => {
            arity(name, a, 1, 1)?;
            Value::Num(match &a[0] {
                Value::List(l) => l.len() as f64,
                v => v.to_string().chars().count() as f64,
            })
        }
        "contains" => {
            arity(name, a, 2, 2)?;
            let hay = a[0].to_string().to_lowercase();
            let needle = a[1].to_string().to_lowercase();
            Value::Bool(hay.contains(&needle))
        }
        "lower" => {
            arity(name, a, 1, 1)?;
            Value::Str(a[0].to_string().to_lowercase())
        }
        "upper" => {
            arity(name, a, 1, 1)?;
            Value::Str(a[0].to_string().to_uppercase())
        }
        "hhmm" => {
            arity(name, a, 1, 1)?;
            let t = (num(0)?.floor() as i64).rem_euclid(1440);
            Value::Str(format!("{:02}:{:02}", t / 60, t % 60))
        }
        "str" => {
            arity(name, a, 1, 1)?;
            Value::Str(match &a[0] {
                Value::Num(n) => fmt_num(*n),
                v => v.to_string(),
            })
        }
        _ => return Err(format!("未知函数 '{name}'")),
    };
    Ok(v)
}

/// 终端显示宽度（CJK 等全角字符算 2）。
pub fn display_width(s: &str) -> usize {
    s.chars()
        .map(|c| {
            let u = c as u32;
            if (0x1100..=0x115F).contains(&u)
                || (0x2E80..=0xA4CF).contains(&u)
                || (0xAC00..=0xD7A3).contains(&u)
                || (0xF900..=0xFAFF).contains(&u)
                || (0xFE30..=0xFE4F).contains(&u)
                || (0xFF00..=0xFF60).contains(&u)
                || (0xFFE0..=0xFFE6).contains(&u)
                || (0x1F300..=0x1FAFF).contains(&u)
            {
                2
            } else {
                1
            }
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestEnv;
    impl Env for TestEnv {
        fn lookup(&self, name: &str) -> Option<Value> {
            match name {
                "x" => Some(Value::Num(10.0)),
                "on" => Some(Value::Bool(true)),
                _ => None,
            }
        }
        fn call_host(&mut self, _: &str, _: &[Value]) -> Result<Value, String> {
            Ok(Value::Num(0.0))
        }
    }

    fn ev(s: &str) -> Value {
        eval(&parse(s).unwrap(), &mut TestEnv, &vec![]).unwrap()
    }

    #[test]
    fn precedence() {
        assert_eq!(ev("1 + 2 * 3"), Value::Num(7.0));
        assert_eq!(ev("(1 + 2) * 3"), Value::Num(9.0));
        assert_eq!(ev("10 - 4 - 3"), Value::Num(3.0));
        assert_eq!(ev("-x + 1"), Value::Num(-9.0));
        assert_eq!(ev("x > 5 && !on || x == 10"), Value::Bool(true));
    }

    #[test]
    fn ternary_nested() {
        assert_eq!(ev("x > 20 ? 1 : x > 5 ? 2 : 3"), Value::Num(2.0));
    }

    #[test]
    fn functions() {
        assert_eq!(ev("clamp(x * 20, 0, 100)"), Value::Num(100.0));
        assert_eq!(ev("fixed(3.14159, 2)"), Value::Str("3.14".into()));
        assert_eq!(ev("money(382900)"), Value::Str("¥382,900".into()));
        assert_eq!(ev("pad(42, 5)"), Value::Str("   42".into()));
        assert_eq!(ev("len(range(3, 7))"), Value::Num(4.0));
        assert_eq!(ev("contains('ALTER TABLE', 'alter')"), Value::Bool(true));
        assert_eq!(ev("'P' + 7"), Value::Str("P7".into()));
    }

    #[test]
    fn errors() {
        assert!(parse("1 +").is_err());
        assert!(parse("(1").is_err());
        assert!(parse("a b").is_err());
        assert!(eval(&parse("nope").unwrap(), &mut TestEnv, &vec![]).is_err());
        assert!(eval(&parse("zzz(1)").unwrap(), &mut TestEnv, &vec![]).is_err());
    }

    #[test]
    fn short_circuit_skips_unknown() {
        assert_eq!(ev("false && nope"), Value::Bool(false));
    }

    #[test]
    fn locals_shadow_env() {
        let e = parse("x + 1").unwrap();
        let v = eval(&e, &mut TestEnv, &vec![("x".into(), Value::Num(1.0))]).unwrap();
        assert_eq!(v, Value::Num(2.0));
    }

    #[test]
    fn zero_pad() {
        assert_eq!(ev("zpad(7, 2)"), Value::Str("07".into()));
        assert_eq!(ev("zpad(42, 2)"), Value::Str("42".into()));
        assert_eq!(ev("zpad(123, 2)"), Value::Str("123".into()));
        assert_eq!(ev("zpad(6.6, 2)"), Value::Str("07".into()));
    }

    #[test]
    fn width() {
        assert_eq!(display_width("abc"), 3);
        assert_eq!(display_width("重启侠"), 6);
    }
}

fn parse_size_mb(s: &str) -> Option<f64> {
    let t = s
        .trim()
        .trim_matches(|c| c == '"' || c == '\'')
        .to_ascii_lowercase();
    let split = t
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(t.len());
    let (n, unit) = t.split_at(split);
    let n: f64 = n.parse().ok()?;
    let k = match unit.trim() {
        "" | "b" => 1.0 / 1048576.0,
        "k" | "kb" => 1.0 / 1024.0,
        "m" | "mb" => 1.0,
        "g" | "gb" => 1024.0,
        _ => return None,
    };
    Some(n * k)
}

#[cfg(test)]
mod size_tests {
    use super::parse_size_mb;

    #[test]
    fn sizes() {
        assert_eq!(parse_size_mb("16gb"), Some(16384.0));
        assert_eq!(parse_size_mb("16G"), Some(16384.0));
        assert_eq!(parse_size_mb("512mb"), Some(512.0));
        assert_eq!(parse_size_mb("12884901888"), Some(12288.0));
        assert_eq!(parse_size_mb("'14gb'"), Some(14336.0));
        assert_eq!(parse_size_mb("lots"), None);
        assert_eq!(parse_size_mb("16tb"), None);
    }
}
