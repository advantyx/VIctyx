//! [`CLASSES`](super::CLASSES) (VIctyx, on an AMD host by default): the zero
//! test of the console's legacy multiply stays only where it can matter.
//!
//! The console's `v_mul_legacy_f32` gives +0 where either factor is 0, and so
//! does the lowering, with a test and a select behind each product: over a
//! quarter of a large lighting program. The plain product is another value
//! only where the other factor is an infinity or not a number, or where the
//! zero comes out negative. This pass finds which classes of value (negative,
//! positive; zero, finite, infinite; not a number) can reach each factor from
//! what made it, round loops too, and drops the test where none can.
//!
//! A deliberate deviation from the console's arithmetic. It takes for granted:
//! - what comes from memory, textures, the stage before or other lanes is a
//!   finite number, and arithmetic on finite numbers stays finite. Infinities
//!   and NaNs come from divisions, roots and logarithms;
//! - the product of an infinity and a number (a light at no distance) is
//!   followed no further than that product;
//! - the sign of a zero matters to what reads the product itself (a
//!   reciprocal, an integer operation, a store), not after more arithmetic.
//!
//! Where one of these is wrong the program computes NaN where the console had
//! 0. So that it stays with that one result, whatever a program changed here
//! stores or exports as a float is 0 where it is NaN.
//!
//! A test that stays is cheaper where only one factor can be infinite (only
//! the other one is compared), and for a vector made unit length by its own
//! `rsqrt(dot(v, v))` one test of the sum serves every component.

use super::super::{Bin, Cast, Const, Inst, Module, Op, TypeDef, V, for_each_operand, pred};
use super::FxHashMap;

/// The classes a value can be of, one bit each, in order of size.
type Set = u8;
const NI: Set = 1;
const NF: Set = 2;
const NZ: Set = 4;
const PZ: Set = 8;
const PF: Set = 16;
const PI: Set = 32;
const NAN: Set = 64;
const ANY: Set = 127;
const ZERO: Set = NZ | PZ;
const NUMBER: Set = NF | ZERO | PF;
const WILD: Set = NI | PI | NAN;

fn neg(s: Set) -> Set {
    let swap = |a: Set, b: Set| if s & a != 0 { b } else { 0 } | if s & b != 0 { a } else { 0 };
    s & NAN | swap(NI, PI) | swap(NF, PF) | swap(NZ, PZ)
}

fn magnitude(s: Set) -> Set {
    (s | neg(s)) & (PZ | PF | PI | NAN)
}

fn class(x: f32) -> Set {
    match (x.classify(), x.is_sign_negative()) {
        (std::num::FpCategory::Nan, _) => NAN,
        (std::num::FpCategory::Infinite, n) => if n { NI } else { PI },
        // (A host that flushes denormals makes it a zero.)
        (std::num::FpCategory::Subnormal, n) => if n { NF | NZ } else { PF | PZ },
        (std::num::FpCategory::Zero, n) => if n { NZ } else { PZ },
        (std::num::FpCategory::Normal, n) => if n { NF } else { PF },
    }
}

fn each(s: Set) -> impl Iterator<Item = Set> {
    (0..7).map(|b| 1 << b).filter(move |b| s & b != 0)
}

fn pairs(a: Set, b: Set, f: impl Fn(Set, Set) -> Set) -> Set {
    each(a).flat_map(|x| each(b).map(move |y| (x, y))).fold(0, |s, (x, y)| s | f(x, y))
}

/// Of one class.
fn is_negative(x: Set) -> bool {
    x & (NI | NF | NZ) != 0
}

fn signed(negative: bool, s: Set) -> Set {
    if negative { neg(s) } else { s }
}

fn mul1(x: Set, y: Set) -> Set {
    let negative = is_negative(x) != is_negative(y);
    match (magnitude(x), magnitude(y)) {
        (NAN, _) | (_, NAN) | (PZ, PI) | (PI, PZ) => NAN,
        (PI, _) | (_, PI) => signed(negative, PI),
        (PZ, _) | (_, PZ) => signed(negative, PZ),
        _ => signed(negative, PF | PZ),
    }
}

