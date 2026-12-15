//! 剧本 YAML 的数据结构。JSON Schema 由这里的结构体和文档注释自动生成，
//! 是剧本格式的唯一权威定义。

use indexmap::IndexMap;
use serde::de::{self, Deserializer, Visitor};
use serde::{Deserialize, Serialize};
use std::fmt;

#[cfg(feature = "schema")]
use schemars::JsonSchema;

/// 表达式源码。YAML 里可以写字符串、数字或布尔值，例如 `"db_cpu > 90"`、`-1`、`true`。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ExprSrc(pub String);

impl<'de> Deserialize<'de> for ExprSrc {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl Visitor<'_> for V {
            type Value = ExprSrc;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("表达式（字符串、数字或布尔值）")
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<ExprSrc, E> {
                Ok(ExprSrc(v.to_string()))
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<ExprSrc, E> {
                Ok(ExprSrc(v.to_string()))
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<ExprSrc, E> {
                Ok(ExprSrc(v.to_string()))
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<ExprSrc, E> {
                Ok(ExprSrc(format!("{v:?}")))
            }
            fn visit_bool<E: de::Error>(self, v: bool) -> Result<ExprSrc, E> {
                Ok(ExprSrc(v.to_string()))
            }
        }
        // 用 deserialize_str 拿原始文本：避免 YAML 把 `n`、`y`、`on` 之类解析成布尔值
        d.deserialize_str(V)
    }
}

#[cfg(feature = "schema")]
impl JsonSchema for ExprSrc {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Expr".into()
    }
    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "description": "表达式：变量、+ - * / %、比较、&& || !、a ? b : c、函数调用。也可以直接写数字或布尔值。",
            "type": ["string", "number", "boolean"]
        })
    }
}

/// 关卡所属领域。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
#[serde(rename_all = "snake_case")]
pub enum Domain {
    /// 数据库
    Database,
    /// 缓存
    Cache,
    /// 消息队列
    Queue,
    /// 容器与编排
    Container,
    /// 网络与 DNS
    Network,
    /// 系统、磁盘与资源
    System,
    /// 发布与配置
    Release,
    /// 证书与安全
    Security,
    /// 其他
    #[default]
    Other,
}

/// 开始页的手机锁屏。
#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
#[serde(deny_unknown_fields)]
pub struct Teaser {
    /// 锁屏上的日期，比如「3月17日 星期二」。
    #[serde(default)]
    pub date: String,
    /// 按时间先后写，最多 4 条；最后一条显示在最上面。
    pub notifications: Vec<TeaserNote>,
}

/// 锁屏上的一条通知。
#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
#[serde(deny_unknown_fields)]
pub struct TeaserNote {
    /// 来源，比如「告警中心」、群名、「电话」。
    pub app: String,
    /// 时间，比如「03:05」。
    #[serde(default)]
    pub time: String,
    pub title: String,
    #[serde(default)]
    pub text: String,
}

