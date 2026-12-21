import CheckedIR.Sym

/-!
Closing the arithmetic goals left after `sym_compute`.

`sym_eval` rewrites `evalBody b fuel args extra` to the computed decision tree of `b`,
turns every branch condition and result into `Nat` arithmetic modulo `2^64`, splits
every branch, and closes each leaf with `omega`. Terms `2 ^ e` with a symbolic exponent
are treated as `omega` atoms together with the facts the leaf needs about them:
positivity, the bound `2 ^ e < 2 ^ 64` when `e < 64` follows from the hypotheses, and
equality of two atoms whose exponents `omega` proves equal. No step is specific to one
body; a leaf that these steps cannot close stays an unsolved goal.
-/

namespace CheckedIR
namespace Sym

theorem allOnes_shiftRight {k : Nat} (hk : k ≤ 64) :
    18446744073709551615 >>> k = 2 ^ (64 - k) - 1 := by
  rw [Nat.shiftRight_eq_div_pow]
  have hsplit : 2 ^ 64 = 2 ^ (64 - k) * 2 ^ k := by
    rw [← Nat.pow_add]; congr 1; omega
  have hpos : 0 < 2 ^ k := Nat.two_pow_pos k
  have h : 18446744073709551615 = (2 ^ (64 - k) - 1) * 2 ^ k + (2 ^ k - 1) := by
    have h64 : (18446744073709551615 : Nat) = 2 ^ 64 - 1 := by decide
    rw [h64, hsplit, Nat.sub_one_mul]
    have : 2 ^ k ≤ 2 ^ (64 - k) * 2 ^ k :=
      Nat.le_mul_of_pos_left _ (Nat.two_pow_pos _)
    omega
  rw [h, Nat.add_comm, Nat.add_mul_div_right _ _ hpos, Nat.div_eq_of_lt (by omega), Nat.zero_add]

/-- `⌊log₂ n⌋` by structural recursion, so `decide` evaluates it on literals. -/
def log2Lit : Nat → Nat → Nat
  | 0, _ => 0
  | fuel + 1, n => if n ≤ 1 then 0 else log2Lit fuel (n / 2) + 1

/-- A literal low-bit mask `m = 2^k - 1` is a remainder; `decide` checks the side condition. -/
theorem and_lit_mask {x m : Nat} (h : m + 1 = 2 ^ log2Lit 64 (m + 1)) :
    x &&& m = x % (m + 1) := by
  have := Nat.and_two_pow_sub_one_eq_mod x (log2Lit 64 (m + 1))
  rw [← h, Nat.add_sub_cancel] at this
  exact this

theorem two_pow_of_eq_succ {x y : Nat} (h : y = x + 1) : 2 ^ y = 2 ^ x * 2 := by
  subst h; exact Nat.pow_succ 2 x

/-- `decide_eq_true_eq` for any decision procedure, including one whose instance still
mentions unreduced terms (simp does not rewrite instance arguments). -/
theorem decide_any_eq_true {p : Prop} (d : Decidable p) : (@decide p d = true) = p := by
  cases d <;> simp_all

theorem decide_any_eq_false {p : Prop} (d : Decidable p) : (@decide p d = false) = ¬p := by
  cases d <;> simp_all

open Lean Meta Elab Tactic

private def pow2Exponents (e : Expr) (acc : Array Expr) : Array Expr :=
  if e.hasLooseBVars then acc else
  let acc :=
    if e.isAppOfArity ``HPow.hPow 6 && e.getArg! 0 == mkConst ``Nat &&
        (e.getArg! 4).nat? == some 2 && (e.getArg! 5).nat?.isNone &&
        (e.getArg! 5).rawNatLit?.isNone && !acc.contains (e.getArg! 5) then
      acc.push (e.getArg! 5)
    else acc
  match e with
  | .app f a => pow2Exponents a (pow2Exponents f acc)
  | .mdata _ b => pow2Exponents b acc
  | _ => acc