/// A product as the pass follows it: of an infinity and a number, a number.
fn number_product(x: Set, y: Set) -> Set {
    match mul1(x, y) {
        p if p & WILD == 0 => p,
        _ if (x | y) & NAN != 0 => NUMBER,
        _ => signed(is_negative(x) != is_negative(y), PF | PZ),
    }
}

fn add1(x: Set, y: Set) -> Set {
    match (x, y) {
        (NAN, _) | (_, NAN) | (NI, PI) | (PI, NI) => NAN,
        (NI | PI, _) => x,
        (_, NI | PI) => y,
        (NZ, NZ) => NZ,
        (NZ | PZ, NZ | PZ) => PZ,
        (NZ | PZ, _) => y,
        (_, NZ | PZ) => x,
        _ if x == y => x,
        _ => NF | PF | PZ,
    }
}

fn div1(x: Set, y: Set) -> Set {
    let negative = is_negative(x) != is_negative(y);
    match (magnitude(x), magnitude(y)) {
        (NAN, _) | (_, NAN) | (PZ, PZ) | (PI, PI) => NAN,
        (_, PZ) | (PI, _) => signed(negative, PI),
        (PZ, _) | (_, PI) => signed(negative, PZ),
        _ => signed(negative, PF | PZ),
    }
}

/// `FMin`/`FMax`: the other operand for a NaN, either zero of two.
fn least1(x: Set, y: Set, most: bool) -> Set {
    match (x, y) {
        (NAN, _) => y,
        (_, NAN) => x,
        (NZ | PZ, NZ | PZ) => x | y,
        _ => if most { x.max(y) } else { x.min(y) },
    }
}

fn add(a: Set, b: Set) -> Set {
    pairs(a, b, add1)
}

/// `dx.op.unary` of `code` on `s`.
fn unary(code: i64, s: Set) -> Set {
    let of = |f: fn(Set) -> Set| each(s).fold(0, |r, x| r | f(x));
    match code {
        6 => magnitude(s),
        // Saturate.
        7 => of(|x| match x {
            NAN | NI | NF => PZ,
            PI => PF,
            NZ | PZ => ZERO,
            x => x,
        }),
        // Cos, Sin.
        12 => of(|x| if x & WILD != 0 { NAN } else { NUMBER & !NZ }),
        13 => of(|x| match x {
            NZ | PZ => x,
            NF | PF => NUMBER,
            _ => NAN,
        }),
        // Exp.
        21 => of(|x| match x {
            NI => PZ,
            NF => PF | PZ,
            PI | NAN => x,
            _ => PF,
        }),
        // Frc.
        22 => of(|x| if x & WILD != 0 { NAN } else { ZERO | PF }),
        // Log.
        23 => of(|x| match x {
            NZ | PZ => NI,
            PF => NF | PZ | PF,
            PI => PI,
            _ => NAN,
        }),
        // Sqrt, Rsqrt.
        24 => of(|x| match x {
            NI | NF => NAN,
            x => x,
        }),
        25 => of(|x| match x {
            NI | NF | NAN => NAN,
            NZ => NI,
            PZ => PI,
            PI => PZ,
            x => x,
        }),
        // Rounding to a whole number.
        26..=29 => of(|x| match x {
            NF => NF | NZ,
            PF => PF | PZ,
            x => x,
        }),
        _ => ANY,
    }
}

impl Module {
    /// Whether the 32 bits (or the half) of `v` are followed as a float's.
    fn classed(&self, v: V) -> bool {
        matches!(
            self.types[self.type_of(v).0 as usize],
            TypeDef::Float | TypeDef::Half | TypeDef::Int(32)
        )
    }

