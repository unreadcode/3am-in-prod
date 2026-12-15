//! engine-core 的 JS 绑定。只做类型转换，不放任何游戏逻辑。

use engine_core::{Game, Mode};
use serde::Serialize;
use wasm_bindgen::prelude::*;

/// 序列化成普通 JS 对象（TS 类型由 engine-core 里的 tsify 派生生成）。
fn js<T: Serialize>(v: &T) -> JsValue {
    v.serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .unwrap_or(JsValue::NULL)
}

#[wasm_bindgen]
pub struct Engine {
    game: Game,
}

fn mode(s: &str) -> Result<Mode, JsError> {
    Mode::parse(s).ok_or_else(|| JsError::new(&format!("未知模式：{s}（应为 oncall 或 review）")))
}

#[wasm_bindgen]
impl Engine {
    /// 加载剧本（`3am compile` 从 YAML 编译出的 JSON）。校验失败时抛出的错误信息里每行一条问题。
    #[wasm_bindgen(constructor)]
    pub fn new(scenario_json: &str, seed: u32, mode_name: &str) -> Result<Engine, JsError> {
        let game = Game::from_json(scenario_json, seed as u64, mode(mode_name)?)
            .map_err(|errs| JsError::new(&errs.join("\n")))?;
        Ok(Engine { game })
    }

    /// 只校验剧本，返回问题列表（空数组表示没问题）。
    pub fn validate(scenario_json: &str) -> Vec<String> {
        match engine_core::load_json(scenario_json) {
            Ok(_) => Vec::new(),
            Err(e) => e,
        }
    }

    #[wasm_bindgen(unchecked_return_type = "ScenarioInfo")]
    pub fn info(&self) -> JsValue {
        js(&self.game.info())
    }

    pub fn intro(&mut self) -> String {
        self.game.intro()
    }

    /// 取走开局事件产生的通知。
    #[wasm_bindgen(js_name = takeNotices, unchecked_return_type = "Notice[]")]
    pub fn take_notices(&mut self) -> JsValue {
        js(&self.game.take_notices())
    }

    /// 时间前进 1 分钟（值班模式下由前端按真实时间调用）。
    #[wasm_bindgen(unchecked_return_type = "TickResult")]
    pub fn tick(&mut self) -> JsValue {
        js(&self.game.tick())
    }

    #[wasm_bindgen(unchecked_return_type = "ExecResult")]
    pub fn exec(&mut self, line: &str) -> JsValue {
        js(&self.game.exec(line))
    }

    pub fn complete(&mut self, line: &str) -> Vec<String> {
        self.game.complete(line)
    }

    #[wasm_bindgen(unchecked_return_type = "Snapshot")]
    pub fn snapshot(&mut self) -> JsValue {
        js(&self.game.snapshot())
    }

    /// 结算报告；事故没结束时返回 null。
    #[wasm_bindgen(unchecked_return_type = "Report | null")]
    pub fn report(&mut self) -> JsValue {
        match self.game.report() {
            Some(r) => js(&r),
            None => JsValue::NULL,
        }
    }

    #[wasm_bindgen(getter)]
    pub fn ended(&self) -> bool {
        self.game.is_ended()
    }

    #[wasm_bindgen(getter)]
    pub fn minute(&self) -> u32 {
        self.game.minute()
    }
}