/-- Adds the facts `omega` needs about each `2 ^ e` atom in the goal and hypotheses. -/
elab "pow2_facts" : tactic => withMainContext do
  let mut exps : Array Expr := #[]
  for d in ← getLCtx do
    if !d.isImplementationDetail then
      exps := pow2Exponents (← instantiateMVars d.type) exps
  exps := pow2Exponents (← instantiateMVars (← getMainTarget)) exps
  for e in exps do
    let s ← Term.exprToSyntax e
    evalTactic (← `(tactic| have := Nat.two_pow_pos $s))
    let lt ← `(term| Nat.pow_lt_pow_right (by decide) (show $s < 64 by omega))
    evalTactic (← `(tactic| try have : 2 ^ $s < 18446744073709551616 := $lt))
    let le ← `(term| Nat.pow_le_pow_right (by decide) (show $s ≤ 63 by omega))
    evalTactic (← `(tactic| try have : 2 ^ $s ≤ 9223372036854775808 := $le))
    let e64 ← `(term| congrArg (fun x => 2 ^ x) (show $s = 64 by omega))
    evalTactic (← `(tactic| try have : 2 ^ $s = 2 ^ 64 := $e64))
    let e0 ← `(term| congrArg (fun x => 2 ^ x) (show $s = 0 by omega))
    evalTactic (← `(tactic| try have : 2 ^ $s = 2 ^ 0 := $e0))
  for i in [0:exps.size] do
    for j in [i+1:exps.size] do
      let a ← Term.exprToSyntax exps[i]!
      let b ← Term.exprToSyntax exps[j]!
      let eq ← `(term| congrArg (fun x => 2 ^ x) (show $a = $b by omega))
      evalTactic (← `(tactic| try have : 2 ^ $a = 2 ^ $b := $eq))
      for (x, y) in [(a, b), (b, a)] do
        let succ ← `(term| two_pow_of_eq_succ (show $y = $x + 1 by omega))
        evalTactic (← `(tactic| try have : 2 ^ $y = 2 ^ $x * 2 := $succ))

/-- Case-splits on the condition of the outermost `if` in the goal, or else in a hypothesis,
and reduces it in both cases; cheaper than `split` on large goals because nothing is
generalized. -/
elab "sym_split" : tactic => withMainContext do
  let isIte (e : Expr) := e.isAppOfArity ``ite 5 && !e.hasLooseBVars
  let mut found := (← instantiateMVars (← getMainTarget)).find? isIte
  for d in ← getLCtx do
    if found.isNone && !d.isImplementationDetail then
      found := (← instantiateMVars d.type).find? isIte
  let some e := found | throwError "sym_split: no `if` in the goal or hypotheses"
  let mut holders : Array FVarId := #[]
  for d in ← getLCtx do
    if !d.isImplementationDetail && ((← instantiateMVars d.type).find? (· == e)).isSome then
      holders := holders.push d.fvarId
  let (_, g) ← (← getMainGoal).revert holders
  replaceMainGoal [g]
  withMainContext do
    let cond := e.getArg! 1
    let c ← Term.exprToSyntax cond
    -- `hc : a = b` with `a` inside `b` would rewrite `a` forever as a simp lemma
    -- (`x = (x - y) % 2 ^ 64`), so that branch rewrites the condition itself to `True`.
    let loops := cond.isAppOfArity ``Eq 3 &&
      ((cond.getArg! 2).find? (· == cond.getArg! 1)).isSome
    if loops then
      let hc : Ident := ⟨← `(hc)⟩
      evalTactic (← `(tactic| by_cases $hc:ident : $c))
      let [pos, neg] ← getGoals | throwError "sym_split: expected two cases"
      setGoals [pos]
      evalTactic (← `(tactic| set_option linter.unusedSimpArgs false in
        (simp only [eq_true $hc:ident, ↓reduceIte, not_false_eq_true, imp_self, true_implies,
          false_implies, not_true_eq_false] <;> intros)))
      let posGoals ← getGoals
      setGoals [neg]
      evalTactic (← `(tactic| set_option linter.unusedSimpArgs false in
        (simp only [$hc:ident, ↓reduceIte, not_false_eq_true, imp_self, true_implies,
          false_implies, not_true_eq_false] <;> intros)))
      setGoals (posGoals ++ (← getGoals))
    else
      evalTactic (← `(tactic| set_option linter.unusedSimpArgs false in
        (by_cases hc : $c <;> simp only [hc, ↓reduceIte, not_false_eq_true, imp_self,
          true_implies, false_implies, not_true_eq_false] <;> intros)))

-- A `u64` subtraction compared with its own operand (`balance == balance - held`).
example (a b : Nat) : (if a = (a - b) % 18446744073709551616 then 1 else 1 : Nat) = 1 := by
  sym_split

/-- Adds `x.toNat < 2 ^ 64` for every `UInt64` in the local context. -/
elab "uint64_bounds" : tactic => withMainContext do
  for d in ← getLCtx do
    if !d.isImplementationDetail && (← instantiateMVars d.type) == mkConst ``UInt64 then
      let s ← Term.exprToSyntax d.toExpr
      let lt ← `(term| UInt64.toNat_lt_size $s)
      evalTactic (← `(tactic| have : UInt64.toNat $s < 18446744073709551616 := $lt))

/-- Closes one branch of a computed tree: everything as `Nat` modulo `2 ^ 64`, then `omega`. -/
macro "sym_leaf" : tactic => `(tactic| set_option linter.unusedSimpArgs false in (
  (try simp_all only [Outcome.returned.injEq, List.cons.injEq, and_true, reduceCtorEq,
    ← UInt64.toNat_inj, UInt64.toNat_ofNat', UInt64.le_iff_toNat_le, UInt64.lt_iff_toNat_lt,
    Nat.reducePow, Nat.reduceMod, UInt64.reduceToNat, Nat.shiftLeft_eq, Nat.one_mul,
    UInt64.toNat_and, UInt64.toNat_or, UInt64.toNat_xor,
    ge_iff_le, decide_any_eq_true, decide_any_eq_false, not_true_eq_false, not_false_eq_true,
    Decidable.not_not, Bool.false_eq_true, Nat.reduceBEq, Nat.reduceBNe]) <;>
  (try simp (disch := omega) only [allOnes_shiftRight, Nat.sub_sub_self, Nat.mod_eq_of_lt] at *) <;>
  (try simp (disch := decide) only [and_lit_mask, Nat.shiftRight_eq_div_pow, Nat.reducePow,
    Nat.reduceAdd] at *) <;>
  first
    | omega
    | (pow2_facts; (try simp only [Nat.reducePow, Nat.pow_zero] at *); omega)
    | (simp_all; done)
    | (simp_all <;> pow2_facts <;> (try simp only [Nat.reducePow, Nat.pow_zero] at *) <;> omega)))

/-- Proves `evalBody b fuel args extra = r` for a closed body `b` by computing its decision
tree and closing every branch with `sym_leaf`. -/
macro "sym_eval" : tactic => `(tactic| set_option linter.unusedSimpArgs false in (
  rw [evalBody_eq_symBody]
  simp only [List.length_cons, List.length_nil]
  sym_compute
  simp only [Tree.denote, Cond.holds, Term.eval, binVal, List.getD,
    List.getElem?_cons_zero, List.getElem?_cons_succ, Option.getD_some, List.map]
  simp only [binOk, cmpHold]
  uint64_bounds
  simp only [IntTy.unsignedMax, IntTy.width, beq_iff_eq, bne_iff_ne, Bool.not_eq_true',
    decide_any_eq_true, decide_any_eq_false, ← UInt64.toNat_inj, UInt64.toNat_ofNat', UInt64.le_iff_toNat_le,
    UInt64.lt_iff_toNat_lt, Nat.reducePow, ne_eq, UInt64.reduceToNat] at *
  repeat' sym_split
  all_goals sym_leaf))

end Sym
end CheckedIR
