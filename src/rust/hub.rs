//! BTBMS → ωMN and ω-Y, exact below `(0)(1^(2,1))`.
//!
//! Ported from the reference `hub_d.py`. The chain is
//! `BTBMS → TBMS (ordinal-layer matrix) → semi-triangular → triangular ωMN`,
//! and ω-Y is read off the mountain. Heights are decoded through ordinal CNF
//! carrying ε-atoms, which is what lets the conversion reach the notation's
//! limit instead of stopping at `ω^ω²`.
//!
//! The reference reads its own index display; an expression here already
//! stores each entry's parent column in `value`, so nothing is parsed.

use std::cmp::Ordering;
use std::sync::LazyLock;

use super::notation::Btbm;
use super::types::{Column, Expr};

// ---------------------------------------------------------------------------
// Ordinals: CNF with ε-atoms
// ---------------------------------------------------------------------------

/// `(exponent, coefficient)` in strictly descending exponent order.
type Terms = Vec<(Ord, i64)>;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum Ord {
    /// A Cantor normal form; empty is zero.
    Cnf(Terms),
    /// An ε-number, kept as the TBMS expression that names it.
    Eps(TbmsExpr),
}

/// One column: a run of `(value, exponent)` segments.
type OrdCol = Vec<(i64, Ord)>;
type TbmsExpr = Vec<OrdCol>;

fn zero() -> Ord {
    Ord::Cnf(Vec::new())
}

static ORD_ZERO: LazyLock<Ord> = LazyLock::new(zero);
static ORD_ONE: LazyLock<Ord> = LazyLock::new(|| Ord::Cnf(vec![(zero(), 1)]));
static ORD_OMEGA: LazyLock<Ord> = LazyLock::new(|| Ord::Cnf(vec![(ORD_ONE.clone(), 1)]));

fn ord_terms(o: &Ord) -> Terms {
    match o {
        Ord::Eps(_) => vec![(o.clone(), 1)],
        Ord::Cnf(ts) => ts.clone(),
    }
}

fn ord_from_terms(terms: Terms) -> Ord {
    if terms.is_empty() {
        return zero();
    }
    if terms.len() == 1 && terms[0].1 == 1 && matches!(terms[0].0, Ord::Eps(_)) {
        return terms[0].0.clone();
    }
    Ord::Cnf(terms)
}

fn ord_is_zero(o: &Ord) -> bool {
    matches!(o, Ord::Cnf(ts) if ts.is_empty())
}

fn ord_from_int(n: i64) -> Ord {
    if n == 0 {
        zero()
    } else {
        Ord::Cnf(vec![(zero(), n)])
    }
}

/// `o = limit + finite`, with the finite part returned separately.
fn ord_split_lim_fin(o: &Ord) -> (Ord, i64) {
    match o {
        Ord::Eps(_) => (o.clone(), 0),
        Ord::Cnf(ts) => {
            if ts.is_empty() {
                return (zero(), 0);
            }
            let last = ts.len() - 1;
            if ts[last].0 == *ORD_ZERO {
                (ord_from_terms(ts[..last].to_vec()), ts[last].1)
            } else {
                (o.clone(), 0)
            }
        }
    }
}

fn ord_cmp(a: &Ord, b: &Ord) -> Ordering {
    if a == b {
        return Ordering::Equal;
    }
    match (a, b) {
        (Ord::Eps(_), Ord::Eps(_)) => tbms_cmp(&as_eps(a), &as_eps(b)),
        (Ord::Eps(_), _) => ord_cmp(b, a).reverse(),
        (_, Ord::Eps(_)) => {
            let Ord::Cnf(ts) = a else { unreachable!() };
            if ts.is_empty() {
                return Ordering::Less;
            }
            let c = ord_cmp(&ts[0].0, b);
            if c != Ordering::Equal {
                return c;
            }
            if ts.len() == 1 && ts[0].1 == 1 {
                Ordering::Equal
            } else {
                Ordering::Greater
            }
        }
        (Ord::Cnf(ta), Ord::Cnf(tb)) => {
            for ((ea, ca), (eb, cb)) in ta.iter().zip(tb) {
                let c = ord_cmp(ea, eb);
                if c != Ordering::Equal {
                    return c;
                }
                if ca != cb {
                    return ca.cmp(cb);
                }
            }
            ta.len().cmp(&tb.len())
        }
    }
}

fn as_eps(o: &Ord) -> TbmsExpr {
    match o {
        Ord::Eps(e) => e.clone(),
        _ => unreachable!("ε-atom expected"),
    }
}

fn ord_add(a: &Ord, b: &Ord) -> Ord {
    let right = ord_terms(b);
    if right.is_empty() {
        return a.clone();
    }
    let mut left = ord_terms(a);
    let (r0e, r0c) = right[0].clone();
    while let Some(last) = left.last() {
        if ord_cmp(&last.0, &r0e) == Ordering::Less {
            left.pop();
        } else {
            break;
        }
    }
    if let Some(last) = left.last() {
        if ord_cmp(&last.0, &r0e) == Ordering::Equal {
            let (le, lc) = left.pop().expect("last");
            left.push((le, lc + r0c));
            let mut rest = right[1..].to_vec();
            left.extend(rest.drain(..));
            return ord_from_terms(left);
        }
    }
    left.extend(right);
    ord_from_terms(left)
}

fn ord_pow_omega(e: &Ord) -> Ord {
    ord_from_terms(vec![(e.clone(), 1)])
}

/// The `c` with `a + c = b`; requires `a <= b`.
fn ord_tail_after(a: &Ord, b: &Ord) -> Option<Ord> {
    if ord_cmp(a, b) == Ordering::Greater {
        return None;
    }
    if a == b {
        return Some(zero());
    }
    let left = ord_terms(a);
    let right = ord_terms(b);
    let mut i = 0;
    while i < left.len()
        && i < right.len()
        && ord_cmp(&left[i].0, &right[i].0) == Ordering::Equal
        && left[i].1 == right[i].1
    {
        i += 1;
    }
    if i == left.len() || ord_cmp(&left[i].0, &right[i].0) == Ordering::Less {
        return Some(ord_from_terms(right[i..].to_vec()));
    }
    let mut out = vec![(right[i].0.clone(), right[i].1 - left[i].1)];
    out.extend(right[i + 1..].to_vec());
    Some(ord_from_terms(out))
}

/// The largest ε-atom anywhere inside `o`.
fn ord_max_epsilon(o: &Ord) -> Option<Ord> {
    match o {
        Ord::Eps(_) => Some(o.clone()),
        Ord::Cnf(ts) => {
            let mut res: Option<Ord> = None;
            for (e, _) in ts {
                if let Some(atom) = ord_max_epsilon(e) {
                    if res
                        .as_ref()
                        .is_none_or(|r| ord_cmp(&atom, r) == Ordering::Greater)
                    {
                        res = Some(atom);
                    }
                }
            }
            res
        }
    }
}

// ---------------------------------------------------------------------------
// TBMS columns and expressions
// ---------------------------------------------------------------------------

/// Merge runs of equal values, summing the ω-powers of their exponents.
fn norm_col(segs: &[(i64, Ord)]) -> Option<OrdCol> {
    let mut out: OrdCol = Vec::new();
    let mut i = 0;
    while i < segs.len() {
        let v = segs[i].0;
        if v < 0 {
            return None;
        }
        if v == 0 {
            i += 1;
            continue;
        }
        let mut h = zero();
        while i < segs.len() && segs[i].0 == v {
            h = ord_add(&h, &ord_pow_omega(&segs[i].1));
            i += 1;
        }
        for (e, coeff) in ord_terms(&h) {
            for _ in 0..coeff {
                out.push((v, e.clone()));
            }
        }
    }
    Some(out)
}

/// Running sums `v(0)+…+v(j)` of a column, memoised.
///
/// The sums are the column's rows as ordinals, and comparing two columns is
/// comparing these — which the conversions do tens of thousands of times per
/// term, over columns that do not change. Recomputing them is `omega^` plus
/// ordinal addition per row, so the same handful of columns would be rebuilt
/// from scratch on every comparison; the table is keyed by the column itself.
fn col_ends(c: &OrdCol) -> Vec<Ord> {
    ENDS.with(|memo| {
        let mut memo = memo.borrow_mut();
        if let Some(ends) = memo.get(c) {
            return ends.clone();
        }
        let ends = col_ends_fresh(c);
        if memo.len() >= 16_384 {
            memo.clear();
        }
        memo.insert(c.clone(), ends.clone());
        ends
    })
}

