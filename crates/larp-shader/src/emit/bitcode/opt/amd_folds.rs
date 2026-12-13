//! (JLVI 0.6, vodka-rdna.) Clean-up passes over the translated code that run on AMD hosts
//! only ([`crate::emit::amd`]): ported from vodka-rdna (VGLALALA/vodka-rdna,
//! GPL-3.0-or-later) and iceboerg00/larp-amd. Not among the translator's sources: its text is
//! in an AMD host's key only (`crate::emit::amd::own_files`).

#[allow(unused_imports)]
use super::*;

impl Module {
    /// (vodka-rdna 6b35050, from iceboerg00/larp-amd 5414ec2, amd-4.7; AMD hosts only.) A
    /// branch on the negation of a condition goes on the condition, its two ways exchanged:
    /// `br (xor c, true), a, b` is `br c, b, a`. One instruction less where nothing else reads
    /// the negation.
    ///
    /// It is also the only form measured to hold on AMD's compiler (an RX 7800 XT, driver of
    /// December 2026): the shadow tile classifier (9991e29feaa26e3e) branched on
    /// `xor (icmp ne 0, phi), true` once the facts of its early exit had made a
    /// `select c, exit, true` the plain negation, and the scene lost its direct sunlight. The
    /// two forms compute the same for every input, so the host's compiler is what tells them
    /// apart.
    pub(super) fn branch_on_plain_conditions(&mut self) -> bool {
        let mut changed = false;
        for b in 0..self.blocks.len() {
            let Some(Term::CondBr(mut c, mut t, mut f)) = self.blocks[b].term else {
                continue;
            };
            if t == f {
                continue;
            }
            let mut plain = false;
            while let Some(x) = self.bool_not(c) {
                c = x;
                std::mem::swap(&mut t, &mut f);
                plain = true;
            }
            if plain {
                self.blocks[b].term = Some(Term::CondBr(c, t, f));
                changed = true;
            }
        }
        changed
    }

