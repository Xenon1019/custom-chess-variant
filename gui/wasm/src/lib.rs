pub mod bridge;

use std::sync::Arc;

use serde::Serialize;
use serde_wasm_bindgen::Serializer;
use vanguard::tb::{RandomAccessRead, TableKind, TablebaseSet, TbError, TbSource};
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

    #[wasm_bindgen(js_name = setTablebases)]
    pub fn set_tablebases(&mut self, tb: &WasmTablebases) {
        self.inner.set_tablebases(Some(Arc::clone(&tb.inner)));
    }

    #[wasm_bindgen(js_name = clearTablebases)]
    pub fn clear_tablebases(&mut self) {
        self.inner.set_tablebases(None);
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

/// Bridges a synchronous JS random-access reader callback (e.g. Web Worker `FileReaderSync`)
/// into `vanguard::tb::RandomAccessRead`.
struct JsReadAtSource {
    len: u64,
    read_fn: js_sys::Function,
}

// SAFETY: Only constructed and used inside a single-threaded JavaScript Web Worker context.
unsafe impl Send for JsReadAtSource {}
unsafe impl Sync for JsReadAtSource {}

impl RandomAccessRead for JsReadAtSource {
    fn len(&self) -> u64 {
        self.len
    }

    fn read_exact_at(&self, offset: u64, dst: &mut [u8]) -> Result<(), TbError> {
        let val = self
            .read_fn
            .call2(
                &JsValue::NULL,
                &JsValue::from_f64(offset as f64),
                &JsValue::from_f64(dst.len() as f64),
            )
            .map_err(|e| TbError::Io(format!("JS readAt failed: {e:?}")))?;
        let arr = js_sys::Uint8Array::new(&val);
        if arr.length() as usize != dst.len() {
            return Err(TbError::Io(format!(
                "JS readAt returned {} bytes (expected {})",
                arr.length(),
                dst.len()
            )));
        }
        arr.copy_to(dst);
        Ok(())
    }
}

#[wasm_bindgen]
pub struct WasmTablebases {
    inner: Arc<TablebaseSet>,
}

#[wasm_bindgen]
impl WasmTablebases {
    pub fn status(&self) -> Result<JsValue, JsValue> {
        to_js(&bridge::tb_status(Some(self.inner.as_ref())))
    }

    pub fn probe(&self, start_fen: &str, uci_moves: Vec<String>) -> Result<JsValue, JsValue> {
        let result =
            bridge::probe_tablebase(self.inner.as_ref(), start_fen, &uci_moves).map_err(err_js)?;
        to_js(&result)
    }
}

#[wasm_bindgen]
pub struct WasmTablebasesBuilder {
    sources: Vec<(TableKind, TbSource)>,
}

impl Default for WasmTablebasesBuilder {
    fn default() -> Self {
        Self::new()
    }
}

fn parse_table_kind(kind: u8) -> Result<TableKind, JsValue> {
    match kind {
        0 => Ok(TableKind::Wdl),
        1 => Ok(TableKind::Dtz),
        2 => Ok(TableKind::Dtm),
        _ => Err(err_js(format!("invalid tablebase kind: {kind}"))),
    }
}

#[wasm_bindgen]
impl WasmTablebasesBuilder {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self {
            sources: Vec::new(),
        }
    }

    #[wasm_bindgen(js_name = addMemoryTable)]
    pub fn add_memory_table(&mut self, kind: u8, bytes: &[u8]) -> Result<(), JsValue> {
        let table_kind = parse_table_kind(kind)?;
        self.sources
            .push((table_kind, TbSource::Memory(bytes.to_vec().into_boxed_slice())));
        Ok(())
    }

    #[wasm_bindgen(js_name = addStreamTable)]
    pub fn add_stream_table(
        &mut self,
        kind: u8,
        len: f64,
        read_at: js_sys::Function,
    ) -> Result<(), JsValue> {
        let table_kind = parse_table_kind(kind)?;
        let len_u64 = if len.is_finite() && len >= 0.0 {
            len as u64
        } else {
            0
        };
        let reader = JsReadAtSource {
            len: len_u64,
            read_fn: read_at,
        };
        self.sources
            .push((table_kind, TbSource::Custom(Box::new(reader))));
        Ok(())
    }

    pub fn build(self) -> Result<WasmTablebases, JsValue> {
        let set = TablebaseSet::from_sources(self.sources, false).map_err(|e| err_js(e.to_string()))?;
        Ok(WasmTablebases {
            inner: Arc::new(set),
        })
    }
}