thread_local! {
    static ENDS: std::cell::RefCell<std::collections::HashMap<OrdCol, Vec<Ord>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

fn col_ends_fresh(c: &OrdCol) -> Vec<Ord> {
    let mut ends = Vec::with_capacity(c.len());
    let mut acc = zero();
    for (_, e) in c {
        acc = ord_add(&acc, &ord_pow_omega(e));
        ends.push(acc.clone());
    }
    ends
}

fn col_height(c: &OrdCol) -> Ord {
    col_ends(c).last().cloned().unwrap_or_else(zero)
}

fn col_val_at(c: &OrdCol, r: &Ord) -> i64 {
    for (idx, end) in col_ends(c).iter().enumerate() {
        if ord_cmp(end, r) == Ordering::Greater {
            return c[idx].0;
        }
    }
    0
}

/// `(value, exponent, segment start, segment end)` covering `r`.
fn col_seg_at(c: &OrdCol, r: &Ord) -> Option<(i64, Ord, Ord, Ord)> {
    let mut prev = zero();
    for (idx, end) in col_ends(c).iter().enumerate() {
        if ord_cmp(end, r) == Ordering::Greater {
            return Some((c[idx].0, c[idx].1.clone(), prev, end.clone()));
        }
        prev = end.clone();
    }
    None
}

/// Lexicographic comparison of the columns as functions `r ↦ value`.
fn col_cmp(a: &OrdCol, b: &OrdCol) -> Ordering {
    if a == b {
        return Ordering::Equal;
    }
    let ea = col_ends(a);
    let eb = col_ends(b);
    let (mut ia, mut ib) = (0, 0);
    while ia < a.len() && ib < b.len() {
        if a[ia].0 != b[ib].0 {
            return a[ia].0.cmp(&b[ib].0);
        }
        match ord_cmp(&ea[ia], &eb[ib]) {
            Ordering::Equal => {
                ia += 1;
                ib += 1;
            }
            Ordering::Less => ia += 1,
            Ordering::Greater => ib += 1,
        }
    }
    if ia < a.len() {
        Ordering::Greater
    } else if ib < b.len() {
        Ordering::Less
    } else {
        Ordering::Equal
    }
}

fn tbms_cmp(a: &TbmsExpr, b: &TbmsExpr) -> Ordering {
    for (x, y) in a.iter().zip(b) {
        let c = col_cmp(x, y);
        if c != Ordering::Equal {
            return c;
        }
    }
    a.len().cmp(&b.len())
}

fn seq_cmp(a: &[OrdCol], b: &[OrdCol]) -> Ordering {
    for (x, y) in a.iter().zip(b) {
        let c = col_cmp(x, y);
        if c != Ordering::Equal {
            return c;
        }
    }
    a.len().cmp(&b.len())
}

fn tbms_shift_first_row(expr: &[OrdCol], delta: i64) -> Option<TbmsExpr> {
    let mut out: TbmsExpr = Vec::with_capacity(expr.len());
    for col in expr {
        if col.is_empty() {
            if delta < 0 {
                return None;
            }
            out.push(vec![(delta, zero())]);
            continue;
        }
        let (v0, e0) = col[0].clone();
        let nv = v0 + delta;
        if nv < 0 {
            return None;
        }
        let rest: &[(i64, Ord)] = if e0 == *ORD_ZERO { &col[1..] } else { col };
        if nv == 0 {
            if !rest.is_empty() {
                return None;
            }
            out.push(Vec::new());
        } else {
            let mut segs = vec![(nv, zero())];
            segs.extend(rest.iter().cloned());
            out.push(norm_col(&segs)?);
        }
    }
    Some(out)
}

fn tbms_split_components(expr: &TbmsExpr) -> Option<Vec<TbmsExpr>> {
    if expr.is_empty() {
        return Some(Vec::new());
    }
    if !expr[0].is_empty() {
        return None;
    }
    let starts: Vec<usize> = expr
        .iter()
        .enumerate()
        .filter(|(_, c)| c.is_empty())
        .map(|(i, _)| i)
        .collect();
    let mut out = Vec::with_capacity(starts.len());
    for (n, a) in starts.iter().enumerate() {
        let b = starts.get(n + 1).copied().unwrap_or(expr.len());
        out.push(expr[*a..b].to_vec());
    }
    Some(out)
}

fn eps_col() -> OrdCol {
    vec![(1, zero()), (1, zero())]
}

fn one_col() -> OrdCol {
    vec![(1, zero())]
}

fn tbms_to_cnf(expr: &TbmsExpr) -> Option<Ord> {
    if expr.is_empty() {
        return Some(zero());
    }
    let mut res = zero();
    for blk in tbms_split_components(expr)? {
        let val = if blk.len() == 1 {
            ORD_ONE.clone()
        } else {
            let eps = eps_col();
            let boundary = (1..blk.len()).find(|&i| col_cmp(&blk[i], &eps) == Ordering::Less);
            match boundary {
                None => Ord::Eps(blk.clone()),
                Some(boundary) => {
                    if blk[boundary] != one_col() {
                        return None;
                    }
                    let prefix = if boundary == 1 {
                        zero()
                    } else {
                        Ord::Eps(blk[..boundary].to_vec())
                    };
                    let tail = tbms_to_cnf(&tbms_shift_first_row(&blk[boundary..], -1)?)?;
                    ord_pow_omega(&ord_add(&prefix, &tail))
                }
            }
        };
        res = ord_add(&res, &val);
    }
    Some(res)
}

fn cnf_to_tbms(o: &Ord) -> Option<TbmsExpr> {
    if let Ord::Eps(e) = o {
        return Some(e.clone());
    }
    let Ord::Cnf(ts) = o else { unreachable!() };
    let mut res: TbmsExpr = Vec::new();
    for (e, coeff) in ts {
        let atom = ord_max_epsilon(e);
        let prefix: TbmsExpr = match &atom {
            Some(atom) => as_eps(atom),
            None => vec![Vec::new()],
        };
        let tail = match &atom {
            None => e.clone(),
            Some(atom) => ord_tail_after(atom, e)?,
        };
        let mut blk = prefix;
        blk.extend(tbms_shift_first_row(&cnf_to_tbms(&tail)?, 1)?);
        for _ in 0..*coeff {
            res.extend(blk.iter().cloned());
        }
    }
    Some(res)
}

// ---------------------------------------------------------------------------
// BTBMS → TBMS
// ---------------------------------------------------------------------------

/// Renumber a height's parents so that they are local to the owning column.
fn unguard_bt(h: &Expr, owner: i64) -> Option<Expr> {
    if h.is_empty() {
        return Some(Vec::new());
    }

    fn down(x: &Expr, owner: i64) -> Option<Expr> {
        let mut out: Expr = Vec::with_capacity(x.len());
        for c in x {
            let mut nc = Vec::with_capacity(c.len());
            for e in c {
                if e.value <= owner {
                    return None;
                }
                nc.push(super::types::Entry {
                    value: e.value - owner - 1,
                    height: down(&e.height, owner)?,
                });
            }
            out.push(nc);
        }
        Some(out)
    }

    let mut out: Expr = Vec::with_capacity(h.len());
    for c in h {
        if c.len() == 1 && c[0].value == owner && c[0].height.is_empty() {
            out.push(Vec::new());
        } else if c.is_empty() {
            return None;
        } else {
            out.push(down(&vec![c.clone()], owner)?[0].clone());
        }
    }
    Some(out)
}

fn bt_to_tbms(bt: &Expr) -> Option<TbmsExpr> {
    let mut layers: Vec<Vec<i64>> = Vec::new();
    let mut ends: Vec<Vec<Ord>> = Vec::new();

    for (a, col) in bt.iter().enumerate() {
        let mut vals: Vec<i64> = Vec::new();
        let mut stops: Vec<Ord> = Vec::new();
        let mut start = zero();

        let append = |vals: &mut Vec<i64>, stops: &mut Vec<Ord>, val: i64, end: Ord| {
            if !stops.is_empty() && *vals.last().expect("value") == val {
                let last = stops.len() - 1;
                stops[last] = end;
            } else {
                vals.push(val);
                stops.push(end);
            }
        };

        for entry in col {
            let exp_tbms = bt_to_tbms(&unguard_bt(&entry.height, a as i64)?)?;
            let exp_ord = tbms_to_cnf(&exp_tbms)?;
            let end = ord_add(&start, &ord_pow_omega(&exp_ord));
            let p = entry.value;
            if p < 0 || p as usize >= layers.len() {
                return None;
            }
            let pd = &layers[p as usize];
            let pe = &ends[p as usize];
            let mut cursor = start.clone();
            for k in 0..pe.len() {
                if ord_cmp(&cursor, &end) != Ordering::Less {
                    break;
                }
                if ord_cmp(&pe[k], &cursor) != Ordering::Greater {
                    continue;
                }
                let stop = if ord_cmp(&pe[k], &end) == Ordering::Less {
                    pe[k].clone()
                } else {
                    end.clone()
                };
                append(&mut vals, &mut stops, pd[k] + 1, stop.clone());
                cursor = stop;
            }
            if ord_cmp(&cursor, &end) == Ordering::Less {
                append(&mut vals, &mut stops, 1, end.clone());
            }
            start = end;
        }
        layers.push(vals);
        ends.push(stops);
    }

    let mut out: TbmsExpr = Vec::with_capacity(layers.len());
    for (vs, es) in layers.iter().zip(&ends) {
        let mut prev = zero();
        let mut segs: OrdCol = Vec::new();
        for (v, end) in vs.iter().zip(es) {
            let tail = ord_tail_after(&prev, end)?;
            for (e, coeff) in ord_terms(&tail) {
                for _ in 0..coeff {
                    segs.push((*v, e.clone()));
                }
            }
            prev = end.clone();
        }
        out.push(segs);
    }
    Some(out)
}

/// Whether every height is guarded, which is the fragment the conversion
/// covers; a term outside it is shown in the ordinary BTBMS form instead.
pub fn sealed(bt: &Expr) -> bool {
    for (j, col) in bt.iter().enumerate() {
        for entry in col {
            let Some(h) = unguard_bt(&entry.height, j as i64) else {
                return false;
            };
            if !sealed(&h) {
                return false;
            }
        }
    }
    true
}

// ---------------------------------------------------------------------------
// Column helpers
// ---------------------------------------------------------------------------

/// The prefix of `c` below row `h`.
fn col_trunc(c: &OrdCol, h: &Ord) -> OrdCol {
    if ord_is_zero(h) || c.is_empty() {
        return Vec::new();
    }
    let ends = col_ends(c);
    let mut prev = zero();
    let mut segs: OrdCol = Vec::new();
    for ((v, e), end) in c.iter().zip(&ends) {
        if ord_cmp(&prev, h) != Ordering::Less {
            break;
        }
        if ord_cmp(end, h) != Ordering::Greater {
            segs.push((*v, e.clone()));
        } else {
            let tail = ord_tail_after(&prev, h).expect("prefix tail");
            for (te, coeff) in ord_terms(&tail) {
                for _ in 0..coeff {
                    segs.push((*v, te.clone()));
                }
            }
            break;
        }
        prev = end.clone();
    }
    norm_col(&segs).expect("truncated column")
}

/// The part of `c` at rows `>= h`, shifted down.
fn col_tail_from(c: &OrdCol, h: &Ord) -> OrdCol {
    if ord_is_zero(h) {
        return c.clone();
    }
    let ends = col_ends(c);
    let mut prev = zero();
    let mut segs: OrdCol = Vec::new();
    for ((v, _), end) in c.iter().zip(&ends) {
        if ord_cmp(end, h) != Ordering::Greater {
            prev = end.clone();
            continue;
        }
        let start = if ord_cmp(&prev, h) != Ordering::Less {
            prev.clone()
        } else {
            h.clone()
        };
        let tail = ord_tail_after(&start, end).expect("tail after");
        for (te, coeff) in ord_terms(&tail) {
            for _ in 0..coeff {
                segs.push((*v, te.clone()));
            }
        }
        prev = end.clone();
    }
    norm_col(&segs).expect("column tail")
}

/// `c(r) + 1` for `r < h`, leaving `r >= h` alone.
fn col_inc_prefix(c: &OrdCol, h: &Ord) -> Option<OrdCol> {
    if ord_is_zero(h) {
        return Some(c.clone());
    }
    let ends = col_ends(c);
    let mut prev = zero();
    let mut segs: OrdCol = Vec::new();
    for ((v, e), end) in c.iter().zip(&ends) {
        if ord_cmp(&prev, h) != Ordering::Less {
            segs.push((*v, e.clone()));
        } else if ord_cmp(end, h) != Ordering::Greater {
            segs.push((v + 1, e.clone()));
        } else {
            let t1 = ord_tail_after(&prev, h)?;
            for (te, coeff) in ord_terms(&t1) {
                for _ in 0..coeff {
                    segs.push((v + 1, te.clone()));
                }
            }
            let t2 = ord_tail_after(h, end)?;
            for (te, coeff) in ord_terms(&t2) {
                for _ in 0..coeff {
                    segs.push((*v, te.clone()));
                }
            }
        }
        prev = end.clone();
    }
    if ord_cmp(&prev, h) == Ordering::Less {
        let t = ord_tail_after(&prev, h)?;
        for (te, coeff) in ord_terms(&t) {
            for _ in 0..coeff {
                segs.push((1, te.clone()));
            }
        }
    }
    norm_col(&segs)
}

/// `c(r) - 1` for `r < h`; `stop` truncates first when given.
fn col_dec_prefix(c: &OrdCol, h: &Ord, stop: Option<&Ord>) -> Option<OrdCol> {
    let truncated;
    let c = match stop {
        Some(stop) => {
            truncated = col_trunc(c, stop);
            &truncated
        }
        None => c,
    };
    if ord_is_zero(h) || c.is_empty() {
        return Some(c.clone());
    }
    let ends = col_ends(c);
    let height = ends.last().cloned().unwrap_or_else(zero);
    let mut prev = zero();
    let mut segs: OrdCol = Vec::new();
    for ((v, e), end) in c.iter().zip(&ends) {
        if ord_cmp(&prev, h) != Ordering::Less {
            segs.push((*v, e.clone()));
        } else if ord_cmp(end, h) != Ordering::Greater {
            if *v < 1 {
                return None;
            }
            if *v > 1 {
                segs.push((v - 1, e.clone()));
            } else if ord_cmp(end, &height) == Ordering::Less {
                return None;
            }
        } else {
            if *v < 1 || v - 1 == 0 {
                return None;
            }
            let t1 = ord_tail_after(&prev, h)?;
            for (te, coeff) in ord_terms(&t1) {
                for _ in 0..coeff {
                    segs.push((v - 1, te.clone()));
                }
            }
            let t2 = ord_tail_after(h, end)?;
            for (te, coeff) in ord_terms(&t2) {
                for _ in 0..coeff {
                    segs.push((*v, te.clone()));
                }
            }
        }
        prev = end.clone();
    }
    norm_col(&segs)
}

/// Adds `delta` to every value on `[0, h)`.
fn col_shift_below(c: &OrdCol, h: &Ord, delta: i64) -> Option<OrdCol> {
    if delta == 0 || ord_is_zero(h) || c.is_empty() {
        return Some(c.clone());
    }
    let ends = col_ends(c);
    let mut prev = zero();
    let mut segs: OrdCol = Vec::new();
    for ((v, e), end) in c.iter().zip(&ends) {
        if ord_cmp(&prev, h) != Ordering::Less {
            segs.push((*v, e.clone()));
        } else if ord_cmp(end, h) != Ordering::Greater {
            let nv = v + delta;
            if nv <= 0 {
                return None;
            }
            segs.push((nv, e.clone()));
        } else {
            let nv = v + delta;
            if nv <= 0 {
                return None;
            }
            let t1 = ord_tail_after(&prev, h)?;
            for (te, coeff) in ord_terms(&t1) {
                for _ in 0..coeff {
                    segs.push((nv, te.clone()));
                }
            }
            let t2 = ord_tail_after(h, end)?;
            for (te, coeff) in ord_terms(&t2) {
                for _ in 0..coeff {
                    segs.push((*v, te.clone()));
                }
            }
        }
        prev = end.clone();
    }
    norm_col(&segs)
}

fn col_append_one(c: &OrdCol, exp: &Ord) -> OrdCol {
    let mut segs = c.clone();
    segs.push((1, exp.clone()));
    norm_col(&segs).expect("appended column")
}

fn col_val0(c: &OrdCol) -> i64 {
    c.first().map(|s| s.0).unwrap_or(0)
}

/// Number of leading finite rows.
fn col_fin_prefix_len(c: &OrdCol) -> usize {
    c.iter().take_while(|(_, e)| *e == *ORD_ZERO).count()
}

fn col_is_pure_finite(c: &OrdCol) -> bool {
    c.iter().all(|(_, e)| *e == *ORD_ZERO)
}

/// `(finite values, tail value, tail exponent)` when `c` ends in one infinite
/// segment and nothing else.
fn col_is_packet_tail(c: &OrdCol) -> Option<(Vec<i64>, i64, Ord)> {
    if c.is_empty() {
        return None;
    }
    let k = col_fin_prefix_len(c);
    if k == c.len() - 1 && c[k].1 != *ORD_ZERO {
        return Some((c[..k].iter().map(|s| s.0).collect(), c[k].0, c[k].1.clone()));
    }
    None
}

fn col_has_boundary(c: &OrdCol, h: &Ord) -> bool {
    if ord_is_zero(h) {
        return true;
    }
    for end in col_ends(c) {
        match ord_cmp(&end, h) {
            Ordering::Equal => return true,
            Ordering::Greater => return false,
            Ordering::Less => {}
        }
    }
    false
}

fn col_inc0(c: &OrdCol, count: i64) -> Option<OrdCol> {
    col_inc_prefix(c, &ord_from_int(count))
}

fn col_dec0(c: &OrdCol, count: i64, stop: Option<i64>) -> Option<OrdCol> {
    col_dec_prefix(
        c,
        &ord_from_int(count),
        stop.map(|s| ord_from_int(s)).as_ref(),
    )
}

fn col_shift0(c: &OrdCol, delta: i64) -> Option<OrdCol> {
    col_shift_below(c, &ORD_ONE, delta)
}

/// Replaces the infinite segment at `k1 - 1` by a single finite row.
fn col_trunc_and_unpack(c: &OrdCol, k1: usize) -> OrdCol {
    let k = k1 - 1;
    let mut segs = c[..k].to_vec();
    segs.push((c[k].0, zero()));
    segs.extend(c[k + 1..].iter().cloned());
    norm_col(&segs).expect("unpacked column")
}

fn tbms_parents(cols: &[OrdCol]) -> Option<Vec<Vec<i64>>> {
    PARENTS.with(|memo| {
        let mut memo = memo.borrow_mut();
        if let Some(hit) = memo.get(cols) {
            return hit.clone();
        }
        let fresh = tbms_parents_fresh(cols);
        if memo.len() >= 8 {
            memo.clear();
        }
        memo.insert(cols.to_vec(), fresh.clone());
        fresh
    })
}

thread_local! {
    static PARENTS: std::cell::RefCell<
        std::collections::HashMap<Vec<OrdCol>, Option<Vec<Vec<i64>>>>,
    > = std::cell::RefCell::new(std::collections::HashMap::new());
}

fn tbms_parents_fresh(cols: &[OrdCol]) -> Option<Vec<Vec<i64>>> {
    let ends_all: Vec<Vec<Ord>> = cols.iter().map(|c| col_ends(c)).collect();
    let mut parents: Vec<Vec<i64>> = Vec::with_capacity(cols.len());
    for (i, col) in cols.iter().enumerate() {
        let mut pi: Vec<i64> = Vec::with_capacity(col.len());
        for (j, (val, _)) in col.iter().enumerate() {
            let pos = if j == 0 {
                zero()
            } else {
                ends_all[i][j - 1].clone()
            };
            let mut p: i64 = if j == 0 { i as i64 - 1 } else { pi[j - 1] };
            while p >= 0 {
                let pc = &cols[p as usize];
                if pc.is_empty() {
                    if *val > 0 {
                        pi.push(p);
                        break;
                    }
                    p = -1;
                    break;
                }
                let ep = &ends_all[p as usize];
                let mut jp = 0;
                if j > 0 {
                    while jp < ep.len() && ord_cmp(&ep[jp], &pos) != Ordering::Greater {
                        jp += 1;
                    }
                }
                if jp >= pc.len() {
                    pi.push(p);
                    break;
                }
                if pc[jp].0 < *val {
                    pi.push(p);
                    break;
                }
                if j == 0 {
                    p -= 1;
                } else {
                    let mut vp = -1;
                    for k in 0..ep.len() {
                        if ord_cmp(&ep[k], &pos) != Ordering::Less {
                            vp = parents[p as usize][k];
                            break;
                        }
                    }
                    p = vp;
                }
            }
            if p < 0 {
                return None;
            }
        }
        parents.push(pi);
    }
    Some(parents)
}

fn parent_at_row(cols: &[OrdCol], parents: &[Vec<i64>], j: usize, r: &Ord) -> Option<i64> {
    for (idx, end) in col_ends(&cols[j]).iter().enumerate() {
        if ord_cmp(end, r) == Ordering::Greater {
            return Some(parents[j][idx]);
        }
    }
    None
}

/// Which rows of a column reach an anchor: `bits[r]` for row `r`, bit 0 always set.
#[derive(Clone)]
struct Mask(Vec<bool>);

impl Mask {
    fn new() -> Mask {
        Mask(vec![true])
    }

    fn set(&mut self, r: usize) {
        if self.0.len() <= r {
            self.0.resize(r + 1, false);
        }
        self.0[r] = true;
    }

    fn get(&self, r: usize) -> bool {
        self.0.get(r).copied().unwrap_or(false)
    }

    /// The largest set row, i.e. Python's `bit_length() - 1`.
    fn level(&self) -> usize {
        self.0.iter().rposition(|&b| b).unwrap_or(0)
    }
}

/// Bit `r` of entry `j` is set when row `r` of `j` reaches `start`.
fn anc_masks_0(
    cols: &[OrdCol],
    parents: &[Vec<i64>],
    start: usize,
    stop: usize,
    k: usize,
) -> Vec<Mask> {
    let mut masks: Vec<Mask> = Vec::with_capacity(stop.saturating_sub(start + 1));
    for j in start + 1..stop {
        let mut bits = Mask::new();
        for r in 1..=k {
            let p = parent_at_row(cols, parents, j, &ord_from_int(r as i64 - 1));
            let hit = match p {
                Some(p) if p == start as i64 => true,
                Some(p) if p > start as i64 => masks[(p - start as i64 - 1) as usize].get(r),
                _ => false,
            };
            if hit {
                bits.set(r);
            }
        }
        masks.push(bits);
    }
    masks
}

fn row_k_anc_is_0(
    cols: &[OrdCol],
    parents: &[Vec<i64>],
    idx: usize,
    k: usize,
    target: usize,
) -> bool {
    let rk = ord_from_int(k as i64);
    let mut p = Some(idx as i64);
    while let Some(cur) = p {
        if cur <= target as i64 {
            break;
        }
        p = parent_at_row(cols, parents, cur as usize, &rk);
    }
    p == Some(target as i64)
}

// ---------------------------------------------------------------------------
// Limit expansions: finite-above-limit and the limit itself
// ---------------------------------------------------------------------------

fn sort_cuts(set: Vec<Ord>) -> Vec<Ord> {
    let mut out: Vec<Ord> = Vec::new();
    for o in set {
        if !out.contains(&o) {
            out.push(o);
        }
    }
    out.sort_by(ord_cmp);
    out
}

/// Every distinct limit `>= omega` appearing as an end of a column.
fn collect_limit_bases(cols: &[OrdCol]) -> Vec<Ord> {
    let mut seen: Vec<Ord> = Vec::new();
    for c in cols {
        for end in col_ends(c) {
            let (lim, _) = ord_split_lim_fin(&end);
            if !ord_is_zero(&lim) && !seen.contains(&lim) {
                seen.push(lim);
            }
        }
    }
    seen.sort_by(ord_cmp);
    seen
}

/// Pointwise `a(r) - b(r)` on `[0, stop_h)`, trimmed to its support.
fn col_diff_vec(a: &OrdCol, b: &OrdCol, stop_h: &Ord) -> Option<(Ord, Vec<(Ord, Ord, i64)>)> {
    let mut cuts = vec![zero(), stop_h.clone()];
    for end in col_ends(a) {
        if ord_cmp(&end, stop_h) == Ordering::Less {
            cuts.push(end);
        }
    }
    for end in col_ends(b) {
        if ord_cmp(&end, stop_h) == Ordering::Less {
            cuts.push(end);
        }
    }
    let cuts = sort_cuts(cuts);

    let mut ivs: Vec<(Ord, Ord, i64)> = Vec::new();
    let mut h_sup = zero();
    for w in cuts.windows(2) {
        let (r0, r1) = (&w[0], &w[1]);
        let dv = col_val_at(a, r0) - col_val_at(b, r0);
        if dv < 0 {
            return None;
        }
        ivs.push((r0.clone(), r1.clone(), dv));
        if dv > 0 {
            h_sup = r1.clone();
        }
    }
    if ivs.is_empty() || ivs[0].2 <= 0 || ord_is_zero(&h_sup) {
        return None;
    }
    ivs.retain(|(_, r1, _)| ord_cmp(r1, &h_sup) != Ordering::Greater);
    Some((h_sup, ivs))
}

/// Adds `sign * D(r)` to the non-zero entries of `c` on `[0, h)`.
fn col_add_vec(c: &OrdCol, ivs: &[(Ord, Ord, i64)], h: &Ord, sign: i64) -> Option<OrdCol> {
    if c.is_empty() || ord_is_zero(h) || ivs.is_empty() {
        return Some(c.clone());
    }
    let mut cuts = vec![zero(), h.clone()];
    for (r0, r1, _) in ivs {
        cuts.push(r0.clone());
        cuts.push(r1.clone());
    }
    for end in col_ends(c) {
        if ord_cmp(&end, h) == Ordering::Less {
            cuts.push(end);
        }
    }
    let cuts = sort_cuts(cuts);

    let mut segs: OrdCol = Vec::new();
    let mut iv_i = 0;
    for w in cuts.windows(2) {
        let (r0, r1) = (&w[0], &w[1]);
        let v = col_val_at(c, r0);
        if v == 0 {
            continue;
        }
        while iv_i < ivs.len() && ord_cmp(&ivs[iv_i].1, r0) != Ordering::Greater {
            iv_i += 1;
        }
        let dv = if iv_i < ivs.len() && ord_cmp(&ivs[iv_i].0, r0) != Ordering::Greater {
            ivs[iv_i].2
        } else {
            0
        };
        let nv = v + sign * dv;
        if nv <= 0 {
            return None;
        }
        let tail = ord_tail_after(r0, r1)?;
        for (te, coeff) in ord_terms(&tail) {
            for _ in 0..coeff {
                segs.push((nv, te.clone()));
            }
        }
    }
    if ord_cmp(&col_height(c), h) == Ordering::Greater {
        segs.extend(col_tail_from(c, h));
    }
    norm_col(&segs)
}

/// Collapses repeated vector-shifted copies of `[y_head, ...]`.
fn try_collapse_repl(
    repl: &mut Vec<OrdCol>,
    y_head: &OrdCol,
    limit_h: &Ord,
    is_fin_stage: bool,
) -> Option<()> {
    let (lim_base, fin_m) = ord_split_lim_fin(limit_h);
    let mut changed = true;
    while changed {
        changed = false;
        let mut bi = 2;
        while bi < repl.len() {
            let cb = repl[bi].clone();
            if col_height(&cb) != *limit_h {
                bi += 1;
                continue;
            }
            let Some((h, ivs)) = col_diff_vec(&cb, y_head, limit_h) else {
                bi += 1;
                continue;
            };
            if ord_cmp(&h, limit_h) != Ordering::Less {
                bi += 1;
                continue;
            }
            let l = bi;
            if bi + l >= repl.len() {
                bi += 1;
                continue;
            }
            let mut expected: Vec<OrdCol> = Vec::with_capacity(l);
            let mut ok = true;
            for t in 0..l {
                match col_add_vec(&repl[t], &ivs, &h, 1) {
                    Some(c) => expected.push(c),
                    None => {
                        ok = false;
                        break;
                    }
                }
            }
            if !ok || repl[bi..bi + l] != expected[..] {
                bi += 1;
                continue;
            }
            let c_next = repl[bi + l].clone();
            let Some(cb_plus) = col_add_vec(&cb, &ivs, &h, 1) else {
                bi += 1;
                continue;
            };
            if col_trunc(&c_next, &h) != col_trunc(&cb_plus, &h) {
                bi += 1;
                continue;
            }
            let mut trigger = false;
            let hc = col_height(&c_next);
            if ord_cmp(&hc, limit_h) != Ordering::Greater {
                // (a) a row covered by an infinite segment of y_head
                let mut prev = zero();
                for ((vc, _), end) in c_next.iter().zip(col_ends(&c_next)) {
                    if ord_cmp(&end, &h) == Ordering::Greater {
                        let r = if ord_cmp(&prev, &h) != Ordering::Less {
                            prev.clone()
                        } else {
                            h.clone()
                        };
                        if let Some((vy, ey, _, _)) = col_seg_at(y_head, &r) {
                            if ey != *ORD_ZERO && *vc > vy {
                                trigger = true;
                                break;
                            }
                        }
                    }
                    prev = end;
                }
                // (b) the finite-stage top row
                if !trigger && is_fin_stage {
                    let r_chk = ord_add(&lim_base, &ord_from_int(fin_m - 1));
                    if hc == *limit_h && col_val_at(&c_next, &r_chk) > col_val_at(y_head, &r_chk) {
                        trigger = true;
                    }
                }
            }
            if !trigger {
                bi += 1;
                continue;
            }
            let mut stop_c = bi + l + 1;
            while stop_c < repl.len() && col_val0(&repl[stop_c]) > col_val0(&cb) {
                stop_c += 1;
            }
            let mut replacement: Vec<OrdCol> = Vec::with_capacity(stop_c - (bi + l));
            for t in bi + l..stop_c {
                replacement.push(col_add_vec(&repl[t], &ivs, &h, -1)?);
            }
            repl.splice(bi..stop_c, replacement).for_each(drop);
            changed = true;
            break;
        }
    }
    Some(())
}

/// Exact inverse of `try_collapse_repl`.
fn uncollapse_cols(
    cols: &mut Vec<OrdCol>,
    y_idx: usize,
    s: usize,
    stop: usize,
    limit_h: &Ord,
    is_fin_stage: bool,
) -> Option<(usize, Vec<Vec<i64>>)> {
    let mut stop = stop;
    let mut parents = tbms_parents(&cols[..stop])?;
    let y_head = cols[y_idx].clone();
    let (lim_base, fin_m) = ord_split_lim_fin(limit_h);
    let mut pos = s + 1;
    while pos < stop {
        let c = cols[pos].clone();
        if parents[pos][0] <= y_idx as i64 {
            pos += 1;
            continue;
        }
        let hc = col_height(&c);
        let mut trigger = false;
        let mut first_y_h: Option<Ord> = None;
        if ord_cmp(&hc, limit_h) != Ordering::Greater {
            let mut prev = zero();
            for (seg_idx, end) in col_ends(&c).iter().enumerate() {
                if parents[pos][seg_idx] == y_idx as i64 {
                    if first_y_h.is_none() {
                        first_y_h = Some(prev.clone());
                    }
                    if let Some((_, ey, _, _)) = col_seg_at(&y_head, &prev) {
                        if ey != *ORD_ZERO {
                            trigger = true;
                            break;
                        }
                    }
                }
                prev = end.clone();
            }
            if !trigger && is_fin_stage {
                let r_chk = ord_add(&lim_base, &ord_from_int(fin_m - 1));
                if hc == *limit_h
                    && parent_at_row(cols, &parents, pos, &r_chk) == Some(y_idx as i64)
                {
                    trigger = true;
                }
            }
        }
        let first_y_h = match first_y_h {
            Some(h) if trigger && !ord_is_zero(&h) => h,
            _ => {
                pos += 1;
                continue;
            }
        };
        let Some((h_sup, ivs)) = col_diff_vec(&c, &y_head, &first_y_h) else {
            pos += 1;
            continue;
        };
        let mut inserted: Vec<OrdCol> = Vec::with_capacity(pos - y_idx);
        for t in y_idx..pos {
            inserted.push(col_add_vec(&cols[t], &ivs, &h_sup, 1)?);
        }
        let mut tail: Vec<OrdCol> = Vec::with_capacity(stop - pos);
        for t in pos..stop {
            tail.push(col_add_vec(&cols[t], &ivs, &h_sup, 1)?);
        }
        inserted.extend(tail);
        let n_ins = inserted.len();
        cols.splice(pos..stop, inserted).for_each(drop);
        stop += n_ins;
        parents = tbms_parents(&cols[..stop])?;
        pos += n_ins + 1;
    }
    Some((stop, parents))
}

/// Shifts entries of `cols[start..end]` on `[0, h_cut)` whose ancestor is `anchor`.
#[allow(clippy::too_many_arguments)]
fn shift_span_cols(
    cols: &[OrdCol],
    parents: &[Vec<i64>],
    anchor: usize,
    x: &OrdCol,
    start: usize,
    end: usize,
    h_cut: &Ord,
    lim_base: &Ord,
    is_fin_stage: bool,
    sign: i64,
    keep_prefix_mode: bool,
) -> Option<Vec<OrdCol>> {
    let hx = col_height(x);
    let (x_lim, _) = ord_split_lim_fin(&hx);

    let mut cuts_set = vec![zero(), h_cut.clone(), lim_base.clone(), hx.clone()];
    let mut m_row = h_cut.clone();
    if is_fin_stage {
        let (_, fin_m1) = ord_split_lim_fin(h_cut);
        if fin_m1 >= 1 {
            cuts_set.push(ord_add(lim_base, &ord_from_int(fin_m1 - 1)));
        }
        m_row = ord_add(lim_base, &ord_from_int(fin_m1 - 1));
    } else if ord_is_zero(&hx) && *lim_base == *ORD_OMEGA {
        cuts_set.push(ORD_ONE.clone());
    }
    for t in start..end {
        for e in col_ends(&cols[t]) {
            if ord_cmp(&e, h_cut) == Ordering::Less {
                cuts_set.push(e);
            }
        }
    }
    for e in col_ends(x) {
        if ord_cmp(&e, h_cut) == Ordering::Less {
            cuts_set.push(e);
        }
    }
    let cuts: Vec<Ord> = sort_cuts(cuts_set)
        .into_iter()
        .filter(|c| ord_cmp(c, h_cut) != Ordering::Greater)
        .collect();

    let n_iv = cuts.len().saturating_sub(1);
    let mut sh_map: std::collections::HashMap<(usize, usize), bool> =
        std::collections::HashMap::new();

    let iv_below_lim = (0..n_iv).find(|&idx| cuts[idx + 1] == *lim_base);
    let iv_below_xlim = if ord_is_zero(&x_lim) {
        None
    } else {
        (0..n_iv).find(|&idx| cuts[idx + 1] == x_lim)
    };

    let mut out: Vec<OrdCol> = Vec::with_capacity(end - start);
    for t in start..end {
        let c = &cols[t];
        let hc = col_height(c);
        let reaches = if keep_prefix_mode {
            ord_cmp(&hc, h_cut) != Ordering::Less
        } else {
            ord_cmp(&hc, h_cut) == Ordering::Greater
        };
        let mut segs: OrdCol = Vec::new();
        for idx in 0..n_iv {
            let (r0, r1) = (&cuts[idx], &cuts[idx + 1]);
            let v = col_val_at(c, r0);
            if v == 0 {
                sh_map.insert((t, idx), false);
                continue;
            }
            let pr = parent_at_row(cols, parents, t, r0);
            let sh = match pr {
                Some(pr) if pr > anchor as i64 => {
                    *sh_map.get(&(pr as usize, idx)).unwrap_or(&false)
                }
                Some(pr) if pr == anchor as i64 => {
                    let seg_x = col_seg_at(x, r0);
                    let in_x_fin = seg_x.as_ref().is_some_and(|s| s.1 == *ORD_ZERO);
                    if is_fin_stage {
                        if ord_cmp(r0, lim_base) == Ordering::Less {
                            in_x_fin || reaches
                        } else {
                            let prev_ok = match iv_below_lim {
                                None => true,
                                Some(b) => *sh_map.get(&(t, b)).unwrap_or(&false),
                            };
                            if ord_cmp(r0, &m_row) == Ordering::Less {
                                prev_ok
                            } else {
                                prev_ok && reaches
                            }
                        }
                    } else if ord_cmp(r0, &x_lim) == Ordering::Less {
                        in_x_fin || reaches
                    } else if ord_cmp(r0, &hx) == Ordering::Less {
                        match iv_below_xlim {
                            None => true,
                            Some(b) => *sh_map.get(&(t, b)).unwrap_or(&false),
                        }
                    } else if ord_is_zero(&hx)
                        && *lim_base == *ORD_OMEGA
                        && *r0 == *ORD_ZERO
                        && *r1 == *ORD_ONE
                    {
                        true
                    } else {
                        reaches
                    }
                }
                _ => false,
            };
            sh_map.insert((t, idx), sh);
            let nv = v + if sh { sign } else { 0 };
            if nv <= 0 {
                return None;
            }
            let tail = ord_tail_after(r0, r1)?;
            for (te, coeff) in ord_terms(&tail) {
                for _ in 0..coeff {
                    segs.push((nv, te.clone()));
                }
            }
        }
        if ord_cmp(&hc, h_cut) == Ordering::Greater {
            segs.extend(col_tail_from(c, h_cut));
        }
        out.push(norm_col(&segs)?);
    }
    Some(out)
}

fn qual_fin(c: &OrdCol, thresh: &OrdCol, r_m: &Ord) -> bool {
    if col_cmp(c, thresh) == Ordering::Less {
        return false;
    }
    !matches!(col_seg_at(c, r_m), Some((_, e, _, _)) if e != *ORD_ZERO)
}

fn expand_fin_above(matrix: &[OrdCol], lim_base: &Ord) -> Option<TbmsExpr> {
    let mut cols = matrix.to_vec();
    let mut j = 0;
    while j < cols.len() {
        let x = cols[j].clone();
        let hx = col_height(&x);
        let (x_lim, x_fin) = ord_split_lim_fin(&hx);
        if ord_cmp(&x_lim, lim_base) == Ordering::Greater {
            j += 1;
            continue;
        }
        let m = if x_lim == *lim_base { x_fin } else { 0 };
        let h_y = ord_add(lim_base, &ord_from_int(m + 1));
        let y_u = col_inc_prefix(&x, &h_y)?;
        let thresh_u = col_append_one(&y_u, &ORD_ZERO);
        let r_m = ord_add(lim_base, &ord_from_int(m));

        if j + 1 < cols.len() && qual_fin(&cols[j + 1], &thresh_u, &r_m) {
            let mut end = j + 2;
            while end < cols.len() && qual_fin(&cols[end], &thresh_u, &r_m) {
                end += 1;
            }
            let parents = tbms_parents(&cols[..end])?;
            let shifted = shift_span_cols(
                &cols,
                &parents,
                j,
                &x,
                j + 1,
                end,
                &h_y,
                lim_base,
                true,
                1,
                false,
            )?;
            let mut repl = vec![y_u.clone()];
            repl.extend(shifted);
            try_collapse_repl(&mut repl, &y_u, &h_y, true)?;
            let mut lhs = repl.clone();
            lhs.push(vec![(col_val0(&y_u) + 1, zero())]);
            if seq_cmp(&lhs, &cols[end..]) == Ordering::Greater {
                cols.splice(j + 1..end, repl).for_each(drop);
            } else {
                cols.drain(j + 1..end);
            }
        }
        j += 1;
    }
    Some(cols)
}

fn undo_expand_fin_above(matrix: &[OrdCol], lim_base: &Ord) -> Option<TbmsExpr> {
    let mut cols = matrix.to_vec();
    let mut j = cols.len() as i64 - 1;
    while j >= 0 {
        let ju = j as usize;
        let x = cols[ju].clone();
        let hx = col_height(&x);
        let (x_lim, x_fin) = ord_split_lim_fin(&hx);
        if ord_cmp(&x_lim, lim_base) == Ordering::Greater {
            j -= 1;
            continue;
        }
        let m = if x_lim == *lim_base { x_fin } else { 0 };
        let h_y = ord_add(lim_base, &ord_from_int(m + 1));
        let y_u = col_inc_prefix(&x, &h_y)?;
        let z_u = col_append_one(&col_inc_prefix(&y_u, &h_y)?, &ORD_ZERO);
        let y_idx = ju + 1;
        if y_idx >= cols.len() || cols[y_idx] != y_u {
            j -= 1;
            continue;
        }
        let s = y_idx + 1;
        if s >= cols.len() || col_cmp(&cols[s], &z_u) == Ordering::Less {
            j -= 1;
            continue;
        }
        let mut stop = s + 1;
        while stop < cols.len() && col_cmp(&cols[stop], &z_u) != Ordering::Less {
            stop += 1;
        }
        let (stop, parents) = uncollapse_cols(&mut cols, y_idx, s, stop, &h_y, true)?;
        let repl = shift_span_cols(
            &cols, &parents, y_idx, &x, s, stop, &h_y, lim_base, true, -1, false,
        )?;
        let z0 = vec![(col_val0(&y_u) + 1, zero())];
        let keep = stop < cols.len() && col_cmp(&cols[stop], &z0) != Ordering::Less;
        if keep {
            cols.splice(y_idx..y_idx, repl).for_each(drop);
        } else {
            cols.splice(y_idx..stop, repl).for_each(drop);
        }
        j -= 1;
    }
    Some(cols)
}

fn is_unbroken_above(c: &OrdCol, lim: &Ord) -> bool {
    ord_cmp(&col_height(c), lim) == Ordering::Greater && !col_has_boundary(c, lim)
}

fn expand_lim(matrix: &[OrdCol], lim: &Ord) -> Option<TbmsExpr> {
    let mut cols = matrix.to_vec();
    let mut j = 0;
    while j < cols.len() {
        let x = cols[j].clone();
        if ord_cmp(&col_height(&x), lim) != Ordering::Less {
            j += 1;
            continue;
        }
        let x_lim = col_inc_prefix(&x, lim)?;
        let thresh = col_append_one(&x_lim, &ORD_ZERO);
        if j + 1 >= cols.len() {
            j += 1;
            continue;
        }
        // A higher power that crosses `lim` without a boundary there.
        if is_unbroken_above(&cols[j + 1], lim) {
            let mut s_idx = j + 1;
            while s_idx < cols.len()
                && is_unbroken_above(&cols[s_idx], lim)
                && col_cmp(&cols[s_idx], &x_lim) != Ordering::Less
            {
                s_idx += 1;
            }
            if s_idx < cols.len()
                && cols[s_idx] != x_lim
                && col_cmp(&cols[s_idx], &x_lim) == Ordering::Greater
            {
                let c_fin = cols[s_idx].clone();
                let hc_fin = col_height(&c_fin);
                if hc_fin == *lim {
                    let s = s_idx + 1;
                    if s < cols.len() && col_cmp(&cols[s], &thresh) != Ordering::Less {
                        let mut end = s + 1;
                        while end < cols.len() && col_cmp(&cols[end], &thresh) != Ordering::Less {
                            end += 1;
                        }
                        let parents = tbms_parents(&cols[..end])?;
                        let shifted = shift_span_cols(
                            &cols,
                            &parents,
                            j,
                            &x,
                            j + 1,
                            end,
                            lim,
                            lim,
                            false,
                            1,
                            true,
                        )?;
                        let mut repl = vec![x_lim.clone()];
                        repl.extend(shifted);
                        let mut lhs = repl.clone();
                        lhs.push(vec![(col_val0(&x_lim) + 1, zero())]);
                        if seq_cmp(&lhs, &cols[end..]) == Ordering::Greater {
                            cols.splice(s..end, repl).for_each(drop);
                        } else {
                            cols.drain(s..end);
                        }
                    }
                } else if ord_cmp(&hc_fin, lim) == Ordering::Greater
                    && col_cmp(&c_fin, &thresh) != Ordering::Less
                    && col_has_boundary(&c_fin, lim)
                {
                    let mut end = s_idx + 1;
                    while end < cols.len() && col_cmp(&cols[end], &thresh) != Ordering::Less {
                        end += 1;
                    }
                    let parents = tbms_parents(&cols[..end])?;
                    let head_col = col_trunc(&c_fin, lim);
                    let shifted = shift_span_cols(
                        &cols,
                        &parents,
                        j,
                        &x,
                        j + 1,
                        end,
                        lim,
                        lim,
                        false,
                        1,
                        true,
                    )?;
                    let mut repl = vec![x_lim.clone()];
                    repl.extend(shifted);
                    let mut lhs = repl.clone();
                    lhs.push(vec![(col_val0(&x_lim) + 1, zero())]);
                    if head_col == x_lim {
                        if seq_cmp(&lhs, &cols[end..]) == Ordering::Greater {
                            cols.splice(s_idx..end, repl).for_each(drop);
                        } else {
                            cols.drain(s_idx..end);
                        }
                    } else if seq_cmp(&lhs, &cols[end..]) == Ordering::Greater {
                        let mut newcols = vec![head_col];
                        newcols.extend(repl);
                        cols.splice(s_idx..end, newcols).for_each(drop);
                    } else {
                        cols.splice(s_idx..end, vec![head_col]).for_each(drop);
                    }
                }
            }
            j += 1;
            continue;
        }
        if col_cmp(&cols[j + 1], &thresh) != Ordering::Less {
            let mut end = j + 2;
            while end < cols.len() && col_cmp(&cols[end], &thresh) != Ordering::Less {
                end += 1;
            }
            let parents = tbms_parents(&cols[..end])?;
            let shifted = shift_span_cols(
                &cols,
                &parents,
                j,
                &x,
                j + 1,
                end,
                lim,
                lim,
                false,
                1,
                false,
            )?;
            let mut repl = vec![x_lim.clone()];
            repl.extend(shifted);
            try_collapse_repl(&mut repl, &x_lim, lim, false)?;
            let mut lhs = repl.clone();
            lhs.push(vec![(col_val0(&x_lim) + 1, zero())]);
            if seq_cmp(&lhs, &cols[end..]) == Ordering::Greater {
                cols.splice(j + 1..end, repl).for_each(drop);
            } else {
                cols.drain(j + 1..end);
            }
        }
        j += 1;
    }
    Some(cols)
}

fn undo_expand_lim(matrix: &[OrdCol], lim: &Ord) -> Option<TbmsExpr> {
    let mut cols = matrix.to_vec();
    let mut j = cols.len() as i64 - 1;
    while j >= 0 {
        let ju = j as usize;
        let x = cols[ju].clone();
        if ord_cmp(&col_height(&x), lim) != Ordering::Less {
            j -= 1;
            continue;
        }
        let x_lim = col_inc_prefix(&x, lim)?;
        let z_lim = col_append_one(&col_inc_prefix(&x_lim, lim)?, &ORD_ZERO);
        if ju + 1 >= cols.len() {
            j -= 1;
            continue;
        }
        if is_unbroken_above(&cols[ju + 1], lim) {
            let mut s_unb = ju + 1;
            while s_unb < cols.len()
                && is_unbroken_above(&cols[s_unb], lim)
                && col_cmp(&cols[s_unb], &x_lim) != Ordering::Less
            {
                s_unb += 1;
            }
            // (pre_end, y_idx, replace_start, expected head)
            let mut cands: Vec<(usize, usize, usize, Option<OrdCol>)> = Vec::new();
            if s_unb < cols.len() && cols[s_unb] == x_lim {
                cands.push((s_unb, s_unb, s_unb, Some(x_lim.clone())));
            } else if s_unb + 1 < cols.len()
                && col_height(&cols[s_unb]) == *lim
                && col_cmp(&cols[s_unb], &x_lim) == Ordering::Greater
                && cols[s_unb + 1] == x_lim
            {
                cands.push((s_unb, s_unb + 1, s_unb, Some(cols[s_unb].clone())));
                cands.push((s_unb + 1, s_unb + 1, s_unb + 1, None));
            }
            for (pre_end, y_idx, replace_start, head_expected) in cands {
                let m_pre = pre_end - (ju + 1);
                if y_idx + 1 + m_pre >= cols.len() {
                    continue;
                }
                let p_pre = tbms_parents(&cols[..pre_end])?;
                let exp_pre = shift_span_cols(
                    &cols,
                    &p_pre,
                    ju,
                    &x,
                    ju + 1,
                    pre_end,
                    lim,
                    lim,
                    false,
                    1,
                    true,
                )?;
                if cols[y_idx + 1..y_idx + 1 + m_pre] != exp_pre[..] {
                    continue;
                }
                let s = y_idx + 1 + m_pre;
                if col_cmp(&cols[s], &z_lim) == Ordering::Less {
                    continue;
                }
                let mut stop = s + 1;
                while stop < cols.len() && col_cmp(&cols[stop], &z_lim) != Ordering::Less {
                    stop += 1;
                }
                let parents = tbms_parents(&cols[..stop])?;
                let repl_all = shift_span_cols(
                    &cols,
                    &parents,
                    y_idx,
                    &x,
                    y_idx + 1,
                    stop,
                    lim,
                    lim,
                    false,
                    -1,
                    true,
                )?;
                let repl: Vec<OrdCol> = repl_all[m_pre..].to_vec();
                if repl.is_empty() {
                    continue;
                }
                if let Some(expected) = &head_expected {
                    if ord_cmp(&col_height(&repl[0]), lim) != Ordering::Greater
                        || !col_has_boundary(&repl[0], lim)
                        || col_trunc(&repl[0], lim) != *expected
                    {
                        continue;
                    }
                }
                let z0 = vec![(col_val0(&x_lim) + 1, zero())];
                let keep = stop < cols.len() && col_cmp(&cols[stop], &z0) != Ordering::Less;
                if keep {
                    cols.splice(replace_start..y_idx, repl).for_each(drop);
                } else {
                    cols.splice(replace_start..stop, repl).for_each(drop);
                }
                break;
            }
            j -= 1;
            continue;
        }

        let y_idx = ju + 1;
        if cols[y_idx] != x_lim {
            j -= 1;
            continue;
        }
        let s = y_idx + 1;
        if s >= cols.len() || col_cmp(&cols[s], &z_lim) == Ordering::Less {
            j -= 1;
            continue;
        }
        let mut stop = s + 1;
        while stop < cols.len() && col_cmp(&cols[stop], &z_lim) != Ordering::Less {
            stop += 1;
        }
        let (stop, parents) = uncollapse_cols(&mut cols, y_idx, s, stop, lim, false)?;
        let repl = shift_span_cols(
            &cols, &parents, y_idx, &x, s, stop, lim, lim, false, -1, false,
        )?;
        let z0 = vec![(col_val0(&x_lim) + 1, zero())];
        let keep = stop < cols.len() && col_cmp(&cols[stop], &z0) != Ordering::Less;
        if keep {
            cols.splice(y_idx..y_idx, repl).for_each(drop);
        } else {
            cols.splice(y_idx..stop, repl).for_each(drop);
        }
        j -= 1;
    }
    Some(cols)
}

// ---------------------------------------------------------------------------
// Stage 3: semi-triangular form with packet tails
// ---------------------------------------------------------------------------

fn is_x_packet(c: &OrdCol, x: &OrdCol) -> bool {
    match col_is_packet_tail(c) {
        Some((fin, tail, _)) => tail == 1 && fin == x.iter().map(|s| s.0 + 1).collect::<Vec<_>>(),
        None => false,
    }
}

fn make_x_pkt(x: &OrdCol, e: &Ord) -> OrdCol {
    let mut segs: OrdCol = x.iter().map(|s| (s.0 + 1, zero())).collect();
    segs.push((1, e.clone()));
    segs
}

fn expand_at(
    cols: &[OrdCol],
    j: usize,
    k1: usize,
    y: &OrdCol,
    end: usize,
) -> Option<(Vec<OrdCol>, bool)> {
    let parents = tbms_parents(&cols[..end])?;
    let masks = anc_masks_0(cols, &parents, j, end, k1);
    let mut replacement = vec![y.clone()];
    for t in j + 1..end {
        let mut level = masks[t - j - 1].level();
        if t == end - 1 && col_is_pure_finite(&cols[t]) && cols[t].len() <= level {
            let direct = if level > 0 {
                parent_at_row(cols, &parents, t, &ord_from_int(level as i64 - 1))
            } else {
                Some(t as i64 - 1)
            };
            if direct == Some(j as i64) {
                level -= 1;
            }
        }
        replacement.push(col_inc0(&cols[t], level as i64)?);
    }
    let mut lhs = replacement.clone();
    lhs.push(vec![(col_val0(y) + 1, zero())]);
    let keep = seq_cmp(&lhs, &cols[end..]) == Ordering::Greater;
    Some((replacement, keep))
}

/// Reverses one `expand_at` step.
fn undo_tail(
    cols: &[OrdCol],
    j: usize,
    k: usize,
    y_idx: usize,
    s: usize,
    stop: usize,
) -> Option<(Vec<OrdCol>, usize, bool)> {
    let z = col_inc0(&col_inc0(&cols[j], k as i64 + 1)?, k as i64 + 2)?;
    let parents = tbms_parents(&cols[..stop])?;
    let masks = anc_masks_0(cols, &parents, y_idx, stop, k + 1);
    let mut replacement: Vec<OrdCol> = Vec::new();
    let mut last_pos = s;
    let mut last_c = cols[s].clone();
    let mut last_level = 0;
    let mut last_stopped = false;
    for pos in s..stop {
        let c = &cols[pos];
        let level = masks[pos - y_idx - 1].level();
        let p_at_lvl = parent_at_row(cols, &parents, pos, &ord_from_int(level as i64));
        let stopped = level <= k && p_at_lvl == Some(j as i64);
        replacement.push(col_dec0(
            c,
            level as i64,
            if stopped {
                Some(level as i64 + 1)
            } else {
                None
            },
        )?);
        last_pos = pos;
        last_c = c.clone();
        last_level = level;
        last_stopped = stopped;
        if stopped {
            break;
        }
    }
    let end = last_pos + 1;
    let mut keep =
        end < cols.len() && col_cmp(&cols[end], &vec![(col_val0(&z), zero())]) != Ordering::Less;
    if col_is_pure_finite(&last_c) && last_c.len() <= last_level {
        let direct = if last_level > 0 {
            parent_at_row(
                cols,
                &parents,
                last_pos,
                &ord_from_int(last_level as i64 - 1),
            )
        } else {
            Some(last_pos as i64 - 1)
        };
        keep |= direct == Some(y_idx as i64);
    }
    keep |= last_stopped && (!col_is_pure_finite(&last_c) || last_c.len() > last_level + 1);
    Some((replacement, end, keep))
}

fn is_in_active_w_span(cols: &[OrdCol], j: usize) -> Option<bool> {
    if j + 1 >= cols.len() {
        return Some(false);
    }
    let mut p_all: Option<Vec<Vec<i64>>> = None;
    for jw in (0..j).rev() {
        let cw = &cols[jw];
        let Some((fin, tail, _)) = col_is_packet_tail(cw) else {
            continue;
        };
        if tail != 1 || fin.is_empty() {
            continue;
        }
        let z_w = vec![
            (col_val_at(cw, &ORD_ZERO) + 2, zero()),
            (col_val_at(cw, &ORD_ONE) + 1, zero()),
        ];
        if jw + 2 >= cols.len() || col_cmp(&cols[jw + 2], &z_w) == Ordering::Less {
            continue;
        }
        if !(jw + 2..=j).all(|t| col_cmp(&cols[t], &z_w) != Ordering::Less) {
            continue;
        }
        if p_all.is_none() {
            p_all = Some(tbms_parents(&cols[..j + 2])?);
        }
        let parents = p_all.as_ref().expect("parents");
        let wp = parents[jw][fin.len()] as usize;
        let c_wp = &cols[wp];
        let k_wp = c_wp.len();
        let head_wp = col_inc0(&col_inc0(c_wp, k_wp as i64 + 1)?, 1)?;
        if cols[jw + 1] == head_wp {
            let c_y = &cols[j + 1];
            if col_fin_prefix_len(c_y) > k_wp + 1 && row_k_anc_is_0(cols, parents, j + 1, k_wp, wp)
            {
                return Some(true);
            }
        }
    }
    Some(false)
}

fn direct_wtail_exp(
    cols: &[OrdCol],
    parents: &[Vec<i64>],
    idx: usize,
    k: usize,
    j: usize,
    x: &OrdCol,
    x_w: &OrdCol,
) -> Option<Ord> {
    let (fin, _, exp) = col_is_packet_tail(&cols[idx])?;
    if fin.len() == k
        && col_cmp(&cols[idx], x_w) == Ordering::Greater
        && !is_x_packet(&cols[idx], x)
        && row_k_anc_is_0(cols, parents, idx, k, j)
    {
        Some(exp)
    } else {
        None
    }
}

fn is_w_plus(cols: &[OrdCol], parents: &[Vec<i64>], idx: usize, k: usize, j: usize) -> bool {
    let c = &cols[idx];
    c.len() > k + 1
        && col_fin_prefix_len(c) == k
        && c[k].1 != *ORD_ZERO
        && row_k_anc_is_0(cols, parents, idx, k, j)
}

#[allow(clippy::too_many_arguments)]
fn fold_w_runs(
    cols: &[OrdCol],
    sub_start: usize,
    sub_stop: usize,
    ctx_stop: usize,
    x: &OrdCol,
    x_w: &OrdCol,
    k: usize,
    k1: usize,
    j: usize,
    parents: &[Vec<i64>],
) -> (Vec<OrdCol>, bool) {
    let mut out_s: Vec<OrdCol> = Vec::new();
    let mut changed = false;
    let xw_bound = vec![(col_val0(x_w) + 1, zero())];
    let mut i = sub_start;
    while i < sub_stop {
        if let Some(de) = direct_wtail_exp(cols, parents, i, k, j, x, x_w) {
            changed = true;
            let mut last_e = de;
            while i < sub_stop {
                let Some(de2) = direct_wtail_exp(cols, parents, i, k, j, x, x_w) else {
                    break;
                };
                last_e = de2;
                out_s.push(col_trunc_and_unpack(&cols[i], k1));
                i += 1;
            }
            let pkt_e = make_x_pkt(x, &last_e);
            if i >= ctx_stop || col_cmp(&cols[i], x_w) == Ordering::Less {
                out_s.push(pkt_e);
            } else if is_x_packet(&cols[i], x)
                && (i + 1 >= ctx_stop || col_cmp(&cols[i + 1], &xw_bound) == Ordering::Less)
            {
                out_s.push(pkt_e);
            }
        } else if is_w_plus(cols, parents, i, k, j) {
            changed = true;
            out_s.push(col_trunc_and_unpack(&cols[i], k1));
            i += 1;
        } else {
            out_s.push(cols[i].clone());
            i += 1;
        }
    }
    (out_s, changed)
}

fn ord_to_tri_stage3(matrix: &[OrdCol], payload_mode: bool) -> Option<TbmsExpr> {
    let mut cols = matrix.to_vec();
    let mut j = 0;
    while j < cols.len() {
        let x = cols[j].clone();
        if let Some((fin_x, tail, _)) = col_is_packet_tail(&x) {
            if tail == 1 {
                if !fin_x.is_empty() {
                    let v0_x = col_val_at(&x, &ORD_ZERO);
                    let v1_x = col_val_at(&x, &ORD_ONE);
                    let thresh_w = vec![(v0_x + 1, zero()), (v1_x + 1, zero())];
                    if j + 1 < cols.len() && col_cmp(&cols[j + 1], &thresh_w) != Ordering::Less {
                        let mut end = j + 2;
                        while end < cols.len() && col_cmp(&cols[end], &thresh_w) != Ordering::Less {
                            end += 1;
                        }
                        let p_cur = tbms_parents(&cols[..j + 1])?;
                        let wp = p_cur[j][fin_x.len()] as usize;
                        let c_wp = cols[wp].clone();
                        let head_wp = col_inc0(&col_inc0(&c_wp, c_wp.len() as i64 + 1)?, 1)?;
                        let mut repl = vec![head_wp.clone()];
                        for t in j + 1..end {
                            repl.push(col_inc0(&cols[t], 1)?);
                        }
                        let mut lhs = repl.clone();
                        lhs.push(vec![(col_val0(&head_wp) + 1, zero())]);
                        if seq_cmp(&lhs, &cols[end..]) == Ordering::Greater {
                            cols.splice(j + 1..end, repl).for_each(drop);
                        } else {
                            cols.drain(j + 1..end);
                        }
                    }
                }
                j += 1;
                continue;
            }
        }
        if !col_is_pure_finite(&x) {
            return None;
        }
        let k = x.len();
        let k1 = k + 1;
        let y = col_inc0(&x, k1 as i64)?;
        let head = col_inc0(&y, 1)?;
        let mut x_w: OrdCol = x.iter().map(|s| (s.0 + 1, zero())).collect();
        x_w.push((1, ORD_ONE.clone()));
        let mut threshold = y.clone();
        threshold.push((1, zero()));

        if payload_mode && j == 0 {
            let s = j + 1;
            if s < cols.len() && col_cmp(&cols[s], &threshold) != Ordering::Less {
                let mut end = s + 1;
                while end < cols.len() && col_cmp(&cols[end], &threshold) != Ordering::Less {
                    end += 1;
                }
                let (repl, keep) = expand_at(&cols, j, k1, &y, end)?;
                if keep {
                    cols.splice(s..end, repl).for_each(drop);
                } else {
                    cols.drain(s..end);
                }
            }
            j += 1;
            continue;
        }

        // A higher-exponent packet right after an empty column.
        if k == 0 && j + 1 < cols.len() {
            if let Some((fin1, tail1, exp1)) = col_is_packet_tail(&cols[j + 1]) {
                if fin1.is_empty() && tail1 == 1 && ord_cmp(&exp1, &ORD_ONE) == Ordering::Greater {
                    let mut end = j + 2;
                    while end < cols.len() && col_cmp(&cols[end], &threshold) != Ordering::Less {
                        end += 1;
                    }
                    let (repl, keep) = expand_at(&cols, j, k1, &y, end)?;
                    let newcols = if keep {
                        let mut v = vec![x_w.clone(), head.clone()];
                        v.extend(repl);
                        v
                    } else {
                        vec![x_w.clone(), head.clone()]
                    };
                    cols.splice(j + 1..end, newcols).for_each(drop);
                    j += 1;
                    continue;
                }
            }
        }

        if j + 1 >= cols.len() || (cols[j + 1] != x_w && !(k >= 1 && is_x_packet(&cols[j + 1], &x)))
        {
            let s = j + 1;
            if s < cols.len() && col_cmp(&cols[s], &threshold) != Ordering::Less {
                let mut end = s + 1;
                while end < cols.len() && col_cmp(&cols[end], &threshold) != Ordering::Less {
                    end += 1;
                }
                let (repl, keep) = expand_at(&cols, j, k1, &y, end)?;
                if keep {
                    cols.splice(s..end, repl).for_each(drop);
                } else {
                    cols.drain(s..end);
                }
            }
            j += 1;
            continue;
        }

        if k == 0 {
            let s;
            let mut overtall = false;
            if j + 2 < cols.len() && cols[j + 2] == head {
                s = j + 3;
            } else if j + 2 < cols.len()
                && (!col_is_pure_finite(&cols[j + 2]) || cols[j + 2].len() > 1)
                && col_val0(&cols[j + 2]) == 2
            {
                s = j + 2;
                overtall = true;
            } else {
                let mut m = 0;
                while j + 1 + m < cols.len() && cols[j + 1 + m] == x_w {
                    m += 1;
                }
                s = j + 1 + m;
            }
            if s < cols.len() && (overtall || col_cmp(&cols[s], &threshold) != Ordering::Less) {
                let mut end = s + 1;
                while end < cols.len() && col_cmp(&cols[end], &threshold) != Ordering::Less {
                    end += 1;
                }
                let (repl, keep) = expand_at(&cols, j, k1, &y, end)?;
                if overtall {
                    let newcols = if keep {
                        let mut v = vec![head.clone()];
                        v.extend(repl);
                        v
                    } else {
                        vec![head.clone()]
                    };
                    cols.splice(s..end, newcols).for_each(drop);
                } else if keep {
                    cols.splice(s..end, repl).for_each(drop);
                } else {
                    cols.drain(s..end);
                }
            }
            j += 1;
            continue;
        }

        // k >= 1 with a packet head `Packet(x; e)`.
        let mut end_w = j + 1;
        while end_w < cols.len() && col_cmp(&cols[end_w], &x_w) != Ordering::Less {
            end_w += 1;
        }
        if end_w == j + 2 {
            let mut end = end_w;
            while end < cols.len() && col_cmp(&cols[end], &threshold) != Ordering::Less {
                end += 1;
            }
            if end > end_w {
                let (repl, keep) = expand_at(&cols, j, k1, &y, end)?;
                if keep {
                    cols.splice(end_w..end, repl).for_each(drop);
                } else {
                    cols.drain(end_w..end);
                }
            }
            j += 1;
            continue;
        }

        let p_w = tbms_parents(&cols[..end_w])?;
        let fin_idx = (j + 2..end_w).find(|&scan| {
            col_fin_prefix_len(&cols[scan]) >= k1 && row_k_anc_is_0(&cols, &p_w, scan, k, j)
        });

        if let Some(fin_idx) = fin_idx {
            let c_fin = cols[fin_idx].clone();
            if col_is_pure_finite(&c_fin) && c_fin.len() == k1 {
                let s = fin_idx + 1;
                let (folded_pre, changed) =
                    fold_w_runs(&cols, j + 2, fin_idx, end_w, &x, &x_w, k, k1, j, &p_w);
                let mut trunc_sh = folded_pre.clone();
                trunc_sh.push(c_fin.clone());
                if s < cols.len() && col_cmp(&cols[s], &threshold) != Ordering::Less {
                    let mut end = s + 1;
                    while end < cols.len() && col_cmp(&cols[end], &threshold) != Ordering::Less {
                        end += 1;
                    }
                    let (repl, keep) = expand_at(&cols, j, k1, &y, end)?;
                    let newcols = if keep {
                        let mut v = trunc_sh;
                        v.extend(repl);
                        v
                    } else {
                        trunc_sh
                    };
                    cols.splice(j + 2..end, newcols).for_each(drop);
                } else if changed {
                    cols.splice(j + 2..fin_idx, folded_pre).for_each(drop);
                }
            } else {
                let mut end = fin_idx + 1;
                while end < cols.len() && col_cmp(&cols[end], &threshold) != Ordering::Less {
                    end += 1;
                }
                let (repl, keep) = expand_at(&cols, j, k1, &y, end)?;
                let (folded_pre, _) =
                    fold_w_runs(&cols, j + 2, fin_idx, end_w, &x, &x_w, k, k1, j, &p_w);
                let mut trunc_sh = folded_pre;
                trunc_sh.push(col_trunc(&c_fin, &ord_from_int(k1 as i64)));
                let newcols = if keep {
                    let mut v = trunc_sh;
                    v.extend(repl);
                    v
                } else {
                    trunc_sh
                };
                cols.splice(j + 2..end, newcols).for_each(drop);
            }
            j += 1;
            continue;
        }

        let mut end = end_w;
        while end < cols.len() && col_cmp(&cols[end], &threshold) != Ordering::Less {
            end += 1;
        }
        if end > end_w {
            let (repl, keep) = expand_at(&cols, j, k1, &y, end)?;
            let (trunc_sh, _) = fold_w_runs(&cols, j + 2, end_w, end_w, &x, &x_w, k, k1, j, &p_w);
            let newcols = if keep {
                let mut v = trunc_sh;
                v.extend(repl);
                v
            } else {
                trunc_sh
            };
            cols.splice(j + 2..end, newcols).for_each(drop);
        } else {
            let (trunc_sh, changed) =
                fold_w_runs(&cols, j + 2, end_w, end_w, &x, &x_w, k, k1, j, &p_w);
            if changed {
                cols.splice(j + 2..end_w, trunc_sh).for_each(drop);
            }
        }
        j += 1;
    }
    Some(cols)
}

fn parent_packet_exp(cols: &[OrdCol], parents: &[Vec<i64>], idx: usize, k: usize, j: usize) -> Ord {
    let rk = ord_from_int(k as i64);
    let mut p = parent_at_row(cols, parents, idx, &rk);
    while let Some(cur) = p {
        if cur <= j as i64 {
            break;
        }
        let cu = cur as usize;
        if let Some((fin, tail, exp)) = col_is_packet_tail(&cols[cu]) {
            if fin.len() == k && tail == 1 {
                return exp;
            }
        }
        if cols[cu].len() > k && col_fin_prefix_len(&cols[cu]) == k && cols[cu][k].1 != *ORD_ZERO {
            return cols[cu][k].1.clone();
        }
        p = parent_at_row(cols, parents, cu, &rk);
    }
    col_is_packet_tail(&cols[j + 1])
        .map(|p| p.2)
        .unwrap_or_else(|| ORD_ONE.clone())
}

#[allow(clippy::too_many_arguments)]
fn unfold_w_runs(
    cols: &[OrdCol],
    sub_start: usize,
    sub_stop: usize,
    allow_final_finite: bool,
    ctx_stop: Option<usize>,
    p_sub: Option<&[Vec<i64>]>,
    x: &OrdCol,
    x_w: &OrdCol,
    k: usize,
    k1: usize,
    j: usize,
) -> Option<Vec<OrdCol>> {
    if !(sub_start..sub_stop).any(|t| col_fin_prefix_len(&cols[t]) >= k1) {
        return Some(cols[sub_start..sub_stop].to_vec());
    }
    let c_stop = ctx_stop.unwrap_or(sub_stop);
    let owned;
    let parents: &[Vec<i64>] = match p_sub {
        Some(p) => p,
        None => {
            owned = tbms_parents(&cols[..c_stop])?;
            &owned
        }
    };
    let xw_bound = vec![(col_val0(x_w) + 1, zero())];

    let mut out_s: Vec<OrdCol> = Vec::new();
    let mut i = sub_start;
    while i < sub_stop {
        let ci = &cols[i];
        let flen = col_fin_prefix_len(ci);
        if (flen > k1 || (flen == k1 && ci.len() > k1)) && row_k_anc_is_0(cols, parents, i, k, j) {
            let e_rest = parent_packet_exp(cols, parents, i, k, j);
            let mut segs = ci[..k].to_vec();
            segs.push((ci[k].0, e_rest));
            segs.extend(ci[k1..].iter().cloned());
            out_s.push(norm_col(&segs)?);
            i += 1;
            continue;
        }
        let r0 = i;
        while i < sub_stop {
            let ci = &cols[i];
            if col_is_pure_finite(ci) && ci.len() == k1 && row_k_anc_is_0(cols, parents, i, k, j) {
                i += 1;
            } else {
                break;
            }
        }
        if i > r0 {
            if i < sub_stop && is_x_packet(&cols[i], x) {
                let e_end = col_is_packet_tail(&cols[i]).expect("packet tail").2;
                for t in r0..i {
                    let e_t = if t == i - 1 {
                        e_end.clone()
                    } else {
                        parent_packet_exp(cols, parents, t, k, j)
                    };
                    let mut segs = cols[t][..k].to_vec();
                    segs.push((cols[t][k].0, e_t));
                    out_s.push(norm_col(&segs)?);
                }
                if i + 1 >= c_stop || col_cmp(&cols[i + 1], &xw_bound) == Ordering::Less {
                    i += 1;
                }
            } else if i < c_stop {
                for t in r0..i {
                    let e_t = parent_packet_exp(cols, parents, t, k, j);
                    let mut segs = cols[t][..k].to_vec();
                    segs.push((cols[t][k].0, e_t));
                    out_s.push(norm_col(&segs)?);
                }
            } else if allow_final_finite && i - r0 >= 2 {
                for t in r0..i - 1 {
                    let e_t = parent_packet_exp(cols, parents, t, k, j);
                    let mut segs = cols[t][..k].to_vec();
                    segs.push((cols[t][k].0, e_t));
                    out_s.push(norm_col(&segs)?);
                }
                out_s.push(cols[i - 1].clone());
            } else {
                out_s.extend(cols[r0..i].iter().cloned());
            }
        } else {
            out_s.push(cols[i].clone());
            i += 1;
        }
    }
    Some(out_s)
}

fn tri_to_ord_stage3(matrix: &[OrdCol], payload_mode: bool) -> Option<TbmsExpr> {
    let mut cols = matrix.to_vec();
    let mut j = cols.len() as i64 - 1;
    while j >= 0 {
        let ju = j as usize;
        let x = cols[ju].clone();
        if let Some((fin_x, tail, _)) = col_is_packet_tail(&x) {
            if tail == 1 {
                if !fin_x.is_empty() {
                    let z_w = vec![
                        (col_val_at(&x, &ORD_ZERO) + 2, zero()),
                        (col_val_at(&x, &ORD_ONE) + 1, zero()),
                    ];
                    if ju + 2 < cols.len() && col_cmp(&cols[ju + 2], &z_w) != Ordering::Less {
                        let p_cur = tbms_parents(&cols[..ju + 1])?;
                        let wp = p_cur[ju][fin_x.len()] as usize;
                        let c_wp = cols[wp].clone();
                        let head_wp = col_inc0(&col_inc0(&c_wp, c_wp.len() as i64 + 1)?, 1)?;
                        if cols[ju + 1] == head_wp {
                            let mut stop = ju + 3;
                            while stop < cols.len() && col_cmp(&cols[stop], &z_w) != Ordering::Less
                            {
                                stop += 1;
                            }
                            let mut repl_undo: Vec<OrdCol> = Vec::new();
                            for pos in ju + 2..stop {
                                repl_undo.push(col_dec0(&cols[pos], 1, None)?);
                            }
                            let keep = stop < cols.len()
                                && col_cmp(&cols[stop], &vec![(col_val0(&head_wp) + 1, zero())])
                                    != Ordering::Less;
                            if keep {
                                cols.splice(ju + 1..ju + 1, repl_undo).for_each(drop);
                            } else {
                                cols.splice(ju + 1..stop, repl_undo).for_each(drop);
                            }
                        }
                    }
                }
                j -= 1;
                continue;
            }
        }
        if !col_is_pure_finite(&x) {
            j -= 1;
            continue;
        }
        let k = x.len();
        let k1 = k + 1;
        let y = col_inc0(&x, k1 as i64)?;
        let head = col_inc0(&y, 1)?;
        let mut x_w: OrdCol = x.iter().map(|s| (s.0 + 1, zero())).collect();
        x_w.push((1, ORD_ONE.clone()));
        let mut y_w: OrdCol = y.iter().map(|s| (s.0 + 1, zero())).collect();
        y_w.push((1, ORD_ONE.clone()));
        let z = col_inc0(&y, k as i64 + 2)?;
        let is_y_packet = |c: &OrdCol| -> bool {
            match col_is_packet_tail(c) {
                Some((fin, tail, _)) => {
                    tail == 1 && fin == y.iter().map(|s| s.0 + 1).collect::<Vec<_>>()
                }
                None => false,
            }
        };

        if payload_mode && j == 0 {
            let y_idx = ju + 1;
            if y_idx >= cols.len() || cols[y_idx] != y {
                j -= 1;
                continue;
            }
            let s = y_idx + 1;
            if s >= cols.len() || col_cmp(&cols[s], &z) == Ordering::Less {
                j -= 1;
                continue;
            }
            let mut stop = s + 1;
            while stop < cols.len() && col_cmp(&cols[stop], &z) != Ordering::Less {
                stop += 1;
            }
            let (repl, end, keep) = undo_tail(&cols, ju, k, y_idx, s, stop)?;
            if keep {
                cols.splice(y_idx..y_idx, repl).for_each(drop);
            } else {
                cols.splice(y_idx..end, repl).for_each(drop);
            }
            j -= 1;
            continue;
        }

        if ju + 1 >= cols.len()
            || (cols[ju + 1] != x_w && !(k >= 1 && is_x_packet(&cols[ju + 1], &x)))
        {
            if is_in_active_w_span(&cols, ju)? {
                j -= 1;
                continue;
            }
            let y_idx = ju + 1;
            if y_idx >= cols.len() || cols[y_idx] != y {
                j -= 1;
                continue;
            }
            let s = y_idx + 1;
            if s >= cols.len() || col_cmp(&cols[s], &z) == Ordering::Less {
                j -= 1;
                continue;
            }
            let mut stop = s + 1;
            while stop < cols.len() && col_cmp(&cols[stop], &z) != Ordering::Less {
                stop += 1;
            }
            let (repl, end, keep) = undo_tail(&cols, ju, k, y_idx, s, stop)?;
            if keep {
                cols.splice(y_idx..y_idx, repl).for_each(drop);
            } else {
                cols.splice(y_idx..end, repl).for_each(drop);
            }
            j -= 1;
            continue;
        }

        if k == 0 {
            let s;
            let y_idx;
            if ju + 2 < cols.len() && cols[ju + 2] == head {
                y_idx = ju + 3;
                if y_idx >= cols.len() || cols[y_idx] != y {
                    j -= 1;
                    continue;
                }
                if y_idx + 1 >= cols.len() {
                    j -= 1;
                    continue;
                }
                // A higher-exponent packet `(2, (1, e))` with `e >= 2`.
                if let Some((fv, tv, ev)) = col_is_packet_tail(&cols[y_idx + 1]) {
                    if fv == vec![2] && tv == 1 && ord_cmp(&ev, &ORD_ONE) == Ordering::Greater {
                        let s2 = y_idx + 1;
                        let mut stop = s2 + 1;
                        while stop < cols.len() && col_cmp(&cols[stop], &z) != Ordering::Less {
                            stop += 1;
                        }
                        let (repl, end, keep) = undo_tail(&cols, ju, k, y_idx, s2, stop)?;
                        if keep {
                            cols.splice(ju + 1..y_idx, repl).for_each(drop);
                        } else {
                            cols.splice(ju + 1..end, repl).for_each(drop);
                        }
                        j -= 1;
                        continue;
                    }
                }
                if y_idx + 2 >= cols.len() || cols[y_idx + 1] != y_w {
                    j -= 1;
                    continue;
                }
                let shifted_head = col_inc0(&head, 1)?;
                let c_after = cols[y_idx + 2].clone();
                if (!col_is_pure_finite(&c_after) || c_after.len() > 1) && col_val0(&c_after) == 3 {
                    let s2 = y_idx + 2;
                    let mut stop = s2 + 1;
                    while stop < cols.len() && col_cmp(&cols[stop], &z) != Ordering::Less {
                        stop += 1;
                    }
                    let (repl, end, keep) = undo_tail(&cols, ju, k, y_idx, s2, stop)?;
                    if keep {
                        cols.splice(ju + 2..y_idx, repl).for_each(drop);
                    } else {
                        cols.splice(ju + 2..end, repl).for_each(drop);
                    }
                    j -= 1;
                    continue;
                }
                if c_after != shifted_head {
                    j -= 1;
                    continue;
                }
                s = y_idx + 3;
            } else {
                let mut m = 0;
                while ju + 1 + m < cols.len() && cols[ju + 1 + m] == x_w {
                    m += 1;
                }
                y_idx = ju + 1 + m;
                if y_idx >= cols.len() || cols[y_idx] != y {
                    j -= 1;
                    continue;
                }
                let mut m2 = 0;
                while y_idx + 1 + m2 < cols.len() && cols[y_idx + 1 + m2] == y_w {
                    m2 += 1;
                }
                if m2 != m {
                    j -= 1;
                    continue;
                }
                s = y_idx + 1 + m;
            }
            if s >= cols.len() || col_cmp(&cols[s], &z) == Ordering::Less {
                j -= 1;
                continue;
            }
            let mut stop = s + 1;
            while stop < cols.len() && col_cmp(&cols[stop], &z) != Ordering::Less {
                stop += 1;
            }
            let (repl, end, keep) = undo_tail(&cols, ju, k, y_idx, s, stop)?;
            if keep {
                cols.splice(y_idx..y_idx, repl).for_each(drop);
            } else {
                cols.splice(y_idx..end, repl).for_each(drop);
            }
            j -= 1;
            continue;
        }

        // k >= 1 with a packet head.
        let mut end_w = ju + 1;
        while end_w < cols.len() && col_cmp(&cols[end_w], &x_w) != Ordering::Less {
            end_w += 1;
        }

        let mut did_y = false;
        let y_idx = end_w;
        if y_idx < cols.len()
            && cols[y_idx] == y
            && y_idx + 1 < cols.len()
            && is_y_packet(&cols[y_idx + 1])
        {
            let p_w = tbms_parents(&cols[..y_idx])?;
            let head_pkt = cols[ju + 1].clone();

            if y_idx > ju + 2 {
                let c_last = cols[y_idx - 1].clone();
                if col_is_pure_finite(&c_last)
                    && c_last.len() == k1
                    && row_k_anc_is_0(&cols, &p_w, y_idx - 1, k, ju)
                {
                    let unfolded_pre = unfold_w_runs(
                        &cols,
                        ju + 2,
                        y_idx - 1,
                        false,
                        Some(y_idx),
                        Some(&p_w),
                        &x,
                        &x_w,
                        k,
                        k1,
                        ju,
                    )?;
                    let mut tmp_sh = vec![head_pkt.clone()];
                    tmp_sh.extend(unfolded_pre);
                    let m_p = tmp_sh.len();
                    if y_idx + 1 + m_p < cols.len() {
                        let mut tmp = cols[..ju + 1].to_vec();
                        tmp.extend(tmp_sh.iter().cloned());
                        let p_tmp = tbms_parents(&tmp)?;
                        let m_tmp = anc_masks_0(&tmp, &p_tmp, ju, tmp.len(), k1);
                        let mut exp_sh: Vec<OrdCol> = Vec::new();
                        for t in ju + 1..tmp.len() {
                            exp_sh.push(col_inc0(&tmp[t], m_tmp[t - ju - 1].level() as i64)?);
                        }
                        let c_ov = cols[y_idx + 1 + m_p].clone();
                        let shifted_h = col_inc0(&c_last, k1 as i64)?;
                        if cols[y_idx + 1..y_idx + 1 + m_p] == exp_sh[..]
                            && (!col_is_pure_finite(&c_ov) || c_ov.len() > k1)
                            && col_trunc(&c_ov, &ord_from_int(k1 as i64)) == shifted_h
                        {
                            let s = y_idx + 1 + m_p;
                            let mut stop = s + 1;
                            while stop < cols.len() && col_cmp(&cols[stop], &z) != Ordering::Less {
                                stop += 1;
                            }
                            let (repl, end, keep) = undo_tail(&cols, ju, k, y_idx, s, stop)?;
                            let mut newcols = tmp_sh.clone();
                            newcols.extend(repl);
                            if keep {
                                cols.splice(ju + 1..y_idx, newcols).for_each(drop);
                            } else {
                                cols.splice(ju + 1..end, newcols).for_each(drop);
                            }
                            did_y = true;
                        }
                    }
                }
            }

            if !did_y {
                let mut cands: Vec<Vec<OrdCol>> = Vec::new();
                let mut unfolded_3 = vec![head_pkt.clone()];
                unfolded_3.extend(unfold_w_runs(
                    &cols,
                    ju + 2,
                    y_idx,
                    false,
                    None,
                    Some(&p_w),
                    &x,
                    &x_w,
                    k,
                    k1,
                    ju,
                )?);
                cands.push(unfolded_3);
                if y_idx > ju + 2 {
                    let c_last = cols[y_idx - 1].clone();
                    if col_is_pure_finite(&c_last)
                        && c_last.len() == k1
                        && row_k_anc_is_0(&cols, &p_w, y_idx - 1, k, ju)
                    {
                        let mut unfolded_1 = vec![head_pkt.clone()];
                        unfolded_1.extend(unfold_w_runs(
                            &cols,
                            ju + 2,
                            y_idx - 1,
                            false,
                            Some(y_idx),
                            Some(&p_w),
                            &x,
                            &x_w,
                            k,
                            k1,
                            ju,
                        )?);
                        unfolded_1.push(c_last);
                        if !cands.contains(&unfolded_1) {
                            cands.push(unfolded_1);
                        }
                    }
                }
                for cand_sh in cands {
                    let m_c = cand_sh.len();
                    if y_idx + m_c >= cols.len() {
                        continue;
                    }
                    let mut tmp = cols[..ju + 1].to_vec();
                    tmp.extend(cand_sh.iter().cloned());
                    let p_tmp = tbms_parents(&tmp)?;
                    let m_tmp = anc_masks_0(&tmp, &p_tmp, ju, tmp.len(), k1);
                    let mut exp_sh: Vec<OrdCol> = Vec::new();
                    for t in ju + 1..tmp.len() {
                        exp_sh.push(col_inc0(&tmp[t], m_tmp[t - ju - 1].level() as i64)?);
                    }
                    if cols[y_idx + 1..y_idx + 1 + m_c] == exp_sh[..] {
                        let s = y_idx + 1 + m_c;
                        if s < cols.len() && col_cmp(&cols[s], &z) != Ordering::Less {
                            let mut stop = s + 1;
                            while stop < cols.len() && col_cmp(&cols[stop], &z) != Ordering::Less {
                                stop += 1;
                            }
                            let (repl, end, keep) = undo_tail(&cols, ju, k, y_idx, s, stop)?;
                            let mut newcols = cand_sh.clone();
                            newcols.extend(repl);
                            if keep {
                                cols.splice(ju + 1..y_idx, newcols).for_each(drop);
                            } else {
                                cols.splice(ju + 1..end, newcols).for_each(drop);
                            }
                            did_y = true;
                            break;
                        }
                    }
                }
            }
        }

        if did_y {
            j -= 1;
            continue;
        }

        if end_w > ju + 2 {
            let restored =
                unfold_w_runs(&cols, ju + 2, end_w, true, None, None, &x, &x_w, k, k1, ju)?;
            if restored != cols[ju + 2..end_w] {
                cols.splice(ju + 2..end_w, restored).for_each(drop);
            }
        }
        j -= 1;
    }
    Some(cols)
}

// ---------------------------------------------------------------------------
// Packet codec and the ordinal <-> triangular drivers
// ---------------------------------------------------------------------------

fn encode_packets(semi: &[OrdCol]) -> Option<TbmsExpr> {
    let mut out: TbmsExpr = Vec::new();
    for c in semi {
        if let Some((fin, tail, exp)) = col_is_packet_tail(c) {
            if tail == 1 && ord_cmp(&exp, &ORD_ONE) == Ordering::Greater {
                if fin.is_empty() {
                    return None;
                }
                let v0 = fin[0];
                let mut x_w: OrdCol = fin.iter().map(|&v| (v, zero())).collect();
                x_w.push((1, ORD_ONE.clone()));
                let mut s_w: OrdCol = vec![(v0 + 1, zero())];
                s_w.extend(fin[1..].iter().map(|&v| (v, zero())));
                s_w.push((1, ORD_ONE.clone()));
                out.push(x_w);
                let alpha_ord = ord_tail_after(&ORD_ONE, &exp)?;
                let alpha_tbms = cnf_to_tbms(&alpha_ord)?;
                for comp in tbms_split_components(&alpha_tbms)? {
                    let tri_comp = ordinary_to_triangular(&comp, true)?;
                    out.push(s_w.clone());
                    for tc in &tri_comp[1..] {
                        out.push(col_shift0(tc, v0 + 1)?);
                    }
                }
                continue;
            }
        }
        out.push(c.clone());
    }
    Some(out)
}

fn decode_packets(tri: &[OrdCol]) -> Option<TbmsExpr> {
    let cols = tri;
    if cols.is_empty() {
        return Some(Vec::new());
    }
    let parents = tbms_parents(cols)?;
    let mut out: TbmsExpr = Vec::new();
    let n = cols.len();
    let mut i = 0;
    while i < n {
        let c = &cols[i];
        if let Some((fin, tail, exp)) = col_is_packet_tail(c) {
            if tail == 1 && !fin.is_empty() && exp == *ORD_ONE {
                let v0 = fin[0];
                let mut s_w: OrdCol = vec![(v0 + 1, zero())];
                s_w.extend(fin[1..].iter().map(|&v| (v, zero())));
                s_w.push((1, ORD_ONE.clone()));
                if i + 1 < n && cols[i + 1] == s_w {
                    let mut end_p = i + 2;
                    while end_p < n {
                        let ct = &cols[end_p];
                        if *ct == s_w {
                            end_p += 1;
                            continue;
                        }
                        if col_val0(ct) < v0 + 2 {
                            break;
                        }
                        for seg_idx in 1..ct.len() {
                            if parents[end_p][seg_idx] < i as i64 + 1 {
                                return None;
                            }
                        }
                        end_p += 1;
                    }
                    let payload = &cols[i + 1..end_p];
                    let starts: Vec<usize> = payload
                        .iter()
                        .enumerate()
                        .filter(|(_, pc)| **pc == s_w)
                        .map(|(idx, _)| idx)
                        .collect();
                    let mut alpha_cols: Vec<OrdCol> = Vec::new();
                    for (nth, &a) in starts.iter().enumerate() {
                        let b = starts.get(nth + 1).copied().unwrap_or(payload.len());
                        let mut sub_tri: Vec<OrdCol> = vec![Vec::new()];
                        for pc in &payload[a + 1..b] {
                            sub_tri.push(col_shift0(pc, -(v0 + 1))?);
                        }
                        let sub_ord = triangular_to_ordinary(&sub_tri, true)?;
                        alpha_cols.extend(sub_ord);
                    }
                    let alpha_ord = tbms_to_cnf(&alpha_cols)?;
                    let exp2 = ord_add(&ORD_ONE, &alpha_ord);
                    let mut segs: OrdCol = fin.iter().map(|&v| (v, zero())).collect();
                    segs.push((1, exp2));
                    out.push(norm_col(&segs)?);
                    i = end_p;
                    continue;
                }
            }
        }
        out.push(c.clone());
        i += 1;
    }
    Some(out)
}

fn ordinary_to_triangular(matrix: &[OrdCol], payload_mode: bool) -> Option<TbmsExpr> {
    if matrix.is_empty() {
        return Some(Vec::new());
    }
    let mut cur = matrix.to_vec();
    if payload_mode && cur.len() > 1 && cur[0].is_empty() {
        let thresh0 = vec![(1, zero()), (1, zero())];
        if col_cmp(&cur[1], &thresh0) != Ordering::Less {
            let mut end = 2;
            while end < cur.len() && col_cmp(&cur[end], &thresh0) != Ordering::Less {
                end += 1;
            }
            let (repl, keep) = expand_at(&cur, 0, 1, &vec![(1, zero())], end)?;
            if keep {
                cur.splice(1..end, repl).for_each(drop);
            } else {
                cur.drain(1..end);
            }
        }
    }
    let lims = collect_limit_bases(&cur);
    for lim in lims.iter().rev() {
        cur = expand_fin_above(&cur, lim)?;
        cur = expand_lim(&cur, lim)?;
    }
    let semi = ord_to_tri_stage3(&cur, payload_mode)?;
    encode_packets(&semi)
}

fn triangular_to_ordinary(matrix: &[OrdCol], payload_mode: bool) -> Option<TbmsExpr> {
    if matrix.is_empty() {
        return Some(Vec::new());
    }
    let semi = decode_packets(matrix)?;
    let mut cur = tri_to_ord_stage3(&semi, false)?;
    let mut done: Vec<Ord> = Vec::new();
    loop {
        let lims: Vec<Ord> = collect_limit_bases(&cur)
            .into_iter()
            .filter(|l| !done.contains(l))
            .collect();
        if lims.is_empty() {
            break;
        }
        let lim = lims[0].clone();
        done.push(lim.clone());
        cur = undo_expand_lim(&cur, &lim)?;
        cur = undo_expand_fin_above(&cur, &lim)?;
    }
    if payload_mode && cur.len() > 2 && cur[0].is_empty() && cur[1] == vec![(1, zero())] {
        let z0 = vec![(2, zero()), (1, zero())];
        if col_cmp(&cur[2], &z0) != Ordering::Less {
            let mut stop = 3;
            while stop < cur.len() && col_cmp(&cur[stop], &z0) != Ordering::Less {
                stop += 1;
            }
            let (repl, end, keep) = undo_tail(&cur, 0, 0, 1, 2, stop)?;
            if keep {
                cur.splice(1..1, repl).for_each(drop);
            } else {
                cur.splice(1..end, repl).for_each(drop);
            }
        }
    }
    Some(cur)
}

// ---------------------------------------------------------------------------
// ωMN bridge and the ω-Y mountain bijection
// ---------------------------------------------------------------------------

/// `(parent column, separator)` entries; separator 0 is a plain step, 1 is ω.
type MnCol = Vec<(i64, i64)>;
type MnExpr = Vec<MnCol>;

/// The last ω-Y sequence the mountain reading is trusted for.
///
/// Past `1,4` the ωMN ↔ ω-Y bijection drifts: ωMN is no longer maintained
/// against ω-Y, so the pairs it produces there are not the right ones. A
/// reading above this is refused rather than printed wrong.
const Y_BOUND: [i64; 2] = [1, 4];

fn tri_to_mn(tri: &[OrdCol]) -> Option<MnExpr> {
    let ps = tbms_parents(tri)?;
    let mut out: MnExpr = Vec::with_capacity(tri.len());
    for (j, c) in tri.iter().enumerate() {
        let mut col: MnCol = Vec::with_capacity(c.len());
        for (idx, (v, e)) in c.iter().enumerate() {
            if *e == *ORD_ZERO {
                col.push((ps[j][idx], 0));
            } else if *e == *ORD_ONE && *v == 1 && idx == c.len() - 1 {
                col.push((ps[j][idx], 1));
            } else {
                return None;
            }
        }
        out.push(col);
    }
    Some(out)
}

fn show_mn(mn: &MnExpr) -> String {
    let mut s = String::new();
    for col in mn {
        s.push('(');
        for (p, d) in col {
            for _ in 0..d + 1 {
                s.push(',');
            }
            s.push_str(&(p + 1).to_string());
        }
        s.push(')');
    }
    s
}

fn shift_mn(cols: &[MnCol], d: i64) -> MnExpr {
    if d == 0 {
        return cols.to_vec();
    }
    cols.iter()
        .map(|c| c.iter().map(|&(p, s)| (p + d, s)).collect())
        .collect()
}

fn vcmp(a: &[i64], b: &[i64]) -> Ordering {
    if a.len() != b.len() {
        return a.len().cmp(&b.len());
    }
    for i in (0..a.len()).rev() {
        if a[i] != b[i] {
            return a[i].cmp(&b[i]);
        }
    }
    Ordering::Equal
}

fn vinc(y: &[i64], d: usize) -> Vec<i64> {
    let mut c = y.to_vec();
    if d >= c.len() {
        c.resize(d + 1, 0);
    }
    c[d] += 1;
    for i in 0..d {
        c[i] = 0;
    }
    c
}

#[derive(Clone, Default)]
struct Node {
    val: Option<i64>,
    y: Vec<i64>,
    ru: Option<usize>,
    pnode: Option<usize>,
}

fn find_pnode(arena: &[Node], pcol: &[usize], cur_y: &[i64]) -> Option<usize> {
    pcol.iter()
        .copied()
        .find(|&nd| arena[nd].val.is_some() && vcmp(&arena[nd].y, cur_y) != Ordering::Greater)
}

fn mn_to_omega_y(mn: &[MnCol]) -> Option<Vec<i64>> {
    let mut arena: Vec<Node> = Vec::new();
    let mut mountain: Vec<Vec<usize>> = Vec::new();
    let mut seq: Vec<i64> = Vec::new();
    for col_entries in mn {
        let phantom = arena.len();
        arena.push(Node::default());
        let mut cur_y = vec![1i64];
        let bottom = arena.len();
        arena.push(Node {
            y: cur_y.clone(),
            ..Default::default()
        });
        arena[phantom].ru = Some(bottom);
        let mut nodes: Vec<usize> = vec![phantom, bottom];

        for &(px, sep) in col_entries {
            if px < 0 || px as usize >= mountain.len() {
                return None;
            }
            let pcol = mountain[px as usize].clone();
            if sep > 0 {
                let pnode0 = find_pnode(&arena, &pcol, &cur_y)?;
                if arena[pnode0].y == cur_y {
                    let next_y0 = vinc(&cur_y, 0);
                    let nd0 = arena.len();
                    arena.push(Node {
                        y: next_y0.clone(),
                        pnode: Some(pnode0),
                        ..Default::default()
                    });
                    let last = *nodes.last().expect("node");
                    arena[last].ru = Some(nd0);
                    nodes.push(nd0);
                    cur_y = next_y0;
                }
                let pnode = find_pnode(&arena, &pcol, &cur_y)?;
                let next_y = vinc(&cur_y, sep as usize);
                let nd = arena.len();
                arena.push(Node {
                    y: next_y.clone(),
                    pnode: Some(pnode),
                    ..Default::default()
                });
                let last = *nodes.last().expect("node");
                arena[last].ru = Some(nd);
                nodes.push(nd);
                cur_y = next_y;
            } else {
                let pnode = find_pnode(&arena, &pcol, &cur_y)?;
                let next_y = vinc(&cur_y, 0);
                let nd = arena.len();
                arena.push(Node {
                    y: next_y.clone(),
                    pnode: Some(pnode),
                    ..Default::default()
                });
                let last = *nodes.last().expect("node");
                arena[last].ru = Some(nd);
                nodes.push(nd);
                cur_y = next_y;
            }
        }

        let last = *nodes.last().expect("node");
        arena[last].val = Some(1);
        for idx in (1..nodes.len() - 1).rev() {
            let nxt = nodes[idx + 1];
            let v = arena[nxt].val? + arena[arena[nxt].pnode?].val?;
            arena[nodes[idx]].val = Some(v);
        }
        let mut m: Vec<usize> = nodes[1..].iter().rev().copied().collect();
        m.push(phantom);
        mountain.push(m);
        seq.push(arena[bottom].val?);
    }
    if seq.as_slice() > &Y_BOUND[..] {
        return None;
    }
    Some(seq)
}

// ---------------------------------------------------------------------------
// BTBMS -> ωMN
// ---------------------------------------------------------------------------

fn shift_bt(cols: &[Column], d: i64) -> Expr {
    if d == 0 {
        return cols.to_vec();
    }
    cols.iter()
        .map(|c| {
            c.iter()
                .map(|e| super::types::Entry {
                    value: e.value + d,
                    height: shift_bt(&e.height, d),
                })
                .collect()
        })
        .collect()
}

fn split_bt(x: &[Column]) -> Option<Vec<Expr>> {
    let starts: Vec<usize> = x
        .iter()
        .enumerate()
        .filter(|(_, c)| c.is_empty())
        .map(|(i, _)| i)
        .collect();
    if starts.first() != Some(&0) {
        return None;
    }
    let mut out = Vec::with_capacity(starts.len());
    for (n, &a) in starts.iter().enumerate() {
        let b = starts.get(n + 1).copied().unwrap_or(x.len());
        out.push(shift_bt(&x[a..b], -(a as i64)));
    }
    Some(out)
}

/// Python tuple ordering on the display tree.
fn bt_cmp(a: &Expr, b: &Expr) -> Ordering {
    for (ca, cb) in a.iter().zip(b) {
        for (ea, eb) in ca.iter().zip(cb) {
            match ea.value.cmp(&eb.value) {
                Ordering::Equal => {}
                o => return o,
            }
            match bt_cmp(&ea.height, &eb.height) {
                Ordering::Equal => {}
                o => return o,
            }
        }
        match ca.len().cmp(&cb.len()) {
            Ordering::Equal => {}
            o => return o,
        }
    }
    a.len().cmp(&b.len())
}

/// `(0)(1^(2,1))`, the first term outside the converter's range.
fn bound_bt() -> &'static Expr {
    static BOUND: LazyLock<Expr> = LazyLock::new(|| {
        vec![
            Vec::new(),
            vec![super::types::Entry {
                value: 0,
                height: vec![vec![
                    super::types::Entry {
                        value: 1,
                        height: Vec::new(),
                    },
                    super::types::Entry {
                        value: 0,
                        height: Vec::new(),
                    },
                ]],
            }],
        ]
    });
    &BOUND
}