    fn class_of(&self, v: V, sets: &[Set]) -> Set {
        match v {
            V::Inst(i) => sets[i as usize],
            V::Const(i) => match (&self.types[self.type_of(v).0 as usize], &self.consts[i as usize].1) {
                (TypeDef::Float, Const::Float(bits)) => class(f32::from_bits(*bits)),
                // (All ones and the largest integer are no float's bits.)
                (TypeDef::Int(32), Const::Int(x)) if matches!(*x as u32, 0x7fff_ffff | 0xffff_ffff) => NUMBER,
                (TypeDef::Int(32), Const::Int(x)) => class(f32::from_bits(*x as u32)),
                _ => NUMBER,
            },
            _ => NUMBER,
        }
    }

    /// What instruction `i` can give, its operands being what `sets` says.
    fn class_made(&self, i: u32, sets: &[Set]) -> Set {
        let inst = &self.insts[i as usize];
        let of = |v: V| self.class_of(v, sets);
        let float = !matches!(self.types[inst.ty.0 as usize], TypeDef::Int(_));
        match &inst.op {
            Op::Bin(Bin::Mul, a, b) if float && a == b => each(of(*a)).fold(0, |s, x| s | number_product(x, x)),
            Op::Bin(Bin::Mul, a, b) if float => pairs(of(*a), of(*b), number_product),
            Op::Bin(Bin::Add, a, b) if float => add(of(*a), of(*b)),
            Op::Bin(Bin::Sub, a, b) if float => add(of(*a), neg(of(*b))),
            // (A float's division.)
            Op::Bin(Bin::SDiv, a, b) if float => pairs(of(*a), of(*b), div1),
            Op::Bin(op @ (Bin::And | Bin::Or | Bin::Xor), a, b) if !float => {
                let (v, k) = if self.int_k(*b).is_some() { (*a, *b) } else { (*b, *a) };
                match (op, self.int_k(k)) {
                    (Bin::And, Some((32, 0x7fff_ffff))) => magnitude(of(v)),
                    (Bin::Or, Some((32, 0x8000_0000))) => neg(magnitude(of(v))) | of(v) & NAN,
                    (Bin::Xor, Some((32, 0x8000_0000))) => neg(of(v)),
                    _ => NUMBER,
                }
            }
            Op::Cast(Cast::Bitcast, v) if self.classed(*v) => of(*v),
            Op::Cast(Cast::UiToFp, _) => PZ | PF,
            Op::Cast(Cast::SiToFp, _) => NF | PZ | PF,
            Op::Cast(Cast::FpExt, v) => of(*v),
            Op::Cast(Cast::FpTrunc, v) => each(of(*v)).fold(0, |s, x| s | if x & (NF | PF) != 0 { x | x << 1 & NZ | x >> 1 & PZ } else { x }),
            Op::Select(_, a, b) => {
                if float && let Some((x, y)) = self.legacy_product(i) {
                    return pairs(of(x), of(y), |x, y| if (x | y) & ZERO != 0 { PZ } else { number_product(x, y) });
                }
                of(*a) | of(*b)
            }
            Op::Phi(ways) => ways.iter().fold(0, |s, &(v, _)| s | of(v)),
            Op::Call(f, args) => {
                let name = self.funcs[*f as usize].name.as_str();
                let Some(name) = name.strip_prefix("dx.op.") else { return NUMBER };
                let code = args.first().and_then(|&a| self.int_value(a)).unwrap_or(-1);
                match (name.split('.').next().unwrap_or(""), args.as_slice()) {
                    ("unary", [_, x]) if float => unary(code, of(*x)),
                    ("binary", [_, a, b]) if float && (35..=36).contains(&code) => {
                        pairs(of(*a), of(*b), |x, y| least1(x, y, code == 35))
                    }
                    ("tertiary", [_, a, b, c]) if float && (46..=47).contains(&code) => {
                        let product = if a == b {
                            each(of(*a)).fold(0, |s, x| s | number_product(x, x))
                        } else {
                            pairs(of(*a), of(*b), number_product)
                        };
                        add(product, of(*c))
                    }
                    ("waveActiveOp" | "wavePrefixOp" | "waveReadLaneFirst" | "waveReadLaneAt" | "quadReadLaneAt" | "quadOp", [_, x, ..]) => of(*x),
                    _ => NUMBER,
                }
            }
            _ => NUMBER,
        }
    }

