use std::collections::{BTreeSet, HashSet};

use vanguard::tb::MaterialKey;

/// Enumerates all canonical `MaterialKey`s with `3 <= men <= max_men` (up to 5-men = 145 tables).
pub fn all_tables_up_to(max_men: u32) -> Vec<MaterialKey> {
    assert!((3..=5).contains(&max_men), "max_men must be in 3..=5");
    let mut set = BTreeSet::new();

    // Generate all multisets of size 1..=(max_men - 2) partitioned across White and Black.
    let max_nk = (max_men - 2) as usize;
    fn rec(
        idx: usize,
        remaining: usize,
        counts: &mut [u8; 10],
        out: &mut BTreeSet<MaterialKey>,
    ) {
        if idx == 10 {
            let w = [counts[0], counts[1], counts[2], counts[3], counts[4]];
            let b = [counts[5], counts[6], counts[7], counts[8], counts[9]];
            if let Some((key, _)) = MaterialKey::from_side_counts(w, b) {
                out.insert(key);
            }
            return;
        }
        for c in 0..=remaining {
            counts[idx] = c as u8;
            rec(idx + 1, remaining - c, counts, out);
        }
        counts[idx] = 0;
    }

    let mut counts = [0u8; 10];
    rec(0, max_nk, &mut counts, &mut set);

    let mut list: Vec<MaterialKey> = set.into_iter().collect();
    list.sort_by_key(|k| (k.men(), k.total_pawns(), *k));
    list
}

/// Returns all direct child `MaterialKey`s reachable from `key` via a capture or deterministic file promotion.
pub fn direct_dependencies(key: MaterialKey) -> Vec<MaterialKey> {
    let mut deps = BTreeSet::new();
    let w = key.white_counts();
    let b = key.black_counts();

    // 1. Captures: remove any single non-king piece (only produces a TB table when resulting men >= 3).
    if key.men() > 3 {
        for i in 0..5 {
            if w[i] > 0 {
                let mut nw = w;
                nw[i] -= 1;
                if let Some((ck, _)) = MaterialKey::from_side_counts(nw, b) {
                    deps.insert(ck);
                }
            }
            if b[i] > 0 {
                let mut nb = b;
                nb[i] -= 1;
                if let Some((ck, _)) = MaterialKey::from_side_counts(w, nb) {
                    deps.insert(ck);
                }
            }
        }
    }

    // 2. Deterministic file promotions (Rule 4: a/h=R, b/g=N, c/f=B, d/e=Q):
    // A quiet promotion replaces 1 pawn with any of {Q, R, B, N} on the same side.
    if w[4] > 0 {
        for promo in 0..4 {
            let mut nw = w;
            nw[4] -= 1;
            nw[promo] += 1;
            if let Some((ck, _)) = MaterialKey::from_side_counts(nw, b) {
                deps.insert(ck);
            }
            // Capture-promotion: pawn promotes while also capturing an enemy non-king piece.
            for j in 0..5 {
                if b[j] > 0 {
                    let mut nb = b;
                    nb[j] -= 1;
                    if let Some((ck, _)) = MaterialKey::from_side_counts(nw, nb) {
                        deps.insert(ck);
                    }
                }
            }
        }
    }
    if b[4] > 0 {
        for promo in 0..4 {
            let mut nb = b;
            nb[4] -= 1;
            nb[promo] += 1;
            if let Some((ck, _)) = MaterialKey::from_side_counts(w, nb) {
                deps.insert(ck);
            }
            for j in 0..5 {
                if w[j] > 0 {
                    let mut nw = w;
                    nw[j] -= 1;
                    if let Some((ck, _)) = MaterialKey::from_side_counts(nw, nb) {
                        deps.insert(ck);
                    }
                }
            }
        }
    }

    deps.into_iter().collect()
}

/// Computes the topologically ordered transitive closure of `targets` (dependencies first).
pub fn topological_closure(targets: &[MaterialKey]) -> Vec<MaterialKey> {
    let mut visited = HashSet::new();
    let mut stack: Vec<MaterialKey> = targets.to_vec();
    while let Some(k) = stack.pop() {
        if !visited.insert(k) {
            continue;
        }
        for dep in direct_dependencies(k) {
            if !visited.contains(&dep) {
                stack.push(dep);
            }
        }
    }
    let mut order: Vec<MaterialKey> = visited.into_iter().collect();
    order.sort_by_key(|k| (k.men(), k.total_pawns(), *k));
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_canonical_table_counts() {
        assert_eq!(all_tables_up_to(3).len(), 5);
        assert_eq!(all_tables_up_to(4).len(), 5 + 30);
        assert_eq!(all_tables_up_to(5).len(), 5 + 30 + 110);
    }

    #[test]
    fn topological_order_respects_all_dependencies() {
        let all = all_tables_up_to(5);
        let mut seen = HashSet::new();
        for key in &all {
            for dep in direct_dependencies(*key) {
                assert!(
                    seen.contains(&dep),
                    "dependency {dep} must precede {key} in topological order"
                );
            }
            seen.insert(*key);
        }
    }
}
