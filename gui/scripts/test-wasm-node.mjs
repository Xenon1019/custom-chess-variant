import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

import {
  initSync,
  WasmSearcher,
  inspectPosition,
  parseMoveSequence,
  startposFen,
  staticEval,
} from "../web/src/wasm-pkg/vanguard_wasm.js";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const wasmPath = path.resolve(__dirname, "../web/src/wasm-pkg/vanguard_wasm_bg.wasm");
const wasmBytes = fs.readFileSync(wasmPath);
initSync({ module: wasmBytes });

const startFen = startposFen();
assert.equal(startFen, "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR w - - 0 1");

const startSnap = inspectPosition(startFen, []);
assert.equal(startSnap.sideToMove, "w");
assert.equal(startSnap.status.kind, "ongoing");
assert.equal(startSnap.legalMoves.length, 8);
assert.equal(startSnap.board[3].piece, "k");
assert.equal(startSnap.board[4].piece, "q");

// Stalemate-as-loss reported distinctly from draw.
const stalemate = inspectPosition("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1", []);
assert.deepEqual(stalemate.status, { kind: "stalemate_loss", winner: "w" });

// Asymmetric knight check: a1->c2 check when {b1, c1} empty.
const knightCheck = inspectPosition("4k3/8/8/8/8/8/2K5/n7 w - - 0 1", []);
assert.equal(knightCheck.inCheckSquare, 10);

// Pseudo-legal mandatory pawn capture prevents push even when capture is illegal due to pin.
const mandCap = inspectPosition("4k3/6b1/8/2n5/3P4/8/8/K7 w - - 0 1", []);
assert.equal(
  mandCap.legalMoves.filter((m) => m.from === 27).length,
  0
);

// Parse SAN + UCI move sequence.
const parsed = parseMoveSequence(startFen, "1. d3 e6 2. e2e3");
assert.deepEqual(parsed.uciMoves, ["d2d3", "e7e6", "e2e3"]);
assert.deepEqual(parsed.sanMoves, ["d3", "e6", "e3"]);

// Static eval works in both NNUE and HCE modes.
const nnueScore = staticEval(startFen, [], true);
const hceScore = staticEval(startFen, [], false);
assert.equal(typeof nnueScore, "number");
assert.equal(typeof hceScore, "number");

// WasmSearcher streams onInfo and completes both depth-limited and real Date.now() movetime searches.
const searcher = new WasmSearcher(8);
const streamed = [];
const depthRes = searcher.search(
  startFen,
  ["d2d3"],
  { maxDepth: 3 },
  true,
  (info) => streamed.push(info)
);
assert.equal(depthRes.depth, 3);
assert.ok(depthRes.bestMoveUci);
assert.ok(depthRes.bestMoveSan);
assert.ok(streamed.length >= 3);
assert.equal(streamed[streamed.length - 1].depth, 3);
assert.equal(streamed[streamed.length - 1].multipv, 1);
assert.equal(depthRes.pvLines.length, 1);
assert.equal(depthRes.pvLines[0].multipv, 1);

// MultiPV=3 returns 3 distinct ranked lines and streams info.multipv values.
const multiInfos = [];
const multiRes = searcher.search(
  startFen,
  [],
  { maxDepth: 2 },
  true,
  (info) => multiInfos.push(info),
  3
);
assert.equal(multiRes.pvLines.length, 3);
assert.deepEqual(
  multiRes.pvLines.map((l) => l.multipv),
  [1, 2, 3]
);
assert.equal(new Set(multiRes.pvLines.map((l) => l.pvUci[0])).size, 3);
assert.deepEqual(
  multiInfos.filter((i) => i.depth === 2).map((i) => i.multipv),
  [1, 2, 3]
);

// 5-arg call stays backwards-compatible and resets MultiPV back to 1.
const resetRes = searcher.search(startFen, [], { maxDepth: 2 }, true, null);
assert.equal(resetRes.pvLines.length, 1);
assert.equal(resetRes.pvLines[0].multipv, 1);

// Real clock path (js_sys::Date::now) under movetimeMs without panicking.
const timedRes = searcher.search(
  startFen,
  [],
  { movetimeMs: 40 },
  false,
  null
);
assert.ok(timedRes.bestMoveUci);
assert.ok(timedRes.nodes > 0);

searcher.clearHash();
searcher.free();

console.log(
  `WASM Node parity OK (${wasmBytes.length} bytes, depth3 best=${depthRes.bestMoveSan}, timed nodes=${timedRes.nodes})`
);