    /// Per instruction: what its value can be.
    fn classes(&self) -> Vec<Set> {
        let n = self.insts.len();
        let mut sets = vec![0; n];
        let mut readers = vec![Vec::new(); n];
        for (i, inst) in self.insts.iter().enumerate() {
            for_each_operand(&inst.op, |v| {
                if let V::Inst(j) = v {
                    readers[j as usize].push(i as u32);
                }
            });
        }
        // From nothing up: a loop's value is only what comes into it.
        let mut due: Vec<u32> = (0..n as u32).rev().collect();
        let mut queued = vec![true; n];
        while let Some(i) = due.pop() {
            queued[i as usize] = false;
            let made = sets[i as usize] | self.class_made(i, &sets);
            if made != sets[i as usize] {
                sets[i as usize] = made;
                for &r in &readers[i as usize] {
                    if !std::mem::replace(&mut queued[r as usize], true) {
                        due.push(r);
                    }
                }
            }
        }
        sets
    }

    /// Per instruction: whether something that reads its value, moved but not
    /// computed with, can tell the sign of its zero.
    fn signs_told(&self) -> Vec<bool> {
        let mut told = vec![false; self.insts.len()];
        let mut due = Vec::new();
        for inst in &self.insts {
            let float = !matches!(self.types[inst.ty.0 as usize], TypeDef::Int(_));
            let mut tell = |v: V| {
                if let V::Inst(i) = v
                    && !std::mem::replace(&mut told[i as usize], true)
                {
                    due.push(i);
                }
            };
            match &inst.op {
                Op::Bin(Bin::SDiv, _, b) if float => tell(*b),
                Op::Bin(..) if float => {}
                Op::Bin(Bin::And, _, k) if self.int_k(*k) == Some((32, 0x7fff_ffff)) => {}
                Op::Cmp(p, ..) if *p < pred::EQ => {}
                Op::Cast(..) | Op::Select(..) | Op::Phi(_) => {}
                Op::Call(f, args) => {
                    let name = self.funcs[*f as usize].name.as_str();
                    let name = name.strip_prefix("dx.op.").unwrap_or(name);
                    let deaf = match name.split('.').next().unwrap_or("") {
                        // Every float operation but rsqrt.
                        "unary" => float && args.first().and_then(|&a| self.int_value(a)) != Some(25),
                        "binary" | "tertiary" => float,
                        "legacyF32ToF16" | "isSpecialFloat" | "calculateLOD" => true,
                        n => n.starts_with("sample") || n.starts_with("textureGather") || n.starts_with("derivative"),
                    };
                    if !deaf {
                        args.iter().for_each(|&a| tell(a));
                    }
                }
                op => for_each_operand(op, tell),
            }
        }
        while let Some(i) = due.pop() {
            let mut tell = |v: V| {
                if let V::Inst(i) = v
                    && !std::mem::replace(&mut told[i as usize], true)
                {
                    due.push(i);
                }
            };
            match &self.insts[i as usize].op {
                Op::Cast(Cast::Bitcast | Cast::FpExt | Cast::FpTrunc, v) => tell(*v),
                Op::Select(_, a, b) => {
                    tell(*a);
                    tell(*b);
                }
                Op::Phi(ways) => ways.iter().for_each(|&(v, _)| tell(v)),
                _ => {}
            }
        }
        told
    }

    /// The factors a select's condition compares with 0, if that is all it does.
    fn zero_tested(&self, cond: V) -> Option<Vec<V>> {
        let V::Inst(i) = cond else { return None };
        match &self.insts[i as usize].op {
            Op::Bin(Bin::Or, a, b) => {
                let mut all = self.zero_tested(*a)?;
                all.extend(self.zero_tested(*b)?);
                Some(all)
            }
            &Op::Cmp(pred::OEQ, x, zero) if self.float_k(zero) == Some(0.0) => {
                let bare = |v: V| match v {
                    V::Inst(j) => match &self.insts[j as usize].op {
                        Op::Call(f, args)
                            if self.funcs[*f as usize].name == "dx.op.unary.f32"
                                && self.int_value(args[0]) == Some(6) =>
                        {
                            args[1]
                        }
                        _ => v,
                    },
                    _ => v,
                };
                if let V::Inst(j) = x
                    && let Op::Call(f, args) = &self.insts[j as usize].op
                    && self.funcs[*f as usize].name == "dx.op.binary.f32"
                    && self.int_value(args[0]) == Some(36)
                {
                    return Some(vec![bare(args[1]), bare(args[2])]);
                }
                Some(vec![bare(x)])
            }
            _ => None,
        }
    }