/// `(0)(1^(2))(2)`, the term whose ω-Y is `1,3,4`.
///
/// Everything below it is short enough to convert whole; above it the matrix
/// grows without the sequence becoming any more readable, so only there is the
/// input cut.
fn milestone_bt() -> &'static Expr {
    static MILESTONE: LazyLock<Expr> = LazyLock::new(|| {
        vec![
            Vec::new(),
            vec![super::types::Entry {
                value: 0,
                height: vec![vec![super::types::Entry {
                    value: 1,
                    height: Vec::new(),
                }]],
            }],
            vec![super::types::Entry {
                value: 1,
                height: Vec::new(),
            }],
        ]
    });
    &MILESTONE
}

fn bt_comp_to_mn(comp: &Expr) -> Option<MnExpr> {
    if bt_cmp(comp, bound_bt()) != Ordering::Less {
        return None;
    }
    let tbms = bt_to_tbms(comp)?;
    let tri = ordinary_to_triangular(&tbms, false)?;
    tri_to_mn(&tri)
}

/// How many input columns the ωMN and ω-Y conversions use above
/// [`milestone_bt`].
///
/// Below `(0)(1^(2))(2)` the term is converted whole: the matrices there are
/// short and the sequences still readable. Above it the matrix grows far faster
/// than the sequence becomes readable — a term there can have hundreds of
/// columns and take ~100 ms — so the input is cut to this prefix and converted
/// as it stands, with no mark, exactly as BOCF cuts its own input. Both
/// notations read the same prefix, so their panels still describe one ordinal.
pub const MAX_COLUMNS: usize = 35;

