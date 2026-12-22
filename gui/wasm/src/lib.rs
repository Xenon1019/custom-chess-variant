pub mod bridge;

use serde::Serialize;
use serde_wasm_bindgen::Serializer;
use wasm_bindgen::prelude::*;

use crate::bridge::{SearchEngine, SearchLimitsDto};

#[inline]
fn to_js<T: Serialize>(value: &T) -> Result<JsValue, JsValue> {
    value
        .serialize(&Serializer::json_compatible())
        .map_err(|e| JsValue::from_str(&e.to_string()))
}

#[inline]
fn err_js(msg: String) -> JsValue {
    JsValue::from_str(&msg)
}

#[inline]
fn wasm_now_ms() -> u64 {
    let global = js_sys::global();
    if let Ok(perf) = js_sys::Reflect::get(&global, &JsValue::from_str("performance")) {
        if perf.is_object() {
            if let Ok(now_val) = js_sys::Reflect::get(&perf, &JsValue::from_str("now")) {
                if let Ok(now_fn) = now_val.dyn_into::<js_sys::Function>() {
                    if let Ok(ms_val) = now_fn.call0(&perf) {
                        if let Some(ms) = ms_val.as_f64() {
                            if ms.is_finite() && ms >= 0.0 {
                                return ms as u64;
                            }
                        }
                    }
                }
            }
        }
    }
    let fallback = js_sys::Date::now();
    if fallback.is_finite() && fallback >= 0.0 {
        fallback as u64
    } else {
        0
    }
}

#[wasm_bindgen(js_name = startposFen)]
pub fn startpos_fen() -> String {
    bridge::startpos_fen()
}

#[wasm_bindgen(js_name = inspectPosition)]
pub fn inspect_position(start_fen: &str, uci_moves: Vec<String>) -> Result<JsValue, JsValue> {
    let snapshot = bridge::inspect_position(start_fen, &uci_moves).map_err(err_js)?;
    to_js(&snapshot)
}

#[wasm_bindgen(js_name = parseMoveSequence)]
pub fn parse_move_sequence(start_fen: &str, text: &str) -> Result<JsValue, JsValue> {
    let parsed = bridge::parse_move_sequence(start_fen, text).map_err(err_js)?;
    to_js(&parsed)
}

#[wasm_bindgen(js_name = staticEval)]
pub fn static_eval(
    start_fen: &str,
    uci_moves: Vec<String>,
    use_nnue: bool,
) -> Result<i32, JsValue> {
    bridge::static_eval(start_fen, &uci_moves, use_nnue).map_err(err_js)
}

#[wasm_bindgen]
pub struct WasmSearcher {
    inner: SearchEngine,
}

#[wasm_bindgen]
impl WasmSearcher {
    #[wasm_bindgen(constructor)]
    pub fn new(hash_mb: Option<usize>) -> Self {
        Self {
            inner: SearchEngine::new(hash_mb),
        }
    }

    #[wasm_bindgen(js_name = clearHash)]
    pub fn clear_hash(&mut self) {
        self.inner.clear_hash();
    }

    #[wasm_bindgen(js_name = setEvalMode)]
    pub fn set_eval_mode(&mut self, use_nnue: bool) {
        self.inner.set_eval_mode(use_nnue);
    }

    /// Sets the default MultiPV count (note: `search()` overrides this per call, defaulting to `1`).
    #[wasm_bindgen(js_name = setMultiPv)]
    pub fn set_multi_pv(&mut self, count: u32) {
        self.inner.set_multi_pv(count as usize);
    }

    pub fn search(
        &mut self,
        start_fen: &str,
        uci_moves: Vec<String>,
        limits_js: JsValue,
        use_nnue: bool,
        on_info: Option<js_sys::Function>,
        multi_pv: Option<u32>,
    ) -> Result<JsValue, JsValue> {
        let limits: SearchLimitsDto = if limits_js.is_null() || limits_js.is_undefined() {
            SearchLimitsDto::default()
        } else {
            serde_wasm_bindgen::from_value(limits_js)
                .map_err(|e| JsValue::from_str(&format!("invalid SearchLimits: {e}")))?
        };

        let result = self
            .inner
            .search(
                start_fen,
                &uci_moves,
                &limits,
                use_nnue,
                Some(wasm_now_ms),
                multi_pv.unwrap_or(1) as usize,
                |info| {
                    if let Some(ref cb) = on_info {
                        if let Ok(val) = to_js(info) {
                            let _ = cb.call1(&JsValue::NULL, &val);
                        }
                    }
                },
            )
            .map_err(err_js)?;

        to_js(&result)
    }
}