    /// The factors, where instruction `i` is the console's legacy multiply: their product, or 0
    /// where a test finds one of them 0.
    fn legacy_product(&self, i: u32) -> Option<(V, V)> {
        let Op::Select(cond, zero, V::Inst(product)) = self.insts[i as usize].op else { return None };
        let Op::Bin(Bin::Mul, a, b) = self.insts[product as usize].op else { return None };
        if !matches!(self.types[self.insts[i as usize].ty.0 as usize], TypeDef::Float)
            || self.float_k(zero).map(f32::to_bits) != Some(0)
        {
            return None;
        }
        // (Both tested, or known not to be 0.)
        let tested = self.zero_tested(cond)?;
        let covered = |v: V| tested.contains(&v) || self.float_k(v).is_some_and(|k| k != 0.0);
        let only = tested.iter().all(|v| *v == a || *v == b || self.float_k(*v).is_some_and(|k| k != 0.0));
        (only && covered(a) && covered(b)).then_some((a, b))
    }

    /// `v` before the casts to bits and back.
    fn bare(&self, mut v: V) -> V {
        while let V::Inst(i) = v
            && let Op::Cast(Cast::Bitcast, x) = self.insts[i as usize].op
        {
            v = x;
        }
        v
    }

    /// The instruction whose value `r` is, where it is `rsqrt(s)` and `s` a sum of products
    /// with a square of `v` among them and nothing negative: where it is infinite, `v` is 0.
    fn own_length(&self, r: V, v: V, sets: &[Set]) -> Option<u32> {
        let V::Inst(i) = self.bare(r) else { return None };
        let Op::Call(f, args) = &self.insts[i as usize].op else { return None };
        if self.funcs[*f as usize].name != "dx.op.unary.f32" || self.int_value(args[0]) != Some(25) {
            return None;
        }
        let v = self.bare(v);
        let mut due = vec![args[1]];
        let (mut found, mut steps) = (false, 0);
        while let Some(x) = due.pop() {
            steps += 1;
            if steps > 16 || self.class_of(x, sets) & (NI | NF | NAN) != 0 {
                return None;
            }
            let V::Inst(j) = self.bare(x) else { continue };
            let (a, b) = match &self.insts[j as usize].op {
                Op::Bin(Bin::Add, a, b) => {
                    due.extend([*a, *b]);
                    continue;
                }
                Op::Bin(Bin::Mul, a, b) => (*a, *b),
                Op::Call(f, args)
                    if self.funcs[*f as usize].name == "dx.op.tertiary.f32"
                        && matches!(self.int_value(args[0]), Some(46 | 47)) =>
                {
                    due.push(args[3]);
                    (args[1], args[2])
                }
                _ => continue,
            };
            found |= self.bare(a) == v && self.bare(b) == v;
        }
        found.then_some(i)
    }