/// The ωMN matrix of `expr`, memoised.
///
/// The ωMN and ω-Y panels ask for the same term in the same frame, and the
/// answer is a pure function of it, so the second one costs a lookup. The table
/// is small because the panels only ever look at the term on screen.
fn btbms_to_mn(n: &Btbm, expr: &Expr) -> Option<MnExpr> {
    if expr.is_empty() {
        return Some(Vec::new());
    }
    // The ceiling is a statement about the ordinal, not about how much of it
    // fits on screen, so it is decided before the width is cut.
    if bt_cmp(expr, bound_bt()) != Ordering::Less {
        return None;
    }
    let cut: &[Column] = if n.compare(expr, milestone_bt()) == Ordering::Less {
        expr
    } else {
        &expr[..expr.len().min(MAX_COLUMNS)]
    };
    MN_MEMO.with(|memo| {
        let mut memo = memo.borrow_mut();
        if let Some(hit) = memo.get(cut) {
            return hit.clone();
        }
        let fresh = btbms_to_mn_fresh(cut);
        if memo.len() >= 4 {
            memo.clear();
        }
        memo.insert(cut.to_vec(), fresh.clone());
        fresh
    })
}

thread_local! {
    static MN_MEMO: std::cell::RefCell<std::collections::HashMap<Vec<Column>, Option<MnExpr>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

fn btbms_to_mn_fresh(expr: &[Column]) -> Option<MnExpr> {
    let mut out: MnExpr = Vec::new();
    for part in split_bt(expr)? {
        let conv = bt_comp_to_mn(&part)?;
        out.extend(shift_mn(&conv, out.len() as i64));
    }
    Some(out)
}

// ---------------------------------------------------------------------------
// Entry points
// ---------------------------------------------------------------------------

/// Cuts the output to `cap` columns; the excess becomes an ellipsis.
fn cut_mn(mn: MnExpr, cap: Option<usize>) -> (MnExpr, bool) {
    match cap {
        Some(c) if mn.len() > c => (mn[..c].to_vec(), true),
        _ => (mn, false),
    }
}

fn finish(text: String, truncated: bool) -> String {
    if truncated {
        text + "…"
    } else {
        text
    }
}

/// The ωMN display of `expr`, or `None` outside `[0, (0)(1^(2,1)))`.
///
/// Only the first [`MAX_COLUMNS`] columns are converted; the rest are dropped
/// without a mark, as BOCF drops its own overflow.
pub fn omn(n: &Btbm, expr: &Expr, cap: Option<usize>) -> Option<String> {
    let (mn, truncated) = cut_mn(btbms_to_mn(n, expr)?, cap);
    Some(finish(show_mn(&mn), truncated))
}

/// The ω-Y display of `expr`, or `None` outside `[0, (0)(1^(2,1)))`.
///
/// Reads the same [`MAX_COLUMNS`]-column prefix as [`omn`], so the two panels
/// always describe the same ordinal. The BTBMS bound is the tighter of the
/// two: it sits at `1,3,4,2,5,8,10`, below the `1,4` where the mountain
/// reading itself stops being trustworthy.
pub fn omega_y(n: &Btbm, expr: &Expr, cap: Option<usize>) -> Option<String> {
    let (mn, truncated) = cut_mn(btbms_to_mn(n, expr)?, cap);
    let seq = mn_to_omega_y(&mn)?;
    let text = seq
        .iter()
        .map(|v| v.to_string())
        .collect::<Vec<_>>()
        .join(",");
    Some(finish(text, truncated))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notation::Btbm;

    fn term(n: &Btbm, s: &str) -> Expr {
        n.from_display(s).unwrap_or_else(|e| panic!("{s}: {e:?}"))
    }

    /// Values checked against the reference `hub_d.py`.
    #[test]
    fn known_omn_and_omega_y() {
        let n = Btbm::new();
        let cases = [
            ("(0)", "()", "1"),
            ("(0)(1)", "()(,1)", "1,2"),
            ("(0)(1^(2))", "()(,,1)", "1,3"),
            ("(0)(1,1)", "()(,1)(,2,2)", "1,2,4"),
            ("(0)(1,1,1)", "()(,1)(,2,2)(,3,3,3)", "1,2,4,8"),
            (
                "(0)(1^(2)(3))",
                "()(,,1)(,2)(,1)(,4,,4)(,5,,4)(,6)",
                "1,3,4,2,5,8,9",
            ),
            (
                "(0)(1^(2)(3^(4)))",
                "()(,,1)(,2)(,1)(,4,,4)(,5,,4)(,6)(,7,,7)",
                "1,3,4,2,5,8,9,12",
            ),
            ("(0)(1)(0)(3)", "()(,1)()(,3)", "1,2,1,2"),
            ("(0)(1,1)(0)(3)", "()(,1)(,2,2)()(,4)", "1,2,4,1,2"),
        ];
        for (src, mn, y) in cases {
            let e = term(&n, src);
            assert_eq!(omn(&n, &e, None).as_deref(), Some(mn), "{src}");
            assert_eq!(omega_y(&n, &e, None).as_deref(), Some(y), "{src}");
        }
    }

    /// The mountain reading is refused past `1,4`, where ωMN and ω-Y part.
    #[test]
    fn omega_y_stops_at_1_4() {
        // `()(,,1,,,1)` is ω-Y `1,4`; `()(,,1,,,1)()` appends a successor.
        let at: MnExpr = vec![vec![], vec![(0, 1), (0, 2)]];
        assert_eq!(mn_to_omega_y(&at), Some(vec![1, 4]));
        let mut above = at.clone();
        above.push(Vec::new());
        assert_eq!(mn_to_omega_y(&above), None);
    }

    /// `(0)(1^(2,1))` is the first term the converter does not cover.
    #[test]
    fn stops_at_the_bound() {
        let n = Btbm::new();
        for src in ["(0)(1^(2,1))", "(0)(1^(2,1)(3))"] {
            let e = term(&n, src);
            assert_eq!(omn(&n, &e, None), None, "{src}");
            assert_eq!(omega_y(&n, &e, None), None, "{src}");
        }
    }

    /// Every fundamental-sequence term below the bound converts, which is the
    /// range the app actually displays.
    #[test]
    fn covers_the_walk() {
        let n = Btbm::new();
        let mut frontier = vec![term(&n, "(0)(1^(2,1))")];
        let mut total = 0;
        for _ in 0..3 {
            let mut next = Vec::new();
            for e in &frontier {
                if !n.is_limit(e) {
                    continue;
                }
                for i in 0..=3 {
                    let t = n.fs(e, i);
                    let plain = n.display(&t, crate::DisplayType::Plain);
                    assert!(omn(&n, &t, None).is_some(), "{plain}");
                    assert!(omega_y(&n, &t, None).is_some(), "{plain}");
                    total += 1;
                    next.push(t);
                }
            }
            frontier = next;
        }
        assert!(total >= 50, "only {total} terms");
    }

    /// Stage 3's inverse still undoes the forward pass.
    ///
    /// The conversion used to check this on every call and the check cost as
    /// much as the conversion itself, so it moved here: the same claim, made
    /// over the terms the walk actually reaches instead of every one of them.
    #[test]
    fn triangular_round_trip() {
        let n = Btbm::new();
        let sources = [
            "(0)(1^(2)(3))",
            "(0)(1,1,1)",
            "(0)(1^(2)(3^(4)))",
            "(0)(1^(2)(3)(4))",
            "(0)(1,1)(1,1)",
            "(0)(1^(2)(3^(4)(5)))",
        ];
        let mut checked = 0;
        for src in sources {
            let e = term(&n, src);
            for part in split_bt(&e).expect("split") {
                let Some(tbms) = bt_to_tbms(&part) else {
                    panic!("bt_to_tbms declined {src}: {part:?}")
                };
                let tri = ordinary_to_triangular(&tbms, false).expect("triangular");
                assert_eq!(triangular_to_ordinary(&tri, false), Some(tbms), "{src}");
                checked += 1;
            }
        }
        assert!(checked >= 6, "only {checked} components");
    }

    /// Above `(0)(1^(2))(2)` the input is read as its first [`MAX_COLUMNS`]
    /// columns, silently; below it nothing is cut, however wide the term is.
    #[test]
    fn input_is_cut_above_the_milestone_only() {
        let n = Btbm::new();
        let tail = |k: usize| "(1)".repeat(k);

        let above = term(&n, &format!("(0)(1^(2))(2){}", tail(MAX_COLUMNS + 5)));
        let above_prefix = term(&n, &format!("(0)(1^(2))(2){}", tail(MAX_COLUMNS - 3)));
        assert_eq!(omn(&n, &above, None), omn(&n, &above_prefix, None));
        assert_eq!(omega_y(&n, &above, None), omega_y(&n, &above_prefix, None));
        let shown = omn(&n, &above, None).expect("omn");
        assert!(!shown.ends_with('…'), "the cut is silent: {shown}");

        let below = term(&n, &format!("(0){}", tail(MAX_COLUMNS + 5)));
        let below_prefix = term(&n, &format!("(0){}", tail(MAX_COLUMNS - 1)));
        assert_ne!(omn(&n, &below, None), omn(&n, &below_prefix, None));
    }

    /// Heights that are not sealed lie outside the domain; the caller falls
    /// back to the ordinary BTBMS form.
    #[test]
    fn unsealed_terms_decline() {
        let n = Btbm::new();
        let e = term(&n, "(0)(1^(2)(0)(4^(5)))");
        assert!(!sealed(&e));
        assert_eq!(omn(&n, &e, None), None);
    }
}
