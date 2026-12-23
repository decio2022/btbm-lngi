//! Conversions from the layered BMS matrix to other matrix notations.
//!
//! 0-Y is a sequence of integers; triangular BMS ("DBMS") is a matrix whose
//! columns are conceptually ragged. Both are plain integer matrices with no
//! nested heights, so they only reach the fragment that has none — the strong
//! fragment keeps its structure in the heights, and neither notation can carry
//! it. Past that the callers fall back to the BTBMS display.
//!
//! TBMS (transfinite BMS) is the one notation that does carry the heights: it
//! writes a run of `alpha` equal rows as `v^alpha`, so the height becomes an
//! exponent. See [`tbms`].

use std::cmp::Ordering;

use super::bocf;
use super::notation::Btbm;
use super::types::{Column, Entry, Expr};

/// Columns of equal length, `i64` because the 0-Y counts grow past `i32`.
type Matrix = Vec<Vec<i64>>;

/// The layered expression as a plain matrix, or `None` when a column carries a
/// nested height.
fn matrix(layered: &[Column]) -> Option<Matrix> {
    let mut out: Matrix = Vec::with_capacity(layered.len());
    let mut rows = 0;
    for col in layered {
        let mut c = Vec::with_capacity(col.len());
        for entry in col {
            if !entry.height.is_empty() {
                return None;
            }
            c.push(entry.value + 1);
        }
        rows = rows.max(c.len());
        out.push(c);
    }
    // A BMS matrix always has at least the bottom row, even when every column
    // is the zero column — `(0)` is one empty column here.
    rows = rows.max(1);
    for col in &mut out {
        col.resize(rows, 0);
    }
    Some(out)
}

// ---------------------------------------------------------------------------
// BMS → 0-Y
// ---------------------------------------------------------------------------

/// `1,2,4,…`: one count per column, accumulated up the rows.
fn bms_to_0y_values(m: &Matrix) -> Vec<i64> {
    let cols = m.len();
    if cols == 0 {
        return Vec::new();
    }
    let rows = m[0].len();

    let mut result = vec![1i64; cols];
    for row in (0..rows).rev() {
        let mut stack: Vec<usize> = Vec::new();
        for col in 0..cols {
            while let Some(&back) = stack.last() {
                if m[back][row] >= m[col][row] {
                    stack.pop();
                } else {
                    break;
                }
            }
            if let Some(&back) = stack.last() {
                result[col] += result[back];
            }
            stack.push(col);
        }
    }

    result
}

