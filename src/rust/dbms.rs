//! ω-Y → DBMS, ported from ne-rewritten.
//!
//! The reference is `to_dbms_display` in `src/notations/Y/Omega_Y.ts`: the
//! sequence is drawn as a mountain, and each column is read back as one comma
//! per separator followed by the depth. That is the reference's `ADBMS`
//! spelling of the column — the other two spellings hold the same mountain.
//!
//! The mountain is a per-column stack of entries linked four ways, so it is
//! held in an arena of indices rather than as a tree of references.

/// One entry of the mountain.
#[derive(Clone, Default)]
struct Entry {
    /// `None` only for the phantom entry that closes a column.
    value: Option<i64>,
    /// Vertical position, lowest coordinate first.
    y: Vec<i64>,
    left_down: Option<usize>,
    right_up: Option<usize>,
    right_down: Option<usize>,
    left_up: Vec<usize>,
    /// Row difference from the entry below-left.
    sep: i64,
    /// One more than the depth of the entry above-left, if there is one.
    depth: i64,
}

/// Lexicographic on the vertical, shorter first; equal length compares from
/// the top down.
fn vertical_compare(a: &[i64], b: &[i64]) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    if a.len() != b.len() {
        return a.len().cmp(&b.len());
    }
    for i in (0..a.len()).rev() {
        match a[i].cmp(&b[i]) {
            Ordering::Equal => {}
            other => return other,
        }
    }
    Ordering::Equal
}

/// `y` raised in dimension `d`, with everything below it cleared.
fn vertical_increase(y: &[i64], d: usize) -> Vec<i64> {
    let mut c = y.to_vec();
    if c.len() <= d {
        c.resize(d + 1, 0);
    }
    c[d] += 1;
    for v in c.iter_mut().take(d) {
        *v = 0;
    }
    c
}

/// The highest dimension in which the two verticals differ, or -1.
fn dimension_difference(c1: &[i64], c2: &[i64]) -> i64 {
    let mut d = c1.len().max(c2.len()) as i64;
    while d > 0 {
        d -= 1;
        let a = c1.get(d as usize).copied();
        let b = c2.get(d as usize).copied();
        if a != b {
            return d;
        }
    }
    -1
}

/// The mountain drawn from a sequence: one bottom entry and one phantom per
/// column, nothing above yet.
fn from_sequence(seq: &[i64]) -> (Vec<Entry>, Vec<Vec<usize>>) {
    let mut arena: Vec<Entry> = Vec::with_capacity(seq.len() * 2);
    let mut columns: Vec<Vec<usize>> = Vec::with_capacity(seq.len());
    for (i, &value) in seq.iter().enumerate() {
        let bottom = arena.len();
        arena.push(Entry {
            value: Some(value),
            y: vec![1],
            ..Default::default()
        });
        let phantom = arena.len();
        arena.push(Entry::default());
        arena[bottom].right_down = Some(phantom);
        arena[phantom].right_up = Some(bottom);
        if i > 0 {
            let below = columns[i - 1][1];
            arena[bottom].left_down = Some(below);
            arena[below].left_up.push(bottom);
        }
        columns.push(vec![bottom, phantom]);
    }
    (arena, columns)
}

/// Inserts the entry above `entry`, hanging off `parent`.
fn create_entry(arena: &mut Vec<Entry>, parent: usize, entry: usize) -> usize {
    let value = arena[entry].value.unwrap_or(0) - arena[parent].value.unwrap_or(0);
    let y = vertical_increase(
        &arena[entry].y,
        (dimension_difference(&arena[parent].y, &arena[entry].y) + 1) as usize,
    );
    let new_entry = arena.len();
    arena.push(Entry {
        value: Some(value),
        y,
        left_down: Some(parent),
        right_down: Some(entry),
        ..Default::default()
    });
    arena[entry].right_up = Some(new_entry);
    arena[parent].left_up.push(new_entry);
    new_entry
}

/// Fills every column up to its value of 1.
fn draw_mountain(arena: &mut Vec<Entry>, columns: &mut [Vec<usize>]) {
    for column in columns.iter_mut() {
        loop {
            let entry = column[0];
            if arena[entry].value == Some(1) {
                break;
            }
            let mut parent = entry;
            loop {
                let mut up = arena[parent].left_down.expect("entry has no left-down");
                while let Some(ru) = arena[up].right_up {
                    if vertical_compare(&arena[ru].y, &arena[parent].y)
                        == std::cmp::Ordering::Greater
                    {
                        break;
                    }
                    up = ru;
                }
                parent = up;
                let lower = matches!(
                    (arena[parent].value, arena[entry].value),
                    (Some(p), Some(e)) if p < e
                );
                if lower {
                    break;
                }
            }
            let created = create_entry(arena, parent, entry);
            column.insert(0, created);
        }
    }
}

/// Computes `sep` and `depth` for every entry above a bottom.
///
/// The depth chain is cut where the entry above-left sits on a different row,
/// so a column restarts at 1 instead of counting the whole staircase.
fn draw_dbms_mountain(arena: &mut [Entry], columns: &[Vec<usize>]) {
    for column in columns {
        for &entry in column[..column.len().saturating_sub(2)].iter().rev() {
            if arena[entry].y.is_empty() {
                continue;
            }
            let below = arena[entry].left_down.expect("entry has no left-down");
            arena[entry].sep = dimension_difference(&arena[entry].y, &arena[below].y);
            let above = arena[below].right_up.filter(|&left| {
                vertical_compare(&arena[left].y, &arena[entry].y) == std::cmp::Ordering::Equal
            });
            arena[entry].depth = match above {
                Some(left) => arena[left].depth + 1,
                None => 1,
            };
        }
    }
}

/// The DBMS form of a ω-Y sequence, e.g. `1,3,4` → `()(,1,,1)(,2)`.
pub fn from_omega_y(seq: &[i64]) -> String {
    let (mut arena, mut columns) = from_sequence(seq);
    draw_mountain(&mut arena, &mut columns);
    draw_dbms_mountain(&mut arena, &columns);

    let mut out = String::new();
    for column in &columns {
        out.push('(');
        for &entry in column[..column.len().saturating_sub(2)].iter().rev() {
            for _ in 0..arena[entry].sep + 1 {
                out.push(',');
            }
            out.push_str(&arena[entry].depth.to_string());
        }
        out.push(')');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checked against `to_dbms_display` in ne-rewritten.
    #[test]
    fn matches_the_reference() {
        let cases: &[(&[i64], &str)] = &[
            (&[1], "()"),
            (&[1, 2], "()(,1)"),
            (&[1, 2, 4], "()(,1)(,2,1)"),
            (&[1, 3], "()(,1,,1)"),
            (&[1, 3, 4], "()(,1,,1)(,2)"),
            (
                &[1, 3, 4, 2, 5, 8, 10],
                "()(,1,,1)(,2)(,1)(,2,1,,1)(,3,1,,1)(,4,1)",
            ),
        ];
        for (seq, want) in cases {
            assert_eq!(&from_omega_y(seq), want, "{seq:?}");
        }
    }

    #[test]
    fn empty_is_empty() {
        assert_eq!(from_omega_y(&[]), "");
    }
}
