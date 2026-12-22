import Lean

set_option warningAsError true

namespace WindowCredit

/- One receive window of `h2.engine`: the connection's, or one stream's.
   `recv` is what the peer may still send, `wire` the part of a charged frame
   not delivered yet, `delivered` what the application holds and `owed` what
   it has given back since the last WINDOW_UPDATE. `granted` counts every byte
   ever advertised and `charged` every byte ever received. -/
structure Window where
  recv : Nat
  wire : Nat := 0
  delivered : Nat := 0
  owed : Nat := 0
  granted : Nat
  charged : Nat := 0

def Window.fresh (size : Nat) : Window := { recv := size, granted := size }

def Window.held (w : Window) : Nat := w.wire + w.delivered

/- `conn_credit_due`. -/
def due (size : Nat) (w : Window) : Prop :=
  0 < w.owed ∧ min (size / 2) w.recv ≤ w.owed

/- `write_conn_credit` and the credit arm of `credit_stream`. -/
def Window.grant (w : Window) : Window :=
  { w with recv := w.recv + w.owed, owed := 0, granted := w.granted + w.owed }

inductive Step : Window → Window → Prop where
  /- `data_header` charges the whole frame, or fails the connection. -/
  | header {w} (n : Nat) (fits : n ≤ w.recv) :
      Step w { w with recv := w.recv - n, wire := w.wire + n, charged := w.charged + n }
  /- `data_chunk` hands bytes to the application. -/
  | deliver {w} (n : Nat) (some : n ≤ w.wire) :
      Step w { w with wire := w.wire - n, delivered := w.delivered + n }
  /- `credit_conn` for padding and for bytes no stream will read. -/
  | discard {w} (n : Nat) (some : n ≤ w.wire) :
      Step w { w with wire := w.wire - n, owed := w.owed + n }
  /- `consumed`, whose assertion is `some`. -/
  | consume {w} (n : Nat) (some : n ≤ w.delivered) :
      Step w { w with delivered := w.delivered - n, owed := w.owed + n }
  | grant {w} : Step w w.grant

inductive Reach (size : Nat) : Window → Prop where
  | start : Reach size (.fresh size)
  | step {a b} (r : Reach size a) (s : Step a b) : Reach size b

theorem conserved {size w} (r : Reach size w) :
    w.recv + w.wire + w.delivered + w.owed = size := by
  induction r with
  | start => simp [Window.fresh]
  | step _ s ih => cases s <;> simp [Window.grant] at * <;> omega

/- The application is never made to hold more than the window. -/
theorem memory_bounded {size w} (r : Reach size w) : w.held ≤ size := by
  have := conserved r
  simp [Window.held]; omega

/- Every byte advertised is spent, or can still be spent. A byte is credited
   once, however its stream ended. -/
theorem credited_once {size w} (r : Reach size w) : w.granted = w.charged + w.recv := by
  induction r with
  | start => simp [Window.fresh]
  | step _ s ih => cases s <;> simp [Window.grant] at * <;> omega

/- Advertised credit is never taken back. -/
theorem never_revoked {a b} (s : Step a b) : a.granted ≤ b.granted := by
  cases s <;> simp [Window.grant]

/- `write_credit` with room for its frames leaves nothing due. -/
theorem flush_settles (size : Nat) (w : Window) : ¬ due size w.grant := by
  simp [due, Window.grant]

/- With nothing due, the peer may send at least half of what nobody holds, so
   bytes held by some readers never stop the others. -/
theorem half_of_the_rest_is_open {size w} (r : Reach size w) (settled : ¬ due size w) :
    size - w.held ≤ 2 * w.recv + 1 := by
  have := conserved r
  simp [due, Window.held] at *
  omega

theorem no_zero_window_deadlock {size w} (r : Reach size w) (settled : ¬ due size w)
    (room : w.held < size) : 0 < w.recv := by
  have := conserved r
  simp [due, Window.held] at *
  omega

/- With everything read, more than half the window is open. -/
theorem idle_window_is_half_open {size w} (r : Reach size w) (settled : ¬ due size w)
    (idle : w.held = 0) (big : 0 < size) : size ≤ 2 * w.recv := by
  have := conserved r
  simp [due, Window.held] at *
  omega

/- Waiting for a fixed half of the window, as `h2` did before 4.3.2, can stop
   a connection whose readers hold little more than the other half. -/
def dueFixed (size : Nat) (w : Window) : Prop := 0 < w.owed ∧ size / 2 ≤ w.owed

theorem fixed_threshold_deadlocks :
    ∃ w, Reach 8 w ∧ ¬ dueFixed 8 w ∧ w.held < 8 ∧ w.recv = 0 := by
  refine ⟨_, .step (.step (.step .start (.header 8 (by decide))) (.deliver 8 (by decide)))
    (.consume 3 (by decide)), ?_, ?_, ?_⟩ <;> simp [dueFixed, Window.fresh, Window.held]

/- A connection and its streams. A byte a closed stream delivered is still
   the application's to give back, and then credits the connection alone. -/
def total : List Window → Nat
  | [] => 0
  | w :: ws => w.held + total ws

theorem open_streams_fit {size ws} (each : ∀ w ∈ ws, Reach size w) :
    total ws ≤ ws.length * size := by
  induction ws with
  | nil => simp [total]
  | cons w ws ih =>
    have head := memory_bounded (each w (by simp))
    have tail := ih fun x h => each x (by simp [h])
    simp [total, Nat.add_mul] at *
    omega

/- Readers that stop cannot take the whole connection while their stream
   windows leave part of it. -/
theorem stopped_readers_leave_room {size stream w ws}
    (conn : Reach size w) (settled : ¬ due size w)
    (stopped : ∀ s ∈ ws, Reach stream s) (all : w.held ≤ total ws)
    (spare : ws.length * stream < size) : 0 < w.recv := by
  have := open_streams_fit stopped
  exact no_zero_window_deadlock conn settled (by omega)

/- Runner's fixed limits: three readers may stop, and the fourth stream, or a
   new one, still has credit. -/
theorem runner_three_stopped {w ws}
    (conn : Reach 262144 w) (settled : ¬ due 262144 w)
    (stopped : ∀ s ∈ ws, Reach 65535 s) (all : w.held ≤ total ws)
    (three : ws.length ≤ 3) : 32768 ≤ w.recv := by
  have fit := open_streams_fit stopped
  have rest := half_of_the_rest_is_open conn settled
  have : ws.length * 65535 ≤ 3 * 65535 := Nat.mul_le_mul_right _ three
  omega

end WindowCredit

open Lean in
run_cmd do
  let allowed := #[`propext, `Classical.choice, `Quot.sound]
  let env ← getEnv
  for (name, info) in env.constants.map₂.toList do
    if info.isAxiom then throwError "unexpected axiom {name}"
    if let .thmInfo _ := info then
      for axiomName in ← collectAxioms name do
        unless allowed.contains axiomName do
          throwError "{name} depends on unexpected axiom {axiomName}"
