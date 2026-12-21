import Lean

set_option warningAsError true

namespace Git.Delta

abbrev Byte := Fin 256
abbrev Bytes := List Byte

inductive Size : Nat → Bytes → Nat → Prop where
  | last {bits} (b : Byte) (room : 0 < bits) (stop : b.val < 128) (fits : b.val < 2 ^ bits) :
      Size bits [b] b.val
  | more {bits rest high} (b : Byte) (cont : 128 ≤ b.val) (room : 7 < bits)
      (tail : Size (bits - 7) rest high) :
      Size bits (b :: rest) (b.val - 128 + 128 * high)

theorem sizeBound {bits bytes n} (s : Size bits bytes n) :
    n < 2 ^ bits ∧ 0 < bytes.length ∧ 7 * bytes.length ≤ bits + 6 := by
  induction s with
  | @last bits b room stop fits => exact ⟨fits, by simp, by
      simp only [List.length_cons, List.length_nil]
      omega⟩
  | @more bits rest high b cont room tail ih =>
    have pow : 2 ^ bits = 128 * 2 ^ (bits - 7) := by
      calc
        _ = 2 ^ (7 + (bits - 7)) := by rw [Nat.add_sub_of_le (by omega : 7 ≤ bits)]
        _ = _ := by rw [Nat.pow_add]
    simp only [List.length_cons]
    rw [pow]
    omega

/- A missing flag contributes a zero octet at the same place value. -/
inductive Field : Nat → Nat → Bytes → Nat → Prop where
  | done : Field 0 0 [] 0
  | absent {k mask bs n} (tail : Field k mask bs n) :
      Field (k+1) (2*mask) bs (256*n)
  | take {k mask bs n} (b : Byte) (tail : Field k mask bs n) :
      Field (k+1) (2*mask+1) (b :: bs) (b.val + 256*n)

theorem fieldBound {k mask bs n} (f : Field k mask bs n) :
    bs.length ≤ k ∧ mask < 2 ^ k ∧ n < 256 ^ k := by
  induction f with
  | done => decide
  | absent tail ih => simp only [Nat.pow_succ]; omega
  | take b tail ih => simp only [Nat.pow_succ, List.length_cons]; omega

def count (n : Nat) := if n = 0 then 65536 else n

inductive Op where
  | literal (data : Bytes)
  | copy (offset length : Nat)

def Op.emit (base : Bytes) : Op → Bytes
  | .literal data => data
  | .copy off n => (base.drop off).take n

inductive Decode (base : Bytes) : Bytes → Op → Prop where
  | literal (b : Byte) (data : Bytes) (pos : 0 < b.val) (small : b.val < 128)
      (complete : data.length = b.val) :
      Decode base (b :: data) (.literal data)
  | copy {om lm ob lb off raw} (b : Byte) (flags : b.val = 128 + om + 16 * lm)
      (offset : Field 4 om ob off) (length : Field 3 lm lb raw)
      (start : off ≤ base.length) (fits : count raw ≤ base.length - off) :
      Decode base (b :: (ob ++ lb)) (.copy off (count raw))

def Safe (base : Bytes) : Op → Prop
  | .literal data => data.length < 128
  | .copy off n => off < 2^32 ∧ n < 2^24 ∧ off + n ≤ base.length ∧
      (Op.emit base (.copy off n)).length = n

theorem stepBound {base input op} (d : Decode base input op) :
    Safe base op ∧ 0 < (op.emit base).length ∧ 0 < input.length ∧ input.length ≤ 128 := by
  cases d with
  | literal b data pos small complete =>
    simp only [Safe, Op.emit, List.length_cons]; omega
  | @copy om lm ob lb off raw b flags offset len start fits =>
    have range : off + count raw ≤ base.length := by
      simpa only [Nat.add_sub_of_le start] using Nat.add_le_add_left fits off
    have h := fieldBound offset
    have l := fieldBound len
    simp only [Safe, Op.emit, List.length_take, List.length_drop, Nat.min_eq_left fits,
      List.length_cons, List.length_append]
    refine ⟨⟨by omega, ?_, range, trivial⟩, ?_, by omega, by omega⟩ <;> unfold count <;> split <;> omega

inductive Run (base : Bytes) (target : Nat) : Bytes → List Op → Bytes → Prop where
  | empty : Run base target [] [] []
  | next {src ops out chunk op} (prefixRun : Run base target src ops out)
      (step : Decode base chunk op) (fits : (op.emit base).length ≤ target - out.length) :
      Run base target (src ++ chunk) (ops ++ [op]) (out ++ op.emit base)

theorem prefixBound {base target src ops out} (r : Run base target src ops out) :
    out.length ≤ target ∧ ops.length ≤ out.length ∧
    ops.length ≤ src.length ∧ src.length ≤ 128 * ops.length ∧
    ∀ op ∈ ops, Safe base op := by
  induction r with
  | empty => simp
  | next prefixRun step fits ih =>
    obtain ⟨safe, pos, read, bound⟩ := stepBound step
    simp only [List.length_append, List.length_cons, List.length_nil]
    refine ⟨by omega, by omega, by omega, by omega, ?_⟩
    intro x hx
    rcases List.mem_append.mp hx with prev | last
    · exact ih.2.2.2.2 x prev
    · exact List.mem_singleton.mp last ▸ safe

inductive Apply (base : Bytes) (cap : Nat) : Bytes → List Op → Bytes → Prop where
  | finish {a b target src ops out} (source : Size 64 a base.length)
      (result : Size 64 b target) (within : base.length ≤ cap) (allowed : target ≤ cap)
      (run : Run base target src ops out) (exactSize : out.length = target) :
      Apply base cap (a ++ b ++ src) ops out

theorem applied {base cap input ops out} (ok : Apply base cap input ops out) :
    base.length ≤ cap ∧ base.length < 2^64 ∧
    out.length ≤ cap ∧ out.length < 2^64 ∧ ops.length ≤ out.length ∧
    ops.length + 2 ≤ input.length ∧ input.length ≤ 20 + 128 * ops.length ∧
    ∀ op ∈ ops, Safe base op := by
  cases ok with
  | finish source result within allowed run exactSize =>
    have a := sizeBound source
    have b := sizeBound result
    have h := prefixBound run
    simp only [List.length_append]
    exact ⟨within, a.1, by omega, by omega, h.2.1, by omega, by omega, h.2.2.2.2⟩

end Git.Delta