/// 一个关卡剧本。
#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    /// 剧本格式版本，目前固定为 1。
    pub schema_version: u32,
    /// 关卡唯一 id（kebab-case）。
    pub id: String,
    /// 关卡标题。
    pub title: String,
    /// 一句话简介。
    #[serde(default)]
    pub summary: String,
    /// 作者（GitHub 用户名）。
    #[serde(default)]
    pub authors: Vec<String>,
    /// 难度 1-5：1 入门、2 简单、3 中等、4 困难、5 地狱。
    #[serde(default = "default_difficulty")]
    pub difficulty: u8,
    /// 所属领域，选关页按它分类。
    #[serde(default)]
    pub domain: Domain,
    /// 自由标签，比如用到的技术。
    #[serde(default)]
    pub tags: Vec<String>,
    /// 开始页手机锁屏上显示的内容。不写则只显示一条以关卡标题为内容的通知。
    #[serde(default)]
    pub teaser: Option<Teaser>,
    pub clock: Clock,
    /// 职级。
    #[serde(default)]
    pub rank: RankDef,
    /// 开场白（模板），显示在终端最上方。
    pub intro: String,
    /// 群聊设置。
    pub chat: ChatDef,
    /// 数值状态变量。
    #[serde(default)]
    pub state: IndexMap<String, VarDef>,
    /// 布尔状态变量及初始值。
    #[serde(default)]
    pub flags: IndexMap<String, bool>,
    /// 派生指标：只读，每次状态变化后按顺序重算，可以引用前面的派生指标。
    #[serde(default)]
    pub derived: IndexMap<String, ExprSrc>,
    /// 每分钟按顺序执行的演化规则。
    #[serde(default)]
    pub rules: Vec<Rule>,
    /// 定时或条件事件（群消息、告警、状态变化）。
    #[serde(default)]
    pub events: Vec<Event>,
    /// 监控面板。
    #[serde(default)]
    pub monitor: Vec<Panel>,
    /// 终端上下文（如 shell、mysql），第一个是初始上下文。
    pub contexts: IndexMap<String, ContextDef>,
    /// 白名单命令，按顺序匹配，第一个匹配的生效。
    pub commands: Vec<Command>,
    /// 线索。
    #[serde(default)]
    pub clues: IndexMap<String, Clue>,
    /// 结算触发条件，按顺序检查。
    #[serde(default)]
    pub finish: Vec<Finish>,
    /// 结局，按顺序匹配，第一个满足的生效；最后一个必须没有 when。
    pub endings: Vec<Ending>,
    /// 结算卡上的数据。
    pub report: ReportDef,
    /// 不认识的命令随机返回其中一条（模板，可用 input、cmd）。
    #[serde(default)]
    pub fallback: Vec<String>,
}

