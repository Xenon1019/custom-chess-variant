use vanguard::bench::{
    run_eval_bench, run_perft_bench_max_depth, run_search_bench, BENCH_POSITIONS,
};
use vanguard::{perft, Position};

#[test]
fn bench_positions_valid_and_movable() {
    for bp in &BENCH_POSITIONS {
        let mut pos = Position::from_fen(bp.fen)
            .unwrap_or_else(|e| panic!("invalid bench FEN {}: {e}", bp.name));
        assert!(perft(&mut pos, 1) > 0, "bench position {} has no moves", bp.name);
    }
}

#[test]
fn search_bench_is_deterministic() {
    let a = run_search_bench(2, 4);
    let b = run_search_bench(2, 4);
    assert_eq!(a.total_nodes, b.total_nodes);
    assert_eq!(a.entries.len(), b.entries.len());
    for (ea, eb) in a.entries.iter().zip(b.entries.iter()) {
        assert_eq!(ea.name, eb.name);
        assert_eq!(ea.best_move, eb.best_move);
        assert_eq!(ea.score, eb.score);
        assert_eq!(ea.nodes, eb.nodes);
    }
}

#[test]
fn eval_bench_deterministic_checksum() {
    let a = run_eval_bench(100);
    let b = run_eval_bench(100);
    assert_eq!(a.total_evals, BENCH_POSITIONS.len() as u64 * 100);
    assert_eq!(a.checksum, b.checksum);
}

#[test]
fn perft_bench_aggregation_is_deterministic() {
    let a = run_perft_bench_max_depth(2);
    let b = run_perft_bench_max_depth(2);
    assert_eq!(a.entries.len(), BENCH_POSITIONS.len());
    assert!(a.total_nodes > 0);
    assert_eq!(a.total_nodes, a.entries.iter().map(|e| e.nodes).sum::<u64>());
    assert_eq!(a.total_nodes, b.total_nodes);
}