    /// [`CLASSES`](super::CLASSES). Returns how many zero tests went, and how many stay.
    pub(super) fn drop_zero_tests(&mut self) -> (usize, usize) {
        let products: Vec<_> = (0..self.insts.len() as u32)
            .filter_map(|i| self.legacy_product(i).map(|(a, b)| (i, a, b)))
            .collect();
        if products.is_empty() {
            return (0, 0);
        }
        let sets = self.classes();
        let told = self.signs_told();
        let (mut went, mut lengths) = (0, FxHashMap::default());
        for &(i, a, b) in &products {
            let (x, y) = (self.class_of(a, &sets), self.class_of(b, &sets));
            let (a_wild, b_wild) = (x & WILD != 0 && y & ZERO != 0, y & WILD != 0 && x & ZERO != 0);
            let signs = |x: Set, y: Set| x & NZ != 0 && y & (PZ | PF) != 0 || x & PZ != 0 && y & (NZ | NF) != 0;
            let sign = told[i as usize] && (signs(x, y) || signs(y, x));
            let op = match (a_wild, b_wild, sign) {
                (false, false, false) => Op::Bin(Bin::Mul, a, b),
                (true, false, false) | (false, true, false) => {
                    let (wild, other) = if a_wild { (a, b) } else { (b, a) };
                    if let Some(root) = self.own_length(wild, other, &sets) {
                        let held = *lengths.entry(root).or_insert_with(|| self.length_or_zero(root));
                        Op::Bin(Bin::Mul, other, held)
                    } else {
                        self.test_only(i, other);
                        continue;
                    }
                }
                _ => continue,
            };
            self.insts[i as usize].op = op;
            went += 1;
        }
        if went > 0 {
            self.store_numbers();
        }
        (went, products.len() - went)
    }

    /// After `root`, `rsqrt(s)`: that, or 0 where `s` is 0.
    fn length_or_zero(&mut self, root: u32) -> V {
        let Op::Call(_, args) = &self.insts[root as usize].op else { unreachable!() };
        let sum = args[1];
        let (zero, flag) = (self.f32(0), self.int(1));
        let float = self.insts[root as usize].ty;
        let test = self.insts.len() as u32;
        self.insts.push(Inst { ty: flag, op: Op::Cmp(pred::OEQ, sum, zero) });
        self.insts.push(Inst { ty: float, op: Op::Select(V::Inst(test), zero, V::Inst(root)) });
        for block in &mut self.blocks {
            if let Some(at) = block.body.iter().position(|&i| i == root) {
                block.body.splice(at + 1..at + 1, [test, test + 1]);
                break;
            }
        }
        V::Inst(test + 1)
    }

    /// The legacy multiply `i` tests `factor` alone.
    fn test_only(&mut self, i: u32, factor: V) {
        let zero = self.f32(0);
        let Op::Select(V::Inst(test), ..) = self.insts[i as usize].op else { return };
        // (Read by this select only: the lowering makes one for each product.)
        if matches!(self.insts[test as usize].op, Op::Cmp(..)) {
            self.insts[test as usize].op = Op::Cmp(pred::OEQ, factor, zero);
        }
    }

    /// Floats computed here are stored, packed to halves and exported as 0 where they are NaN.
    fn store_numbers(&mut self) {
        let (zero, flag) = (self.f32(0), self.int(1));
        let mut held = FxHashMap::<V, V>::default();
        for b in 0..self.blocks.len() {
            let body = std::mem::take(&mut self.blocks[b].body);
            let mut out = Vec::with_capacity(body.len());
            held.clear();
            for i in body {
                let values: Vec<usize> = match &self.insts[i as usize].op {
                    Op::Call(f, args) => {
                        let name = self.funcs[*f as usize].name.as_str();
                        let name = name.strip_prefix("dx.op.").unwrap_or(name);
                        let stores = ["bufferStore", "rawBufferStore", "textureStore", "storeOutput", "storeVertexOutput", "storePrimitiveOutput", "legacyF32ToF16"];
                        if stores.iter().any(|s| name.starts_with(s)) {
                            (1..args.len()).filter(|&k| self.computed_float(args[k])).collect()
                        } else {
                            Vec::new()
                        }
                    }
                    _ => Vec::new(),
                };
                for k in values {
                    let Op::Call(_, args) = &self.insts[i as usize].op else { unreachable!() };
                    let given = args[k];
                    let number = match held.get(&given) {
                        Some(&v) => v,
                        None => {
                            let value = self.bare(given);
                            let (ty, float) = (self.type_of(given), self.type_of(value));
                            let at = self.insts.len() as u32;
                            self.insts.push(Inst { ty: flag, op: Op::Cmp(pred::UNO, value, value) });
                            self.insts.push(Inst { ty: float, op: Op::Select(V::Inst(at), zero, value) });
                            out.extend([at, at + 1]);
                            let mut v = V::Inst(at + 1);
                            if ty != float {
                                self.insts.push(Inst { ty, op: Op::Cast(Cast::Bitcast, v) });
                                out.push(at + 2);
                                v = V::Inst(at + 2);
                            }
                            held.insert(given, v);
                            v
                        }
                    };
                    if let Op::Call(_, args) = &mut self.insts[i as usize].op {
                        args[k] = number;
                    }
                }
                out.push(i);
            }
            self.blocks[b].body = out;
        }
    }

