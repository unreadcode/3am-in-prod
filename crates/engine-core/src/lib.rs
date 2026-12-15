//! 凌晨三点（3AM Incident）事故模拟引擎核心。
//!
//! 纯逻辑，不依赖 wasm：加载并校验剧本 YAML、推进状态、处理命令、判定结局、生成复盘数据。

pub mod compile;
pub mod expr;
pub mod game;
pub mod model;
pub mod pattern;
pub mod replay;
pub mod rng;
pub mod shell;
pub mod template;
pub mod types;
pub mod value;

pub use compile::Compiled;
#[cfg(feature = "yaml")]
pub use game::{load, parse_yaml};
pub use game::{load_json, Game, Mode};
pub use types::*;
pub use value::Value;

/// 生成剧本的 JSON Schema。
#[cfg(feature = "schema")]
pub fn scenario_schema() -> schemars::Schema {
    schemars::schema_for!(model::Scenario)
}