fn default_difficulty() -> u8 {
    1
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Clock {
    /// 事故开始的时刻，HH:MM。
    pub start: String,
    /// 最长时长（分钟），到时强制结算。
    pub max_minutes: u32,
    /// 玩家被叫醒之前事故已经持续了多少分钟（计入结算卡上的持续时间）。
    #[serde(default)]
    pub already_elapsed: u32,
    /// 建议的值班模式速度：现实多少秒 = 事故 1 分钟。
    #[serde(default = "default_spt")]
    pub seconds_per_minute: f64,
}

fn default_spt() -> f64 {
    1.0
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct RankDef {
    /// 职级前缀，如 P、T、L。
    #[serde(default = "default_rank_prefix")]
    pub prefix: String,
    /// 初始职级数字。
    #[serde(default = "default_rank_start")]
    pub start: i32,
    #[serde(default = "default_rank_min")]
    pub min: i32,
    #[serde(default = "default_rank_max")]
    pub max: i32,
}

impl Default for RankDef {
    fn default() -> Self {
        RankDef {
            prefix: default_rank_prefix(),
            start: 7,
            min: 1,
            max: 12,
        }
    }
}
fn default_rank_prefix() -> String {
    "P".into()
}
fn default_rank_start() -> i32 {
    7
}
fn default_rank_min() -> i32 {
    1
}
fn default_rank_max() -> i32 {
    12
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ChatDef {
    /// 群名。
    pub group: String,
    /// 玩家在群里的显示名。
    #[serde(default = "default_me")]
    pub me: String,
    /// 玩家的头像，写法同 people 的 avatar。不写则显示「我」。
    #[serde(default)]
    pub me_avatar: String,
    /// 群成员，键是 id，用在 chat.from。
    pub people: IndexMap<String, Person>,
}

fn default_me() -> String {
    "我".into()
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Person {
    pub name: String,
    /// 头像。可以是：
    /// - 图片链接：`https://...`
    /// - 关卡目录里的图片：`assets/boss.png`（放在 scenario.yaml 旁边的 assets/ 目录，支持 png/jpg/jpeg/gif/webp/svg/avif）
    /// - 一两个字或一个 emoji
    ///
    /// 不写则像钉钉、飞书一样，用名字生成一个文字头像。
    #[serde(default)]
    pub avatar: String,
    /// 头衔，显示在名字后面。
    #[serde(default)]
    pub title: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct VarDef {
    /// 初始值。
    pub init: f64,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    /// 说明（给贡献者看的）。
    #[serde(default)]
    pub doc: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub id: String,
    /// 满足条件才执行。
    #[serde(default)]
    pub when: Option<ExprSrc>,
    /// 每隔几分钟执行一次（按事故分钟数取模）。
    #[serde(default)]
    pub every: Option<u32>,
    #[serde(rename = "do")]
    pub effects: Vec<Effect>,
}

/// 一个效果。同一项里可以写多个键，按 set → add → tag → clue → chat → alert → after → skip → finish 的顺序执行；
/// 写了 when 时整项只在条件满足时执行。
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Effect {
    /// 条件。
    #[serde(default)]
    pub when: Option<ExprSrc>,
    /// 同时赋值：所有表达式先求值再写入。
    #[serde(default)]
    pub set: Option<IndexMap<String, ExprSrc>>,
    /// 增加（负数为减少）。
    #[serde(default)]
    pub add: Option<IndexMap<String, ExprSrc>>,
    /// 记录一个操作标签，供 did()/count()/since() 和结局判定使用。
    #[serde(default)]
    pub tag: Option<String>,
    /// 发现线索。
    #[serde(default)]
    pub clue: Option<String>,
    /// 发一条群消息。
    #[serde(default)]
    pub chat: Option<ChatMsg>,
    /// 弹一条告警。
    #[serde(default)]
    pub alert: Option<AlertMsg>,
    /// 延迟若干分钟后执行 do 里的效果。
    #[serde(default)]
    pub after: Option<u32>,
    /// 嵌套效果：配合 after（延迟）或 when（条件块）使用。
    #[serde(default, rename = "do")]
    pub then: Option<Vec<Effect>>,
    /// 结算。写结局 id 强制该结局，写 true 按结局列表判定。
    #[serde(default)]
    pub finish: Option<FinishTarget>,
    /// 快进若干分钟（只在命令的效果里生效，比如「睡一觉」）。
    #[serde(default)]
    pub skip: Option<u32>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(untagged)]
pub enum FinishTarget {
    Judge(bool),
    Ending(String),
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ChatMsg {
    /// 发送者 id（chat.people 的键），或 me / system。
    pub from: String,
    /// 消息内容（模板）。
    pub text: String,
    /// 延迟几分钟发出。
    #[serde(default)]
    pub delay: u32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct AlertMsg {
    pub level: AlertLevel,
    /// 告警内容（模板）。
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
#[serde(rename_all = "lowercase")]
pub enum AlertLevel {
    P0,
    P1,
    P2,
    Resolved,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Event {
    #[serde(default)]
    pub id: Option<String>,
    /// 在第几分钟触发（开局为 0）。
    #[serde(default)]
    pub at: Option<u32>,
    /// 条件触发；和 at 同时写时两者都要满足。
    #[serde(default)]
    pub when: Option<ExprSrc>,
    /// 是否只触发一次（默认 true）。为 false 时条件持续满足会每隔 cooldown 分钟再触发。
    #[serde(default = "default_true")]
    pub once: bool,
    /// 重复触发的最短间隔（分钟），默认 1。
    #[serde(default)]
    pub cooldown: Option<u32>,
    /// 快捷写法：等价于 do 里的一条 chat。
    #[serde(default)]
    pub chat: Option<ChatMsg>,
    /// 快捷写法：等价于 do 里的一条 alert。
    #[serde(default)]
    pub alert: Option<AlertMsg>,
    #[serde(default, rename = "do")]
    pub effects: Vec<Effect>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Panel {
    pub id: String,
    pub label: String,
    /// 显示的数值（表达式）。
    pub value: ExprSrc,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub kind: PanelKind,
    /// 图表纵轴上限，不写则自动。
    #[serde(default)]
    pub max: Option<f64>,
    /// 警戒线。
    #[serde(default)]
    pub warn: Option<f64>,
    /// 危险线。
    #[serde(default)]
    pub crit: Option<f64>,
    /// 数值越低越危险（例如老板耐心）。
    #[serde(default)]
    pub low_is_bad: bool,
    /// 小数位数。
    #[serde(default)]
    pub decimals: u8,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
#[serde(rename_all = "lowercase")]
pub enum PanelKind {
    /// 折线图。
    #[default]
    Chart,
    /// 进度条（如老板耐心、客服怒气）。
    Meter,
    /// 大数字（如公司损失）。
    Counter,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ContextDef {
    /// 提示符（模板）。
    pub prompt: String,
    /// 命令不区分大小写，并忽略末尾的 `;` 和 `\G`（SQL 客户端用）。
    #[serde(default)]
    pub sql: bool,
    /// 输入 exit/quit 时回到的上下文。
    #[serde(default)]
    pub exit_to: Option<String>,
    /// exit 时的输出。
    #[serde(default)]
    pub exit_output: Option<String>,
}

/// 白名单命令。
///
/// `name` 和 `aliases` 是匹配模式，按空白分词：
/// - `{x}` 捕获一个参数（可带前后缀，如 `--replicas={n}`）；`{x...}` 捕获剩余全部；
/// - `*` 匹配任意一个词，`**` 匹配任意多个词；词内的 `*` 是通配符，如 `orders*`。
#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Command {
    pub name: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    /// 所属上下文，默认是第一个上下文；写 "*" 表示任意上下文。
    #[serde(default)]
    pub context: Option<String>,
    /// help 里显示的说明；不写则不出现在 help 里。
    #[serde(default)]
    pub help: Option<String>,
    /// 不参与自动补全（用于隐藏操作、彩蛋或只给按钮用的命令）。
    #[serde(default)]
    pub hidden: bool,
    /// 第一个词匹配但参数不对时的提示。
    #[serde(default)]
    pub usage: Option<String>,
    /// 参数定义。
    #[serde(default)]
    pub args: IndexMap<String, ArgDef>,
    /// 前置条件。
    #[serde(default)]
    pub requires: Option<Requires>,
    /// 分支：从上往下第一个 when 满足的生效；都不满足时走默认分支。
    /// 顶层的 output / do / tag / clue / enter / duration 只属于默认分支，不会被 variants 继承。
    #[serde(default)]
    pub variants: Vec<Variant>,
    /// 输出（模板）。在效果执行之前渲染，反映执行命令那一刻的状态。
    #[serde(default)]
    pub output: Option<String>,
    #[serde(default, rename = "do")]
    pub effects: Vec<Effect>,
    #[serde(default)]
    pub tag: Option<String>,
    #[serde(default)]
    pub clue: Option<String>,
    /// 切换到另一个上下文。
    #[serde(default)]
    pub enter: Option<String>,
    /// 命令耗时（分钟）：值班模式下终端忙碌这么久，复盘模式下时钟前进这么久。
    #[serde(default)]
    pub duration: Option<u32>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ArgDef {
    #[serde(default, rename = "type")]
    pub kind: ArgKind,
    /// 自动补全候选（表达式，返回列表）。
    #[serde(default)]
    pub complete: Option<ExprSrc>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum ArgKind {
    #[default]
    Str,
    Int,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Requires {
    pub when: ExprSrc,
    /// 条件不满足时的输出（模板）。
    #[serde(rename = "else")]
    pub otherwise: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Variant {
    pub when: ExprSrc,
    #[serde(default)]
    pub output: Option<String>,
    #[serde(default, rename = "do")]
    pub effects: Vec<Effect>,
    #[serde(default)]
    pub tag: Option<String>,
    #[serde(default)]
    pub clue: Option<String>,
    #[serde(default)]
    pub enter: Option<String>,
    #[serde(default)]
    pub duration: Option<u32>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Clue {
    pub title: String,
    /// 复盘卡上的说明。
    #[serde(default)]
    pub detail: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Finish {
    pub when: ExprSrc,
    /// 强制某个结局；不写则按结局列表判定。
    #[serde(default)]
    pub ending: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Ending {
    pub id: String,
    #[serde(default)]
    pub when: Option<ExprSrc>,
    /// 称号。
    pub title: String,
    /// 称号前的 emoji。
    #[serde(default)]
    pub badge: String,
    /// 职级变化。
    #[serde(default)]
    pub rank: i32,
    /// 结局评语（模板）。
    pub comment: String,
    /// 好结局 / 坏结局，影响结算卡配色。
    #[serde(default)]
    pub good: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ReportDef {
    /// 公司损失（表达式，单位元）。
    pub loss: ExprSrc,
    /// 额外统计项。
    #[serde(default)]
    pub stats: Vec<StatDef>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct StatDef {
    pub label: String,
    /// 显示值（模板）。
    pub value: String,
}

/// 头像写法的分类，校验和前端渲染共用同一套规则。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AvatarKind {
    /// 没写：用名字生成文字头像。
    Name,
    /// 一两个字或 emoji。
    Text,
    /// http(s) 图片链接。
    Url,
    /// 关卡目录里的图片（相对路径）。
    File,
}

pub const AVATAR_EXTS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "svg", "avif"];

/// 判断头像写法；不合法时返回原因。
pub fn avatar_kind(s: &str) -> Result<AvatarKind, String> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(AvatarKind::Name);
    }
    let lower = s.to_ascii_lowercase();
    if lower.starts_with("https://") || lower.starts_with("http://") {
        if s.chars()
            .any(|c| c.is_whitespace() || c == '"' || c == '<' || c == '>')
        {
            return Err("链接里不能有空白、引号或尖括号".into());
        }
        return Ok(AvatarKind::Url);
    }
    if s.contains(':') || s.contains('/') || s.contains('\\') || s.contains('.') {
        // 看起来像路径：只允许关卡目录内的相对路径
        let ok_chars = s
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '-' | '_'));
        let ext = lower.rsplit('.').next().unwrap_or("");
        if !ok_chars || !s.starts_with("assets/") || s.split('/').any(|p| p == ".." || p.is_empty())
        {
            return Err("本地图片要放在关卡目录的 assets/ 下，写成 assets/xxx.png（只能用字母、数字和 - _ . /）；外链要以 http:// 或 https:// 开头".into());
        }
        if !AVATAR_EXTS.contains(&ext) {
            return Err(format!("图片格式只支持 {}", AVATAR_EXTS.join("/")));
        }
        return Ok(AvatarKind::File);
    }
    if s.chars()
        .filter(|c| !matches!(*c as u32, 0x200d | 0xfe0f))
        .count()
        > 4
    {
        return Err(
            "文字头像最多两个字（或者一个 emoji）；想用图片请写 https:// 链接或 assets/xxx.png"
                .into(),
        );
    }
    Ok(AvatarKind::Text)
}

#[cfg(test)]
mod avatar_tests {
    use super::{avatar_kind, AvatarKind::*};

    #[test]
    fn kinds() {
        assert_eq!(avatar_kind(""), Ok(Name));
        assert_eq!(avatar_kind("王总"), Ok(Text));
        assert_eq!(avatar_kind("🧑‍💻"), Ok(Text));
        assert_eq!(avatar_kind("https://example.com/a.png?s=64"), Ok(Url));
        assert_eq!(avatar_kind("http://example.com/a"), Ok(Url));
        assert_eq!(avatar_kind("assets/boss.png"), Ok(File));
        assert_eq!(avatar_kind("assets/people/dba-01.WEBP"), Ok(File));
    }

    #[test]
    fn rejects() {
        for bad in [
            "javascript:alert(1)",
            "data:image/png;base64,xx",
            "//evil.com/a.png",
            "/etc/a.png",
            "assets/../../a.png",
            "boss.png",
            "assets/boss.exe",
            "assets/my boss.png",
            "https://a.com/x\"onerror=1",
            "值班工程师本人",
        ] {
            assert!(avatar_kind(bad).is_err(), "{bad} 应该被拒绝");
        }
    }
}