    /// Whether `v` is the bits of a float that arithmetic, or a choice or join, made.
    fn computed_float(&self, v: V) -> bool {
        let V::Inst(i) = self.bare(v) else { return false };
        let inst = &self.insts[i as usize];
        self.types[inst.ty.0 as usize] == TypeDef::Float
            && match &inst.op {
                Op::Bin(..) | Op::Select(..) | Op::Phi(_) => true,
                // (Saturate gives a number for every value.)
                Op::Call(f, args) => {
                    let name = self.funcs[*f as usize].name.as_str();
                    ["dx.op.unary.", "dx.op.binary.", "dx.op.tertiary."].iter().any(|p| name.starts_with(p))
                        && args.first().and_then(|&a| self.int_value(a)) != Some(7)
                }
                _ => false,
            }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::{Attr, Term, Ty};
    use super::*;

    /// Every operation gives a class the tables allow, for values of every class.
    #[test]
    fn the_tables_hold_what_the_operations_give() {
        let values = [
            f32::NEG_INFINITY, -8.0, -1.0, -0.3, -0.0, 0.0, 0.3, 1.0, 8.0, f32::INFINITY, f32::NAN,
        ];
        for a in values {
            let x = class(a);
            for (code, got) in [
                (6, a.abs()),
                (7, if a > 0.0 { a.min(1.0) } else { 0.0 }),
                (12, a.cos()),
                (13, a.sin()),
                (21, a.exp2()),
                (22, a - a.floor()),
                (23, a.log2()),
                (24, a.sqrt()),
                (25, 1.0 / a.sqrt()),
                (27, a.floor()),
                (28, a.ceil()),
            ] {
                assert!(unary(code, x) & class(got) != 0, "{code} of {a} gives {got}");
            }
            for b in values {
                let y = class(b);
                for (what, set, got) in [
                    ("*", pairs(x, y, mul1), a * b),
                    ("+", add(x, y), a + b),
                    ("-", add(x, neg(y)), a - b),
                    ("/", pairs(x, y, div1), a / b),
                    ("min", pairs(x, y, |x, y| least1(x, y, false)), a.min(b)),
                    ("max", pairs(x, y, |x, y| least1(x, y, true)), a.max(b)),
                ] {
                    assert!(set & class(got) != 0, "{a} {what} {b} gives {got}");
                }
            }
        }
    }

    struct Made {
        m: Module,
        unary: V,
        load: V,
        sink: V,
        float: Ty,
    }

    impl Made {
        fn new() -> Self {
            let mut m = Module::default();
            let (float, i32t, void) = (m.float(), m.int(32), m.void());
            let ty = m.func_ty(float, vec![i32t, float]);
            let unary = m.function("dx.op.unary.f32", ty, Some(Attr::ReadNone), false);
            let ty = m.func_ty(float, vec![i32t, i32t]);
            let load = m.function("dx.op.loadInput.f32", ty, Some(Attr::ReadNone), false);
            let ty = m.func_ty(void, vec![i32t, float]);
            let sink = m.function("dx.op.storeOutput.f32", ty, Some(Attr::NoUnwind), false);
            m.new_block();
            Self { m, unary, load, sink, float }
        }
        fn read(&mut self, at: u32) -> V {
            let (op, at) = (self.m.i32(4), self.m.i32(at));
            self.m.call(0, self.load, vec![op, at])
        }
        fn one(&mut self, code: u32, x: V) -> V {
            let op = self.m.i32(code);
            self.m.call(0, self.unary, vec![op, x])
        }
        fn legacy(&mut self, a: V, b: V) -> V {
            let zero = self.m.f32(0);
            let p = self.m.bin(0, Bin::Mul, a, b);
            let (x, y) = (self.m.cmp(0, pred::OEQ, a, zero), self.m.cmp(0, pred::OEQ, b, zero));
            let z = self.m.bin(0, Bin::Or, x, y);
            self.m.select(0, z, zero, p)
        }
        /// Stored after more arithmetic, which cannot tell a zero's sign.
        fn store(&mut self, v: V) {
            let (op, one) = (self.m.i32(5), self.m.f32(1.0f32.to_bits()));
            let v = self.m.bin(0, Bin::Add, v, one);
            self.m.call(0, self.sink, vec![op, v]);
        }
        fn done(mut self) -> (usize, usize) {
            self.m.terminate(0, Term::Ret);
            let _ = self.float;
            self.m.drop_zero_tests()
        }
    }

    #[test]
    fn the_test_goes_for_numbers_and_stays_for_a_reciprocal() {
        let mut k = Made::new();
        let (a, b) = (k.read(0), k.read(1));
        let p = k.legacy(a, b);
        k.store(p);
        assert_eq!(k.done(), (1, 0));
        let mut k = Made::new();
        let (a, b, one) = (k.read(0), k.read(1), k.m.f32(1.0f32.to_bits()));
        let r = k.m.bin(0, Bin::SDiv, one, b);
        let p = k.legacy(a, r);
        k.store(p);
        assert_eq!(k.done(), (0, 1));
    }

    #[test]
    fn a_root_of_what_is_never_zero_needs_no_test() {
        let mut k = Made::new();
        let (a, b, one) = (k.read(0), k.read(1), k.m.f32(1.0f32.to_bits()));
        let square = k.m.bin(0, Bin::Mul, b, b);
        let sum = k.m.bin(0, Bin::Add, square, one);
        let r = k.one(25, sum);
        let p = k.legacy(a, r);
        k.store(p);
        assert_eq!(k.done(), (1, 0));
    }

    /// `v * rsqrt(dot(v, v))`: the sum is tested, not each component; another factor is.
    #[test]
    fn a_vector_over_its_own_length_is_tested_once() {
        let mut k = Made::new();
        let (a, b, other) = (k.read(0), k.read(1), k.read(2));
        let (aa, bb) = (k.m.bin(0, Bin::Mul, a, a), k.m.bin(0, Bin::Mul, b, b));
        let sum = k.m.bin(0, Bin::Add, aa, bb);
        let r = k.one(25, sum);
        for v in [a, b, other] {
            let p = k.legacy(v, r);
            k.store(p);
        }
        assert_eq!(k.done(), (2, 1));
    }

    #[test]
    fn a_product_stored_as_it_is_keeps_its_plus_zero() {
        let mut k = Made::new();
        let (a, b) = (k.read(0), k.read(1));
        let p = k.legacy(a, b);
        let op = k.m.i32(5);
        k.m.call(0, k.sink, vec![op, p]);
        assert_eq!(k.done(), (0, 1));
    }

    #[test]
    fn what_a_changed_program_stores_is_never_nan() {
        let mut k = Made::new();
        let (a, b) = (k.read(0), k.read(1));
        let p = k.legacy(a, b);
        k.store(p);
        k.m.terminate(0, Term::Ret);
        k.m.drop_zero_tests();
        let &last = k.m.blocks[0].body.last().expect("the store");
        let Op::Call(_, args) = &k.m.insts[last as usize].op else { panic!("a store") };
        let V::Inst(v) = args[1] else { panic!("a value") };
        let Op::Select(V::Inst(test), zero, value) = k.m.insts[v as usize].op else { panic!("a choice") };
        assert_eq!(k.m.float_k(zero), Some(0.0));
        assert!(matches!(k.m.insts[test as usize].op, Op::Cmp(pred::UNO, x, y) if x == value && y == value));
    }
}