fn join_values(values: &[i64]) -> String {
    values
        .iter()
        .map(|v| v.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

fn bms_to_0y(m: &Matrix) -> String {
    join_values(&bms_to_0y_values(m))
}

// ---------------------------------------------------------------------------
// BMS → triangular BMS
// ---------------------------------------------------------------------------

fn col_less(a: &[i64], b: &[i64]) -> bool {
    let n = a.len().min(b.len());
    for i in 0..n {
        if a[i] != b[i] {
            return a[i] < b[i];
        }
    }
    a.len() < b.len()
}

/// Lexicographic comparison of two column sequences.
fn seq_cmp(a: &Matrix, b: &Matrix) -> i32 {
    let n = a.len().min(b.len());
    for i in 0..n {
        if a[i] == b[i] {
            continue;
        }
        return if col_less(&a[i], &b[i]) { -1 } else { 1 };
    }
    match a.len().cmp(&b.len()) {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}

/// Largest 1-based row whose entry is positive; 0 if the column is all zero.
fn last_positive_row(col: &[i64]) -> i64 {
    for i in (0..col.len()).rev() {
        if col[i] > 0 {
            return i as i64 + 1;
        }
    }
    0
}

fn increment_prefix(col: &[i64], count: i64) -> Vec<i64> {
    let mut r = col.to_vec();
    for i in 0..(count as usize).min(r.len()) {
        r[i] += 1;
    }
    r
}

fn increment_row(col: &[i64], row: i64) -> Vec<i64> {
    let mut r = col.to_vec();
    if row >= 1 && (row as usize) <= r.len() {
        r[(row - 1) as usize] += 1;
    }
    r
}

fn first_row_column(value: i64, n: usize) -> Vec<i64> {
    let mut r = vec![0i64; n];
    if n > 0 {
        r[0] = value;
    }
    r
}

/// For every row and column, which columns to the left are ancestors.
///
/// Stored as bit sets rather than sets of indices: the ancestor set of a cell is
/// a copy of its parent's plus the parent, so a plain set costs O(columns) per
/// cell to copy, which is what made wide matrices take tens of milliseconds.
struct AncestorIndex {
    n: usize,
    columns: usize,
    words: usize,
    parents: Vec<Vec<i32>>,
    ancestors: Vec<Vec<Vec<u64>>>,
}

impl AncestorIndex {
    fn new(cols: &Matrix) -> Self {
        if cols.is_empty() {
            return AncestorIndex {
                n: 0,
                columns: 0,
                words: 0,
                parents: Vec::new(),
                ancestors: Vec::new(),
            };
        }
        let columns = cols.len();
        let n = cols[0].len();
        let words = (columns + 63) / 64;

        let mut parents = vec![vec![-1i32; columns]; n + 1];
        let mut ancestors: Vec<Vec<Vec<u64>>> = vec![vec![vec![0u64; words]; columns]; n + 1];

        // Row 0 is virtual: every column to the left is an ancestor.
        for c in 1..columns {
            parents[0][c] = c as i32 - 1;
            for a in 0..c {
                ancestors[0][c][a / 64] |= 1 << (a % 64);
            }
        }

        for row in 1..=n {
            let vi = row - 1;
            for c in 0..columns {
                let mut parent: i32 = -1;
                // Right to left: the nearest column whose entry is smaller.
                for a in (0..c).rev() {
                    if ancestors[row - 1][c][a / 64] & (1 << (a % 64)) == 0 {
                        continue;
                    }
                    if cols[a][vi] < cols[c][vi] {
                        parent = a as i32;
                        break;
                    }
                }
                parents[row][c] = parent;
                if parent >= 0 {
                    let pu = parent as usize;
                    let src = ancestors[row][pu].clone();
                    let dst = &mut ancestors[row][c];
                    for (d, v) in dst.iter_mut().zip(src.iter()) {
                        *d |= *v;
                    }
                    dst[pu / 64] |= 1 << (pu % 64);
                }
            }
        }

        AncestorIndex {
            n,
            columns,
            words,
            parents,
            ancestors,
        }
    }

    fn has_ancestor_column(&self, element: usize, row: usize, ancestor: usize) -> bool {
        if row > self.n || element >= self.columns || ancestor >= self.columns {
            return false;
        }
        let bits = &self.ancestors[row][element];
        bits[ancestor / 64] & (1 << (ancestor % 64)) != 0
    }

    fn parent_is_column(&self, element: usize, row: usize, parent: usize) -> bool {
        if row > self.n || element >= self.columns {
            return false;
        }
        self.parents[row][element] == parent as i32
    }
}

/// `None` when the matrix has no triangular form (the reference gives up too).
fn bms_to_triangular(m: &Matrix) -> Option<Matrix> {
    let mut cols = m.to_vec();
    if cols.is_empty() {
        return Some(Vec::new());
    }
    let n = cols[0].len();
    if n < 2 {
        return Some(cols);
    }

    let mut idx = 0usize;
    let mut steps = 0i64;
    const STEP_LIMIT: i64 = 100_000;

    while idx < cols.len() {
        steps += 1;
        if steps > STEP_LIMIT {
            return None;
        }

        let x = cols[idx].clone();
        let k = last_positive_row(&x);
        if k >= n as i64 - 1 {
            idx += 1;
            continue;
        }

        let y = increment_prefix(&x, k + 1);
        let z = increment_row(&y, k + 2);

        let x_start = idx + 1;
        if x_start >= cols.len() || col_less(&cols[x_start], &z) {
            idx += 1;
            continue;
        }

        let mut x_end = x_start;
        while x_end < cols.len() && !col_less(&cols[x_end], &z) {
            x_end += 1;
        }

        let ancestor = AncestorIndex::new(&cols);
        let mut x_prime: Matrix = Vec::new();

        for cursor in x_start..x_end {
            let t = cols[cursor].clone();

            let mut l: i64 = -1;
            for row in 0..=(k as usize + 1) {
                if ancestor.has_ancestor_column(cursor, row, idx) {
                    l = row as i64;
                }
            }
            if l < 0 {
                return None;
            }

            let is_last = cursor == x_end - 1;
            if is_last {
                if (l as usize) >= n {
                    return None;
                }
                if ancestor.parent_is_column(cursor, l as usize, idx) && t[l as usize] == 0 {
                    l -= 1;
                }
            }
            if l < 0 {
                return None;
            }

            x_prime.push(increment_prefix(&t, l));
        }

        let mut insertion: Matrix = Vec::new();
        insertion.push(y.clone());
        insertion.extend(x_prime.iter().cloned());

        let mut comparison = insertion.clone();
        comparison.push(first_row_column(y[0] + 1, n));

        let remainder: Matrix = cols[x_end..].to_vec();

        // X is always deleted; the replacement only goes in when it compares
        // greater than what follows it.
        cols.drain(x_start..x_end);
        if seq_cmp(&comparison, &remainder) > 0 {
            let mut next: Matrix = Vec::with_capacity(cols.len() + insertion.len());
            next.extend_from_slice(&cols[..x_start]);
            next.extend(insertion);
            next.extend_from_slice(&cols[x_start..]);
            cols = next;
        }

        idx += 1;
    }

    Some(cols)
}

// ---------------------------------------------------------------------------
// Entry points
// ---------------------------------------------------------------------------

/// The trimmed matrix: `(0)(1,1)(2,2,2)`. Trailing zeros are padding, so they
/// are dropped; the ragged shape is the notation.
fn render(m: &Matrix) -> String {
    let mut out = String::new();
    for col in m {
        let mut len = col.len();
        while len > 0 && col[len - 1] == 0 {
            len -= 1;
        }
        if len == 0 {
            out.push_str("(0)");
            continue;
        }
        out.push('(');
        for (i, v) in col[..len].iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str(&v.to_string());
        }
        out.push(')');
    }
    out
}

/// The ordinal as a 0-Y sequence, e.g. `1,2,4,8`.
///
/// No column cap: both passes are linear in the matrix and cost microseconds,
/// unlike the OCF rewrites, which is what the cap exists for.
pub fn zero_y(n: &Btbm, expr: &Expr) -> Option<String> {
    let m = matrix(&n.convert_to_layer(expr))?;
    Some(bms_to_0y(&m))
}

/// The ordinal as DBMS, e.g. `()(,1)(,2,1)`.
///
/// DBMS is read off the ω-Y mountain, so it is complete in ω-Y; the range it
/// inherits is the BTBMS↔ω-Y one: `None` at or above `(0)(1^(2,1))`.
pub fn dbms(n: &Btbm, expr: &Expr, cap: Option<usize>) -> Option<String> {
    let text = omega_y(n, expr, cap)?;
    let (body, cut) = match text.strip_suffix('…') {
        Some(rest) => (rest, true),
        None => (text.as_str(), false),
    };
    let seq: Vec<i64> = body
        .split(',')
        .map(|t| t.parse().ok())
        .collect::<Option<_>>()?;
    let mut out = crate::dbms::from_omega_y(&seq);
    if cut {
        out.push('…');
    }
    Some(out)
}

/// The ordinal as a 1-Y sequence, e.g. `1,2,4,8`.
///
/// The DBMS matrix is read back as an ordinary BMS matrix — ragged columns
/// padded with zeros — and the 0-Y conversion runs on that.
///
/// 1-Y and ω-Y are different systems, not two names for one. They agree up to
/// the limit of `1,3,9,27,81,243,729,…` — two embeddings, one in each
/// direction, prove the equality — and what a sequence above it means in the
/// other system is not known: the first place they differ is
/// ω-Y `1,3,10` = 1-Y `1,4`, and which BTBMS ordinal that is, is not
/// known either. Everything this reaches is below SHO (`1,3`), so it lies
/// in the shared part.
pub fn one_y(n: &Btbm, expr: &Expr) -> Option<String> {
    let m = matrix(&n.convert_to_layer(expr))?;
    Some(join_values(&one_y_values(&m)?))
}

/// `(0)(1^(2))`, SHO — the suspected `PTO(Z_2)` — where the walk speeds up.
pub(crate) fn sho() -> Expr {
    vec![
        Vec::new(),
        vec![Entry {
            value: 0,
            height: vec![vec![Entry {
                value: 1,
                height: Vec::new(),
            }]],
        }],
    ]
}

/// The ordinal as an ω-Y sequence, for display.
///
/// Below SHO the old 1-Y pass is used: it agrees with ω-Y there and costs a
/// fraction of the exact converter, which is what keeps the panel inside a
/// frame. From SHO on, the sequence is the exact one through the ωMN mountain;
/// past `(0)(1^(2,1))` that declines and the caller shows the BTBMS form.
///
/// The exact pass cuts wide input at `(0)(1^(2))(2)`; below SHO nothing is cut,
/// because every term there is short enough to convert whole.
pub fn omega_y(n: &Btbm, expr: &Expr, cap: Option<usize>) -> Option<String> {
    if n.compare(expr, &sho()) == Ordering::Less {
        return one_y(n, expr);
    }
    crate::hub::omega_y(n, expr, cap)
}

/// The 1-Y/ω-Y sequence behind [`one_y`], as numbers (the Vulcaniz bound needs
/// to compare them).
fn one_y_values(m: &Matrix) -> Option<Vec<i64>> {
    if m.is_empty() {
        return Some(Vec::new());
    }
    let mut tri = bms_to_triangular(m)?;
    let rows = tri.iter().map(Vec::len).max().unwrap_or(0);
    for col in &mut tri {
        col.resize(rows, 0);
    }
    Some(bms_to_0y_values(&tri))
}

// ---------------------------------------------------------------------------
// BMS → Vulcaniz
// ---------------------------------------------------------------------------

/// The reference stops Vulcaniz at the `1,2,4,…,512` tower: the correspondence
/// below it was checked, above it is unproven.
const VULCANIZ_LIMIT: [i64; 10] = [1, 2, 4, 8, 16, 32, 64, 128, 256, 512];

/// Lexicographic comparison of two integer sequences; a strict prefix is less.
fn sequence_less(a: &[i64], b: &[i64]) -> bool {
    for i in 0..a.len().min(b.len()) {
        if a[i] != b[i] {
            return a[i] < b[i];
        }
    }
    a.len() < b.len()
}

/// BMS → PMS: each entry becomes the distance to the last column whose entry
/// one row lower was the previous depth (the "marked distance" reading).
fn bms_to_pms(m: &Matrix) -> Option<Matrix> {
    let cols = m.len();
    if cols == 0 {
        return Some(Vec::new());
    }
    let rows = m[0].len();
    let max = m.iter().flat_map(|c| c.iter()).copied().max().unwrap_or(0) as usize;
    // Per row, the last 1-based column index seen at each depth.
    let mut last = vec![vec![0i64; max + 1]; rows];
    let mut out = vec![vec![0i64; rows]; cols];
    for i in 0..cols {
        for j in 0..rows {
            let depth = m[i][j] as usize;
            if depth > 0 {
                let parent = last[j][depth - 1];
                if parent == 0 {
                    return None;
                }
                out[i][j] = i as i64 + 1 - parent;
            }
            last[j][depth] = i as i64 + 1;
        }
    }
    Some(out)
}

/// PMS → Vulcaniz: for each column, the height of every entry's parent chain,
/// flattened into one integer sequence.
fn pms_to_vz(m: &Matrix) -> String {
    let cols = m.len();
    let rows = m.first().map(Vec::len).unwrap_or(0);
    let mut sequence: Vec<i64> = Vec::new();
    for i in 0..cols {
        let mut heights: Vec<i64> = Vec::with_capacity(rows);
        for j in 0..rows {
            let mut height = -1i64;
            let mut index = i as i64 + 1;
            while index > 0 {
                height += 1;
                let dist = m[index as usize - 1][j];
                index -= if dist != 0 { dist } else { index };
            }
            heights.push(height);
        }
        while heights.len() > 1 && *heights.last().unwrap() == 0 {
            heights.pop();
        }
        let v = heights[0] + 1;
        sequence.push(v);
        for h in &heights[1..] {
            sequence.push(v + h + 1);
        }
    }
    join_values(&sequence)
}

/// The ordinal as a Vulcaniz sequence, e.g. `1,2,4,4`.
///
/// `None` outside the fragment the reference covers (the `1,2,4,…,512` tower
/// and beyond), where the caller falls back to the BTBMS form.
pub fn vulcaniz(n: &Btbm, expr: &Expr) -> Option<String> {
    let m = matrix(&n.convert_to_layer(expr))?;
    if !sequence_less(&one_y_values(&m)?, &VULCANIZ_LIMIT) {
        return None;
    }
    let pms = bms_to_pms(&m)?;
    Some(pms_to_vz(&pms))
}

// ---------------------------------------------------------------------------
// BTBMS → TBMS
// ---------------------------------------------------------------------------

/// One row of an expression with the numbers as the display prints them
/// (`value + 1`), so that the shifts below read the way the notation is
/// written. An empty column stays empty and prints as `(0)`.
#[derive(Clone)]
struct Node {
    value: i64,
    height: Ast,
}

type Ast = Vec<Vec<Node>>;

fn ast(expr: &[Column]) -> Ast {
    expr.iter()
        .map(|col| {
            col.iter()
                .map(|entry| Node {
                    value: entry.value + 1,
                    height: ast(&entry.height),
                })
                .collect()
        })
        .collect()
}

/// `(0)(1^(2,1))`, the notation's limit and the first term TBMS does not
/// cover: past it the panel falls back to the ordinary BTBMS form.
fn tbms_ceiling() -> Expr {
    let row = Entry {
        value: 0,
        height: Vec::new(),
    };
    vec![
        Vec::new(),
        vec![Entry {
            value: 0,
            height: vec![vec![
                Entry {
                    value: 1,
                    height: Vec::new(),
                },
                row,
            ]],
        }],
    ]
}

/// The ordinal as TBMS, e.g. `(0)(1^(0)(1))` for `(0)(1^(2))`.
///
/// A row `v^(H)` becomes `v^(omega^norm(H))`, where `norm` lowers the height's
/// first row to 0. The exponent itself is [`omega_pow`], so the translation
/// never has to leave `omega^X` unevaluated. The rows of one column add up, so
/// a column whose first row carries a height contributes one `omega^` per row.
///
/// `(2,1)`, the notation's limit, has no exponent below `Omega`; it prints as
/// `(0)(1^Omega)`, the one case that stays a symbol.
///
/// `cap` keeps at most that many columns, the rest becoming an ellipsis — the
/// same display-only cut the BTBMS renderer makes.
pub fn tbms(n: &Btbm, expr: &Expr, cap: Option<usize>) -> Option<String> {
    if n.compare(expr, &tbms_ceiling()) != Ordering::Less {
        return None;
    }
    let (expr, truncated) = cut(expr, cap);
    Some(finish(translate(&ast(expr), false), truncated))
}

/// The prefix `cap` allows, and whether anything was dropped.
fn cut(expr: &Expr, cap: Option<usize>) -> (&[Column], bool) {
    match cap {
        Some(c) if expr.len() > c => (&expr[..c], true),
        _ => (expr, false),
    }
}

fn finish(text: String, truncated: bool) -> String {
    if truncated {
        text + "…"
    } else {
        text
    }
}

fn translate(ast: &Ast, latex: bool) -> String {
    let f = |h: &Ast| exponent(h, latex);
    let sum = |rows: &[Node]| summed(rows, latex);
    column_loop(ast, &f, &sum, latex)
}

/// The rows' own `omega^` terms, joined: `omega^a + omega^b` is written by
/// putting the two next to each other, so the sum needs no work of its own.
fn summed(rows: &[Node], latex: bool) -> String {
    rows.iter()
        .map(|row| exponent(&row.height, latex))
        .collect()
}

/// `f` rewrites one height; `sum` rewrites the whole exponent of a column
/// whose first row carries one, which is the sum of its rows' exponents.
///
/// In LaTeX form a superscript is a `^{...}` group, which is what KaTeX needs;
/// in plain form it stays `^(...)`, the notation's own shape.
fn column_loop(
    ast: &Ast,
    f: &dyn Fn(&Ast) -> String,
    sum: &dyn Fn(&[Node]) -> String,
    latex: bool,
) -> String {
    ast.iter().map(|col| column(col, f, sum, latex)).collect()
}

/// A whole column `(v^H)`: the superscript group is the column's exponent.
fn sup(value: i64, height: String, latex: bool) -> String {
    if latex {
        format!("({}^{{{}}})", value, height)
    } else {
        format!("({}^{})", value, height)
    }
}

/// One row `v^H` inside a multi-row column, where the parentheses are the
/// column's rather than the row's.
fn row_sup(value: i64, height: String, latex: bool) -> String {
    if latex {
        format!("{}^{{{}}}", value, height)
    } else {
        format!("{}^{}", value, height)
    }
}

fn column(
    col: &[Node],
    f: &dyn Fn(&Ast) -> String,
    sum: &dyn Fn(&[Node]) -> String,
    latex: bool,
) -> String {
    if col.is_empty() {
        return "(0)".to_string();
    }
    if col.len() == 1 {
        let row = &col[0];
        return if row.height.is_empty() {
            format!("({})", row.value)
        } else {
            sup(row.value, f(&row.height), latex)
        };
    }
    if col[0].height.is_empty() {
        // The first row is plain, so the rows stay rows.
        let rows: Vec<String> = col
            .iter()
            .map(|row| {
                if row.height.is_empty() {
                    row.value.to_string()
                } else {
                    row_sup(row.value, f(&row.height), latex)
                }
            })
            .collect();
        return format!("({})", rows.join(","));
    }
    // The first row carries a height: the whole column collapses into it, and
    // the rows add up.
    sup(col[0].value, sum(col), latex)
}

/// `omega^norm(height)`, or `(0)` for the empty height (one row).
///
/// The height normalises to a term, [`omega_pow`] raises it, and the result
/// goes through the same rewrite — the exponent is always evaluated.
fn exponent(height: &Ast, latex: bool) -> String {
    if height.is_empty() {
        return "(0)".to_string();
    }
    if is_limit_height(height) {
        return if latex {
            "\\Omega".to_string()
        } else {
            "Ω".to_string()
        };
    }
    let normal = normalise(height);
    translate(&ast(&omega_pow(&to_expr(&normal))), latex)
}

/// `(2,1)`: the height of the notation's limit, whose exponent is `Omega`.
fn is_limit_height(height: &Ast) -> bool {
    height.len() == 1
        && height[0].len() == 2
        && height[0][0].value == 2
        && height[0][0].height.is_empty()
        && height[0][1].value == 1
        && height[0][1].height.is_empty()
}

/// Lower every column's first row by the first column's, so the height starts
/// at 0 and reads as a PrSS expression.
fn normalise(height: &Ast) -> Ast {
    let base = height[0].first().map_or(0, |row| row.value);
    height
        .iter()
        .map(|col| {
            col.iter()
                .enumerate()
                .map(|(i, row)| Node {
                    value: if i == 0 { row.value - base } else { row.value },
                    height: row.height.clone(),
                })
                .collect()
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Mixed TBMS
// ---------------------------------------------------------------------------

/// The top of the range where BOCF is worth trying: `(0)(1,1,1)`.
fn bocf_ceiling() -> Expr {
    let row = Entry {
        value: 0,
        height: Vec::new(),
    };
    vec![Vec::new(), vec![row.clone(), row.clone(), row]]
}

/// TBMS, but every exponent BOCF can name is written as BOCF.
///
/// The whole term is tried first; past `(0)(1,1,1)` that is not worth doing,
/// so from there on only the exponents go through BOCF. An exponent is
/// `omega ^ norm(H)`, computed by BOCF's own `omega ^` (`exp_term`) rather
/// than by expanding it back into rows, so a height that TBMS would have to
/// spell out in rows is still named here — as long as it is itself below
/// `(0)(1,1,1)`.
///
/// `cap` cuts the matrix columns the way it does in [`tbms`], but only in that
/// second case: a BOCF term's columns are not the matrix's, so cutting the
/// input would name a different ordinal rather than a prefix of this one.
pub fn mixed_tbms(n: &Btbm, expr: &Expr, cap: Option<usize>, latex: bool) -> Option<String> {
    if n.compare(expr, &tbms_ceiling()) != Ordering::Less {
        return None;
    }
    if let Some(text) = whole_bocf(n, expr, latex) {
        return Some(text);
    }
    let (expr, truncated) = cut(expr, cap);
    let text = mixed_loop(n, &ast(expr), latex);
    Some(if latex {
        if truncated { text + "\\ldots" } else { text }
    } else {
        finish(text, truncated)
    })
}

/// The term in BOCF, when the whole thing is small enough for that to be
/// worth doing.
fn whole_bocf(n: &Btbm, expr: &Expr, latex: bool) -> Option<String> {
    if n.compare(expr, &bocf_ceiling()) == Ordering::Less {
        if latex {
            bocf::bocf_latex(n, expr)
        } else {
            bocf::bocf_ascii(n, expr)
        }
    } else {
        None
    }
}

fn mixed_loop(n: &Btbm, ast: &Ast, latex: bool) -> String {
    column_loop(
        ast,
        &|h| exponent_mixed(n, h, latex),
        &|rows| sum_mixed(n, rows, latex),
        latex,
    )
}

fn exponent_mixed(n: &Btbm, height: &Ast, latex: bool) -> String {
    if height.is_empty() || is_limit_height(height) {
        return exponent(height, latex);
    }
    let normal = normalise(height);
    let term = to_expr(&normal);
    if n.compare(&term, &bocf_ceiling()) == Ordering::Less {
        let named = if latex {
            bocf::omega_pow_latex(n, &term)
        } else {
            bocf::omega_pow_ascii(n, &term)
        };
        if let Some(text) = named {
            return text;
        }
    }
    mixed_loop(n, &ast(&omega_pow(&term)), latex)
}

/// The exponent of a column whose first row carries a height: the rows' own
/// exponents, added up into one term so that BOCF names the sum as a whole
/// (`w+3`) instead of only its first row.
fn sum_mixed(n: &Btbm, rows: &[Node], latex: bool) -> String {
    let mut total: Expr = Vec::new();
    for row in rows {
        if row.height.is_empty() {
            // `omega^0 = 1`, the empty column.
            total.push(Vec::new());
            continue;
        }
        if is_limit_height(&row.height) {
            // `omega^Omega` has no expression to add up; keep the rows' forms.
            return summed(rows, latex);
        }
        total.extend(omega_pow(&to_expr(&normalise(&row.height))));
    }
    if n.compare(&total, &bocf_ceiling()) == Ordering::Less {
        let named = if latex {
            bocf::bocf_latex(n, &total)
        } else {
            bocf::bocf_ascii(n, &total)
        };
        if let Some(text) = named {
            return text;
        }
    }
    mixed_loop(n, &ast(&total), latex)
}

/// Back to the crate's expression, where `(0)` is the empty column.
fn to_expr(ast: &Ast) -> Expr {
    ast.iter()
        .map(|col| {
            if col.len() == 1 && col[0].value == 0 && col[0].height.is_empty() {
                Vec::new()
            } else {
                col.iter()
                    .map(|row| Entry {
                        value: row.value - 1,
                        height: to_expr(&row.height),
                    })
                    .collect()
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// omega ^ X
// ---------------------------------------------------------------------------

/// A `(1)` column: the marker the segment rule splits at.
fn is_one(col: &Column) -> bool {
    col.len() == 1 && col[0].value == 0 && col[0].height.is_empty()
}

/// Raise every column's first row by one.
///
/// A row that carries a height keeps it and a new first row goes in front, so
/// `(2^ω)` becomes `(3,2^ω)` rather than `(3^ω)`: the height counts rows, and
/// one more row does not change the count.
fn shift_first_row(expr: &[Column]) -> Expr {
    expr.iter()
        .map(|col| {
            if col.is_empty() {
                return vec![Entry {
                    value: 0,
                    height: Vec::new(),
                }];
            }
            let mut out = col.clone();
            if out[0].height.is_empty() {
                out[0].value += 1;
            } else {
                let value = out[0].value + 1;
                out.insert(
                    0,
                    Entry {
                        value,
                        height: Vec::new(),
                    },
                );
            }
            out
        })
        .collect()
}

/// `omega ^ T(expr)` as an expression.
///
/// Write `A` for the argument, `A+1` for the shift below, and split `A` at the
/// second `(0)`: `R` runs from it to the end, `Q` is the first `(1)` before it
/// (the whole expression is searched when there is no second `(0)`), and `P` is
/// the prefix left over. Then
///
/// ```text
/// F(A) = (0)            A empty
///        (0) ++ A+1     P = (0)
///        P ++ A+1       Q present
///        P ++ R+1       Q absent
/// ```
///
/// and `|F(A)| = omega^|A|` — proved for BM4, and the same identity is taken
/// for the transfinite variants, which is why BTBMS and TBMS share it. The
/// `Q`-absent case returns `P` unchanged when `R` is empty as well, which is
/// what makes `omega^eps_0 = eps_0` come out as `(0)(1,1) -> (0)(1,1)`.
pub fn omega_pow(expr: &Expr) -> Expr {
    if expr.is_empty() {
        return vec![Vec::new()];
    }
    let mut zeros = 0;
    let mut third = expr.len();
    for (i, col) in expr.iter().enumerate() {
        if col.is_empty() {
            zeros += 1;
            if zeros == 2 {
                third = i;
                break;
            }
        }
    }
    let second = (0..third).find(|&i| is_one(&expr[i]));
    let first = &expr[..second.unwrap_or(third)];

    if first.len() == 1 && first[0].is_empty() {
        let mut out = vec![Vec::new()];
        out.extend(shift_first_row(expr));
        return out;
    }
    let mut out: Vec<Column> = first.to_vec();
    match second {
        Some(k) => {
            out.extend(shift_first_row(first));
            out.extend(shift_first_row(&expr[k..third]));
            out.extend(shift_first_row(&expr[third..]));
        }
        None => out.extend(shift_first_row(&expr[third..])),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn term(n: &Btbm, s: &str) -> Expr {
        n.from_display(s).expect("test input")
    }

    /// One count per column, accumulated up the rows.
    #[test]
    fn zero_y_sequence() {
        let n = Btbm::new();
        let cases = [
            ("(0)", "1"),
            ("(0)(0)", "1,1"),
            ("(0)(1)", "1,2"),
            ("(0)(1)(1)", "1,2,2"),
            ("(0)(1)(2)", "1,2,3"),
            ("(0)(1,1)", "1,3"),
            ("(0)(1,1)(2,1)", "1,3,5"),
            ("(0)(1,1)(2,1)(3,1)", "1,3,5,7"),
            ("(0)(1,1,1)", "1,4"),
            ("(0)(1,1,1)(2,2)", "1,4,8"),
            ("(0)(1,1,1,1)", "1,5"),
            ("(0)(1,1)(2,2)", "1,3,6"),
        ];
        for (src, want) in cases {
            assert_eq!(zero_y(&n, &term(&n, src)).as_deref(), Some(want), "{src}");
        }
    }

    /// 1-Y: the DBMS matrix read back as BMS, then the 0-Y pass.
    #[test]
    fn one_y_sequence() {
        let n = Btbm::new();
        let cases = [
            ("(0)", "1"),
            ("(0)(0)", "1,1"),
            ("(0)(1)", "1,2"),
            ("(0)(1,1)", "1,2,4"),
            ("(0)(1,1)(2,1)", "1,2,4,6"),
            ("(0)(1,1,1)", "1,2,4,8"),
            ("(0)(1,1,1)(2,2)", "1,2,4,8,13"),
            ("(0)(1,1,1,1)", "1,2,4,8,16"),
        ];
        for (src, want) in cases {
            assert_eq!(one_y(&n, &term(&n, src)).as_deref(), Some(want), "{src}");
        }
    }

    /// The two passes must name the same sequence below SHO, or the panel
    /// would jump when it switches between them.
    #[test]
    fn one_y_agrees_with_omega_y_below_sho() {
        let n = Btbm::new();
        let root = term(&n, "(0)(1^(2))");
        let mut frontier: Vec<Expr> = (0..=3).map(|i| n.fs(&root, i)).collect();
        let mut checked = 0;
        for _ in 0..3 {
            let mut next = Vec::new();
            for e in &frontier {
                if n.compare(e, &sho()) != Ordering::Less {
                    continue;
                }
                let old = one_y(&n, e);
                let exact = crate::hub::omega_y(&n, e, None);
                assert_eq!(old, exact, "{}", n.display(e, crate::DisplayType::Plain));
                checked += 1;
                if n.is_limit(e) {
                    for i in 0..=3 {
                        next.push(n.fs(e, i));
                    }
                }
            }
            frontier = next;
        }
        assert!(checked >= 10, "only {checked} terms");
    }

    /// Vulcaniz: the reference's PMS pass, then the parent-chain heights.
    #[test]
    fn vulcaniz_sequence() {
        let n = Btbm::new();
        let cases = [
            ("(0)", "1"),
            ("(0)(1)", "1,2"),
            ("(0)(1,1)", "1,2,4"),
            ("(0)(1,1)(2,1)", "1,2,4,3,5"),
            ("(0)(1,1,1)", "1,2,4,4"),
            ("(0)(1,1,1)(2,2)", "1,2,4,4,3,6"),
            ("(0)(1,1,1,1)", "1,2,4,4,4"),
            ("(0)(1,1,1,1,1)", "1,2,4,4,4,4"),
        ];
        for (src, want) in cases {
            assert_eq!(vulcaniz(&n, &term(&n, src)).as_deref(), Some(want), "{src}");
        }

        // The reference stops at the `1,2,4,…,512` tower: the tower itself and
        // everything past it are outside the checked fragment.
        assert_eq!(
            one_y(&n, &term(&n, "(0)(1,1,1,1,1,1,1,1,1)")).as_deref(),
            Some("1,2,4,8,16,32,64,128,256,512")
        );
        assert_eq!(vulcaniz(&n, &term(&n, "(0)(1,1,1,1,1,1,1,1,1)")), None);
        assert_eq!(vulcaniz(&n, &term(&n, "(0)(1^(2))")), None);
    }

    /// `#+1` follows the transfinite reading: a row without a height goes up
    /// by one, a row with a height gets a new first row in front of it and
    /// keeps the height (`alpha - 1 = alpha`).
    #[test]
    fn shift_first_row_matches_the_tbms_examples() {
        let row = |value: i64| Entry {
            value,
            height: Vec::new(),
        };
        // The height `(1)`, i.e. omega.
        let omega = vec![vec![row(0)]];

        // (1,1,1) -> (2,1,1)
        let plain = vec![row(0), row(0), row(0)];
        let out = shift_first_row(&[plain]);
        assert_eq!(
            out[0].iter().map(|e| e.value).collect::<Vec<_>>(),
            [1, 0, 0]
        );

        // (2^omega) -> (3,2^omega)
        let tall = vec![Entry {
            value: 1,
            height: omega.clone(),
        }];
        let out = shift_first_row(&[tall]);
        assert_eq!(out[0].len(), 2);
        assert_eq!(out[0][0].value, 2);
        assert_eq!(out[0][1].value, 1);
        assert_eq!(out[0][1].height, omega);

        // (4,3^omega) -> (5,3^omega)
        let mixed = vec![
            row(3),
            Entry {
                value: 2,
                height: omega.clone(),
            },
        ];
        let out = shift_first_row(&[mixed]);
        assert_eq!(out[0].len(), 2);
        assert_eq!(out[0][0].value, 4);
        assert_eq!(out[0][1].value, 2);
        assert_eq!(out[0][1].height, omega);
    }

    /// BTBMS → TBMS: a height becomes `omega^` of its normalised form, and the
    /// rows of one column add up.
    #[test]
    fn tbms_form() {
        let n = Btbm::new();
        let cases = [
            ("(0)", "(0)"),
            ("(0)(1)", "(0)(1)"),
            ("(0)(1,1)", "(0)(1,1)"),
            ("(0)(1^(2))", "(0)(1^(0)(1))"),
            ("(0)(1^(2))(1^(2))", "(0)(1^(0)(1))(1^(0)(1))"),
            ("(0)(1^(2))(2,1^(3))", "(0)(1^(0)(1))(2,1^(0)(1))"),
            ("(0)(1^(2))(2^(3))", "(0)(1^(0)(1))(2^(0)(1))"),
            ("(0)(1^(2),1)", "(0)(1^(0)(1)(0))"),
            ("(0)(1^(2),1,1)", "(0)(1^(0)(1)(0)(0))"),
            ("(0)(1^(2),1^(2))", "(0)(1^(0)(1)(0)(1))"),
            ("(0)(1^(2)(2))", "(0)(1^(0)(1)(1))"),
            ("(0)(1^(2)(3))", "(0)(1^(0)(1)(2))"),
        ];
        for (src, want) in cases {
            assert_eq!(
                tbms(&n, &term(&n, src), None).as_deref(),
                Some(want),
                "{src}"
            );
        }
    }

    /// A height with a two-row column needs real ordinal exponentiation, which
    /// the `omega^` above computes; the notation's own limit `(2,1)` is the
    /// first term TBMS declines, so it falls back to the BTBMS form.
    #[test]
    fn tbms_past_the_two_row_height() {
        let n = Btbm::new();
        assert_eq!(
            tbms(&n, &term(&n, "(0)(1^(2)(3,1))"), None).as_deref(),
            Some("(0)(1^(0)(1,1))")
        );
        assert_eq!(
            tbms(&n, &term(&n, "(0)(1^(2)(3,1)(2))"), None).as_deref(),
            Some("(0)(1^(0)(1,1)(1))")
        );
        assert_eq!(tbms(&n, &term(&n, "(0)(1^(2,1))"), None), None);
    }

    /// The cap cuts matrix columns, so it never touches a BOCF term: a BOCF
    /// term's columns are not the matrix's, and a prefix of the input names a
    /// different ordinal rather than a prefix of this one.
    #[test]
    fn tbms_cap_cuts_the_matrix_only() {
        let n = Btbm::new();
        let wide = term(&n, "(0)(1)(1)(1)(1)(1)");
        assert_eq!(
            tbms(&n, &wide, None).as_deref(),
            Some("(0)(1)(1)(1)(1)(1)")
        );
        assert_eq!(tbms(&n, &wide, Some(2)).as_deref(), Some("(0)(1)…"));
        // Below the BOCF ceiling, so the whole term is one short BOCF term.
        assert_eq!(mixed_tbms(&n, &wide, Some(2), false).as_deref(), Some("w^5"));
    }

    /// `omega^` against BOCF's own `omega ^` (`exp_term`) on every branch of
    /// the split: `P = (0)`, `Q` present, and `Q` absent with and without `R`.
    #[test]
    fn omega_pow_matches_bocf() {
        let n = Btbm::new();
        let cases = [
            "(0)",
            "(0)(0)",
            "(0)(0)(0)",
            "(0)(1)",
            "(0)(1)(1)",
            "(0)(1)(2)",
            "(0)(1)(0)(1)",
            "(0)(1,1)",
            "(0)(1,1)(1)",
            "(0)(1,1)(1,1)",
            "(0)(1,1)(0)",
            "(0)(1,1)(0)(1)",
            "(0)(1,1,1)(0)",
        ];
        let mut checked = 0;
        for src in cases {
            let e = term(&n, src);
            // Both sides are the same ordinal written two ways, so one side
            // declining to convert says nothing about the other.
            let (Some(want), Some(got)) = (
                bocf::omega_pow_ascii(&n, &e),
                bocf::bocf_ascii(&n, &omega_pow(&e)),
            ) else {
                continue;
            };
            assert_eq!(got, want, "{src}");
            checked += 1;
        }
        // The list is chosen inside BOCF's range; if a change makes them all
        // skip, the test would otherwise pass without checking anything.
        assert!(checked >= cases.len() - 1, "only {checked} checked");
    }

    /// All of them run per frame, so they have to stay well under a frame
    /// budget.
    #[test]
    fn conversions_stay_cheap() {
        use crate::Lngi;
        use std::time::Instant;

        let l = Lngi::new();
        let n = Btbm::new();
        let mut worst = 0.0f64;
        let mut longest = 0usize;
        for i in 0..400 {
            let v = 2.0 + 2.0 * (i as f64) / 400.0;
            let e = l.ordinal_for_value(v).expr;
            // Best of three: a single sample can be stretched by another test
            // thread, which says nothing about the conversion's own cost.
            let mut best = f64::INFINITY;
            let (mut a, mut c, mut d, mut f) = (None, None, String::new(), String::new());
            for _ in 0..3 {
                let start = Instant::now();
                a = zero_y(&n, &e);
                c = one_y(&n, &e);
                d = tbms(&n, &e, None).unwrap_or_default();
                f = mixed_tbms(&n, &e, None, false).unwrap_or_default();
                best = best.min(start.elapsed().as_secs_f64());
            }
            worst = worst.max(best * 1e3);
            longest = longest
                .max(a.map_or(0, |s| s.len()))
                .max(c.map_or(0, |s| s.len()))
                .max(d.len())
                .max(f.len());
        }
        // All of them are linear in the matrix; a frame is 16 ms.
        let budget = if cfg!(debug_assertions) { 250.0 } else { 8.0 };
        assert!(worst < budget, "worst conversion was {worst:.1} ms");
        assert!(longest > 0);
    }

    /// Nested heights are the strong fragment: neither notation can carry them,
    /// so the caller has to fall back rather than print something wrong.
    #[test]
    fn declines_when_a_column_carries_a_height() {
        let n = Btbm::new();
        for src in ["(0)(1^(2))", "(0)(1^(2))(1)"] {
            let e = term(&n, src);
            assert_eq!(zero_y(&n, &e), None, "{src}");
            assert_eq!(one_y(&n, &e), None, "{src}");
        }
    }
}
