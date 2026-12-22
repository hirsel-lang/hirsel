/-
  `request_cancel` (triggers.hirsel) runs `read_with_key`, then the extracted `mark_cancel`,
  then `withdraw` for a waiting queued item. `withdraw` (triggers-queue.hirsel) removes the
  item's slot from the client queue's `ready` table and runs `settle_marker`, which scans
  that table in order. The store model has no such scan, so `withdraw` stays outside it.
  `release_turn` also ends with `settle_marker`; the model has the rest of it as
  `store.deleteHeld`. Assumption Q1: `withdraw` writes only `ready` and `turns`,
  `settle_marker` after a released turn writes only `ready`, and both fail only by
  propagating a store refusal (S4). Under Q1 these are the effects of `request_cancel` and
  `consume_row` on rows and outcomes, which every Triggers theorem is about.
  KC4 runs `request_cancel` against the real one on the evaluator.
-/
import Generated.Triggers

namespace runner.triggers
open Hirsel

def Id.key (id : Id) : TriggerKey :=
  ⟨⟨id.store_hi, id.store_lo, id.branch⟩, id.version, id.index⟩

def TriggerKey.id (key : TriggerKey) : Id :=
  ⟨key.origin.store_hi, key.origin.store_lo, key.origin.branch, key.version, key.index⟩

def request_cancel (t : Tables) (id : Id) : Prog (store.Tx Tables.Data) Error Unit := do
  let (key, row) ← read_with_key t id
  mark_cancel t key row

end runner.triggers