    /// (vodka-rdna 1d86ea3, from iceboerg00/larp-amd PR #1026; AMD hosts only.)
    /// [`FACTS`]: a test made again behind a join. The lowering joins a
    /// register's "not found" constant (`v_mov_b32 v, -1` ahead of a
    /// search the console code skips when a uniform test says so) with what
    /// the search found, asks whether the join is that constant, and the
    /// console code then makes the same test again on the "found" side
    /// (dd24ff46af3ae6ee: `count == 0` before each of two record searches).
    /// Every path to that second test has the first one's other outcome,
    /// but no branch dominates it, so [`FACTS`] cannot say so. AMD's D3D12
    /// compiler (RX 7900 XTX, 32.0.32029.2010; RDNA 3 and 3.5 by Radeon GPU
    /// Analyzer) takes such a second branch the wrong way: the program
    /// stores nothing. Run on AMD hosts only: once the test is folded,
    /// [`REUSE`] may give the code after a divergent loop a handle made in
    /// the loop's header, which WARP loses for the lanes that left early.
    ///
    /// A block of joins and at most a compare of one of them with an
    /// integer constant, its branch's condition, is passed by on each way
    /// in whose joined constant decides the branch: that way goes straight
    /// to the side taken. Only where it lets [`FACTS`] fold a test made
    /// again: the ways moved hold the opposite of what the ways left all
    /// hold (the nearest block above them, by single-way branches), and a
    /// branch on that same condition lies below the side not taken. Exact:
    /// the side taken has no joins, and the block's values are read
    /// nowhere but below its other side, which only the block leads to.
    /// Returns whether a way changed.
    pub(super) fn thread(&mut self) -> bool {
        if self.blocks.len() < 2 {
            return false;
        }
        let tree = self.dominator_tree();
        let mut number = vec![usize::MAX; self.blocks.len()];
        for (k, &b) in tree.order.iter().enumerate() {
            number[b] = k;
        }
        let dominates = |a: usize, mut x: usize| loop {
            if x == a {
                return true;
            }
            if x == 0 || number[x] == usize::MAX {
                return false;
            }
            x = tree.idom[x];
        };
        // The branches as the tree was made (a way moved below changes them).
        let terms: Vec<Option<Term>> = self.blocks.iter().map(|blk| blk.term).collect();
        // What the single-way branches above `x` say there (as [`FACTS`]
        // learns them, without what they were made of); none where a way
        // changed in this call (the tree is out of date there).
        let said = |x: usize, touched: &[bool]| {
            let mut held = Vec::new();
            let mut y = x;
            while number[y] != usize::MAX {
                if touched[y] {
                    return None;
                }
                if let [p] = tree.preds[y][..]
                    && let Some(Term::CondBr(c, t, f)) = terms[p]
                    && t != f
                {
                    if touched[p] {
                        return None;
                    }
                    held.push((c, y == t));
                }
                if y == 0 {
                    break;
                }
                y = tree.idom[y];
            }
            Some(held)
        };
        // The branching blocks by their condition, and the blocks that read
        // each instruction (a join reads at the end of the block its value
        // comes from).
        let mut branches: HashMap<V, Vec<usize>> = HashMap::new();
        let mut readers: HashMap<u32, Vec<usize>> = HashMap::new();
        for &b in &tree.order {
            let blk = &self.blocks[b];
            for &i in &blk.phis {
                if let Op::Phi(incoming) = &self.insts[i as usize].op {
                    for &(v, from) in incoming {
                        if let V::Inst(x) = v {
                            readers.entry(x).or_default().push(from);
                        }
                    }
                }
            }
            for &i in &blk.body {
                for_each_operand(&self.insts[i as usize].op, |v| {
                    if let V::Inst(x) = v {
                        readers.entry(x).or_default().push(b);
                    }
                });
            }
            if let Some(Term::CondBr(c, t, f)) = blk.term
                && t != f
            {
                branches.entry(c).or_default().push(b);
                if let V::Inst(x) = c {
                    readers.entry(x).or_default().push(b);
                }
            }
        }
        // Blocks whose ways changed in this call: the tree is out of date
        // there until the next.
        let mut touched = vec![false; self.blocks.len()];
        let mut changed = false;
        for &b in &tree.order {
            let Some(Term::CondBr(V::Inst(ci), t, f)) = self.blocks[b].term else {
                continue;
            };
            if t == f || t == b || f == b || touched[b] || touched[t] || touched[f] {
                continue;
            }
            // The join the branch is decided by, and the compare that decides it.
            let phis = &self.blocks[b].phis;
            let (join, cmp) = match (&self.blocks[b].body[..], &self.insts[ci as usize].op) {
                ([], _) if phis.contains(&ci) => (ci, None),
                ([only], &Op::Cmp(p, x, y))
                    if *only == ci && (pred::EQ..=pred::SLE).contains(&p) =>
                {
                    match (x, y) {
                        (V::Inst(j), k) if phis.contains(&j) && self.int_k(k).is_some() => {
                            (j, Some((p, k, false)))
                        }
                        (k, V::Inst(j)) if phis.contains(&j) && self.int_k(k).is_some() => {
                            (j, Some((p, k, true)))
                        }
                        _ => continue,
                    }
                }
                _ => continue,
            };
            let Op::Phi(incoming) = &self.insts[join as usize].op else {
                continue;
            };
            // The ways in whose constant decides the branch, all to one side.
            let mut moved: Vec<usize> = Vec::new();
            let mut sides = None;
            for &(v, from) in incoming {
                let Some((bits, x)) = self.int_k(v) else {
                    continue;
                };
                let holds = match cmp {
                    None => x != 0,
                    Some((p, k, swapped)) => {
                        let (_, y) = self.int_k(k).expect("a constant");
                        let (l, r) = if swapped { (y, x) } else { (x, y) };
                        let (sl, sr) = (signed(bits, l), signed(bits, r));
                        match p {
                            pred::EQ => l == r,
                            pred::NE => l != r,
                            pred::IUGT => l > r,
                            pred::IUGE => l >= r,
                            pred::IULT => l < r,
                            pred::IULE => l <= r,
                            pred::SGT => sl > sr,
                            pred::SGE => sl >= sr,
                            pred::SLT => sl < sr,
                            _ => sl <= sr,
                        }
                    }
                };
                let these = if holds { (t, f) } else { (f, t) };
                if from == b || touched[from] || *sides.get_or_insert(these) != these {
                    moved.clear();
                    break;
                }
                if !moved.contains(&from) {
                    moved.push(from);
                }
            }
            let Some((side, other)) = sides else { continue };
            let left: Vec<usize> = tree.preds[b]
                .iter()
                .copied()
                .filter(|p| !moved.contains(p))
                .collect();
            if moved.is_empty()
                || left.is_empty()
                || !self.blocks[side].phis.is_empty()
                || tree.preds[other][..] != [b]
            {
                continue;
            }
            // Exact: the block's values are read only here and below the side not taken.
            let own = phis.iter().copied().chain(std::iter::once(ci));
            if !own.into_iter().all(|i| {
                readers
                    .get(&i)
                    .is_none_or(|rs| rs.iter().all(|&r| r == b || dominates(other, r)))
            }) {
                continue;
            }
            // Worth it: a test the ways left all hold one way and the ways moved
            // the other, made again below the side not taken.
            let mut above = left[0];
            for &p in &left[1..] {
                let (mut x, mut y) = (above, p);
                while x != y {
                    while number[x] > number[y] {
                        x = tree.idom[x];
                    }
                    while number[y] > number[x] {
                        y = tree.idom[y];
                    }
                }
                above = x;
            }
            let Some(moved_said) = moved
                .iter()
                .map(|&from| said(from, &touched))
                .collect::<Option<Vec<_>>>()
            else {
                continue;
            };
            let again = said(above, &touched).is_some_and(|held| {
                held.into_iter().any(|(c, holds)| {
                    moved_said.iter().all(|s| s.contains(&(c, !holds)))
                        && branches
                            .get(&c)
                            .is_some_and(|bs| bs.iter().any(|&x| dominates(other, x)))
                })
            });
            if !again {
                continue;
            }
            for &from in &moved {
                let to = |s: usize| if s == b { side } else { s };
                self.blocks[from].term = match self.blocks[from].term {
                    Some(Term::Br(s)) => Some(Term::Br(to(s))),
                    Some(Term::CondBr(_, s1, s2)) if to(s1) == to(s2) => Some(Term::Br(to(s1))),
                    Some(Term::CondBr(c, s1, s2)) => Some(Term::CondBr(c, to(s1), to(s2))),
                    term => term,
                };
                touched[from] = true;
            }
            for k in 0..self.blocks[b].phis.len() {
                let p = self.blocks[b].phis[k];
                if let Op::Phi(incoming) = &mut self.insts[p as usize].op {
                    incoming.retain(|&(_, from)| !moved.contains(&from));
                }
            }
            touched[b] = true;
            touched[side] = true;
            touched[other] = true;
            changed = true;
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `br (xor (icmp eq x, 0), true), yes, no` and the blocks.
    fn negated_branch() -> (Module, V, [usize; 3]) {
        let mut m = Module::default();
        let i32t = m.int(32);
        let tid_ty = m.func_ty(i32t, vec![i32t, i32t]);
        let tid_fn = m.function("dx.op.threadId.i32", tid_ty, Some(Attr::ReadNone), false);
        let [entry, yes, no] = [(); 3].map(|_| m.new_block());
        let (op_tid, zero) = (m.i32(93), m.i32(0));
        let x = m.call(entry, tid_fn, vec![op_tid, zero]);
        let c = m.cmp(entry, pred::EQ, x, zero);
        let t = m.bool(true);
        let not = m.bin(entry, Bin::Xor, c, t);
        m.terminate(entry, Term::CondBr(not, yes, no));
        m.terminate(yes, Term::Ret);
        m.terminate(no, Term::Ret);
        (m, c, [entry, yes, no])
    }

    /// The negation goes, the ways exchanged; a branch already on a plain condition is left.
    #[test]
    fn a_branch_on_a_negation_goes_on_the_condition_with_its_ways_exchanged() {
        let (mut m, c, [entry, yes, no]) = negated_branch();
        assert!(m.branch_on_plain_conditions());
        assert!(matches!(m.blocks[entry].term, Some(Term::CondBr(v, t, f)) if v == c && t == no && f == yes));
        assert!(!m.branch_on_plain_conditions(), "nothing left to do");
    }

    /// The pass runs in `optimise` on an AMD host only: another host keeps the negated
    /// branch as it always had it.
    #[test]
    fn only_an_amd_host_runs_the_plain_condition_pass() {
        for amd in [false, true] {
            let (mut m, c, [entry, ..]) = negated_branch();
            crate::emit::lower::TEST_HOST_AMD.set(Some(amd));
            m.optimise(FOLD);
            crate::emit::lower::TEST_HOST_AMD.set(None);
            let plain = matches!(m.blocks[entry].term, Some(Term::CondBr(v, ..)) if v == c);
            assert_eq!(plain, amd, "amd {amd}: {:?}", m.blocks[entry].term);
        }
    }
}

#[cfg(test)]
mod thread_tests {
    use super::*;

    /// The shape of dd24ff46af3ae6ee's two record searches, cut down: `count == 0` skips
    /// the first search with "not found" (-1), the join of that with what it found is asked
    /// whether it is -1, and the "found" side tests `count == 0` again (or, without
    /// `second_on_same_test`, another value). Returns the module and the blocks (skip, body,
    /// work, exit).
    fn searches(second_on_same_test: bool) -> (Module, [usize; 4]) {
        let mut m = Module::default();
        let i32t = m.int(32);
        let tid_ty = m.func_ty(i32t, vec![i32t, i32t]);
        let tid_fn = m.function("dx.op.threadId.i32", tid_ty, Some(Attr::ReadNone), false);
        let void_ty = m.void();
        let barrier_ty = m.func_ty(void_ty, vec![i32t, i32t]);
        let barrier_fn = m.function("dx.op.barrier", barrier_ty, Some(Attr::NoUnwind), false);
        let [entry, skip, search, join, body, skip2, work, exit] = [(); 8].map(|_| m.new_block());
        let (op_tid, op_bar, zero, one, seven, none) =
            (m.i32(93), m.i32(80), m.i32(0), m.i32(1), m.i32(7), m.i32(u32::MAX));
        let count = m.call(entry, tid_fn, vec![op_tid, zero]);
        let empty = m.cmp(entry, pred::EQ, count, zero);
        m.terminate(entry, Term::CondBr(empty, skip, search));
        m.terminate(skip, Term::Br(join));
        let found = m.bin(search, Bin::Add, count, one);
        m.terminate(search, Term::Br(join));
        let record = m.phi(join, i32t);
        m.set_phi(record, vec![(none, skip), (found, search)]);
        let some = m.cmp(join, pred::NE, none, record);
        m.terminate(join, Term::CondBr(some, body, exit));
        let again = if second_on_same_test {
            empty
        } else {
            m.cmp(body, pred::EQ, count, seven)
        };
        m.bin(body, Bin::Add, record, one);
        m.terminate(body, Term::CondBr(again, skip2, work));
        m.terminate(skip2, Term::Br(exit));
        m.call(work, barrier_fn, vec![op_bar, one]);
        m.terminate(work, Term::Br(exit));
        m.terminate(exit, Term::Ret);
        (m, [skip, body, work, exit])
    }

    /// `searches(second_on_same_test)` optimised as on an AMD host or another.
    fn optimised(second_on_same_test: bool, amd: bool) -> (Module, [usize; 4]) {
        let (mut m, blocks) = searches(second_on_same_test);
        crate::emit::lower::TEST_HOST_AMD.set(Some(amd));
        m.optimise(FOLD | FACTS);
        crate::emit::lower::TEST_HOST_AMD.set(None);
        (m, blocks)
    }

    #[test]
    fn a_test_made_again_behind_a_not_found_join_is_folded_on_amd() {
        let (m, [skip, body, work, exit]) = optimised(true, true);
        assert!(
            matches!(m.blocks[skip].term, Some(Term::Br(to)) if to == exit),
            "the skip goes straight out"
        );
        // The second test goes the first one's other way, to `work`; JLVI's `simplify_cfg`
        // then merges `work` (one way in) into `body`: its call is there, `body` goes out.
        let folded = match m.blocks[body].term {
            Some(Term::Br(to)) if to == work => true,
            Some(Term::Br(to)) if to == exit => m.blocks[body].body.len() == 2 && m.blocks[work].term.is_none(),
            _ => false,
        };
        assert!(folded, "the second test is the first one's other outcome: {:?}", m.blocks[body].term);
    }

    #[test]
    fn other_hosts_keep_the_test_made_again() {
        let (m, [_, body, ..]) = optimised(true, false);
        assert!(matches!(m.blocks[body].term, Some(Term::CondBr(..))));
    }

    #[test]
    fn a_not_found_join_without_a_test_made_again_is_left_alone() {
        let (m, [skip, body, ..]) = optimised(false, true);
        let (unchanged, _) = searches(false);
        assert!(matches!(
            (m.blocks[skip].term, unchanged.blocks[skip].term),
            (Some(Term::Br(a)), Some(Term::Br(b))) if a == b
        ));
        assert!(matches!(m.blocks[body].term, Some(Term::CondBr(..))));
    }
}
