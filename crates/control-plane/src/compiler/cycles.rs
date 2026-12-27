//! Cascade loop protection: nodes are vertices, "node A has a cascade outbound to an inbound of
//! node B" is an edge A -> B. Any cycle (including A -> A) is rejected.

use std::collections::HashMap;
use uuid::Uuid;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mark {
    InProgress,
    Done,
}

/// Returns the vertices of one cycle (first vertex repeated at the end), if any.
pub fn find_cycle(edges: &[(Uuid, Uuid)]) -> Option<Vec<Uuid>> {
    let mut adj: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for (from, to) in edges {
        adj.entry(*from).or_default().push(*to);
    }
    let mut starts: Vec<Uuid> = adj.keys().copied().collect();
    starts.sort();

    let mut marks: HashMap<Uuid, Mark> = HashMap::new();
    for start in starts {
        if marks.contains_key(&start) {
            continue;
        }
        // Iterative DFS: stack of (vertex, next child index); `path` mirrors the stack.
        let mut stack: Vec<(Uuid, usize)> = vec![(start, 0)];
        let mut path: Vec<Uuid> = vec![start];
        marks.insert(start, Mark::InProgress);
        while let Some((v, idx)) = stack.last().copied() {
            let children = adj.get(&v).map(Vec::as_slice).unwrap_or(&[]);
            if idx >= children.len() {
                marks.insert(v, Mark::Done);
                stack.pop();
                path.pop();
                continue;
            }
            if let Some(top) = stack.last_mut() {
                top.1 += 1;
            }
            let next = children[idx];
            match marks.get(&next) {
                Some(Mark::InProgress) => {
                    let pos = path.iter().position(|p| *p == next).unwrap_or(0);
                    let mut cycle = path[pos..].to_vec();
                    cycle.push(next);
                    return Some(cycle);
                }
                Some(Mark::Done) => {}
                None => {
                    marks.insert(next, Mark::InProgress);
                    stack.push((next, 0));
                    path.push(next);
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(n: usize) -> Vec<Uuid> {
        (0..n).map(|_| Uuid::new_v4()).collect()
    }

    #[test]
    fn detects_two_and_three_node_cycles_and_self_loops() {
        let v = ids(3);
        assert!(find_cycle(&[(v[0], v[1]), (v[1], v[0])]).is_some());
        let c = find_cycle(&[(v[0], v[1]), (v[1], v[2]), (v[2], v[0])]).unwrap();
        assert_eq!(c.first(), c.last());
        assert_eq!(c.len(), 4);
        assert!(find_cycle(&[(v[0], v[0])]).is_some());
    }

    #[test]
    fn accepts_chains_and_diamonds() {
        let v = ids(4);
        assert!(find_cycle(&[]).is_none());
        assert!(find_cycle(&[(v[0], v[1]), (v[1], v[2])]).is_none());
        assert!(find_cycle(&[(v[0], v[1]), (v[0], v[2]), (v[1], v[3]), (v[2], v[3])]).is_none());
    }
}
