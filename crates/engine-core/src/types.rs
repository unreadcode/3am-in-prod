//! 引擎对外输出的数据结构（前端通过 tsify 自动获得对应的 TypeScript 类型）。

use crate::model::{AlertLevel, Domain, PanelKind, Scenario, Teaser};
use serde::Serialize;

#[cfg(feature = "wasm")]
use tsify::Tsify;

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "wasm", derive(Tsify))]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Notice {
    /// 群消息。
    Chat {
        minute: u32,
        clock: String,
        from: String,
        name: String,
        avatar: String,
        title: String,
        text: String,
    },
    /// 告警。
    Alert {
        minute: u32,
        clock: String,
        level: AlertLevel,
        text: String,
    },
    /// 发现线索。
    Clue {
        minute: u32,
        clock: String,
        id: String,
        title: String,
        detail: String,
    },
    /// 事故结束。
    End {
        minute: u32,
        clock: String,
        ending: String,
        title: String,
    },
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "wasm", derive(Tsify))]
pub struct ExecResult {
    pub output: String,
    pub prompt: String,
    /// 值班模式下终端还要忙几分钟。
    pub busy: u32,
    /// 前端应清屏。
    pub clear: bool,
    pub notices: Vec<Notice>,
    pub ended: bool,
    /// 记进历史的那一行（`!!` 展开以后的）；没记的话是空串。
    pub history: String,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "wasm", derive(Tsify))]
pub struct TickResult {
    pub minute: u32,
    pub clock: String,
    pub notices: Vec<Notice>,
    pub ended: bool,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "wasm", derive(Tsify))]
pub struct PanelValue {
    pub id: String,
    pub label: String,
    pub unit: String,
    pub kind: PanelKind,
    pub value: f64,
    pub max: Option<f64>,
    pub warn: Option<f64>,
    pub crit: Option<f64>,
    pub low_is_bad: bool,
    pub decimals: u8,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "wasm", derive(Tsify))]
pub struct Snapshot {
    pub minute: u32,
    pub clock: String,
    pub prompt: String,
    pub context: String,
    /// 终端忙碌到第几分钟。
    pub busy_until: u32,
    pub ended: bool,
    pub panels: Vec<PanelValue>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "wasm", derive(Tsify))]
pub struct TimelineEntry {
    pub minute: u32,
    pub clock: String,
    /// cmd / clue / alert / end
    pub kind: String,
    pub text: String,
    /// 关键操作（打了标签或发现线索），结算卡上展示。
    pub key: bool,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "wasm", derive(Tsify))]
pub struct ClueItem {
    pub id: String,
    pub title: String,
    pub detail: String,
    pub found_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "wasm", derive(Tsify))]
pub struct StatItem {
    pub label: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "wasm", derive(Tsify))]
pub struct Report {
    pub scenario_id: String,
    pub scenario_title: String,
    pub ending_id: String,
    pub title: String,
    pub badge: String,
    pub comment: String,
    pub good: bool,
    pub rank_from: String,
    pub rank_to: String,
    pub rank_delta: i32,
    pub start_clock: String,
    pub end_clock: String,
    pub duration_minutes: u32,
    pub loss: f64,
    pub loss_text: String,
    pub clues_found: u32,
    pub clues_total: u32,
    pub clues: Vec<ClueItem>,
    pub timeline: Vec<TimelineEntry>,
    pub stats: Vec<StatItem>,
    pub commands_run: u32,
    pub mode: String,
    pub seed: u64,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "wasm", derive(Tsify))]
pub struct ScenarioInfo {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub difficulty: u8,
    pub chat_group: String,
    pub chat_me: String,
    pub start_clock: String,
    pub max_minutes: u32,
    pub seconds_per_minute: f64,
    pub rank_start: String,
}

/// 选关页用的关卡目录，由 `3am index` 在构建时生成。
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "wasm", derive(Tsify))]
pub struct LevelEntry {
    /// 关卡目录名，也是前端加载 JSON 和图片的路径。
    pub id: String,
    pub title: String,
    pub summary: String,
    pub difficulty: u8,
    pub domain: Domain,
    pub tags: Vec<String>,
    pub authors: Vec<String>,
    pub start_clock: String,
    pub teaser: Option<Teaser>,
    /// 全部结局（按剧本顺序）。前端只显示玩家已经解锁的那些的称号。
    pub endings: Vec<EndingBrief>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "wasm", derive(Tsify))]
pub struct EndingBrief {
    pub id: String,
    pub title: String,
    pub badge: String,
    pub good: bool,
}

impl LevelEntry {
    pub fn new(dir: &str, s: &Scenario) -> LevelEntry {
        LevelEntry {
            id: dir.to_string(),
            title: s.title.clone(),
            summary: s.summary.clone(),
            difficulty: s.difficulty,
            domain: s.domain,
            tags: s.tags.clone(),
            authors: s.authors.clone(),
            start_clock: s.clock.start.clone(),
            teaser: s.teaser.clone(),
            endings: s
                .endings
                .iter()
                .map(|e| EndingBrief {
                    id: e.id.clone(),
                    title: e.title.clone(),
                    badge: e.badge.clone(),
                    good: e.good,
                })
                .collect(),
        }
    }
}
