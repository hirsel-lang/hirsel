/-
  `request_cancel` (triggers.hirsel) runs `read_with_key`, then `withdraw`, then the extracted
  `mark_cancel`. `withdraw` (triggers-queue.hirsel) removes a queued item's slot from the
  client queue's `ready` table, through an ordered range scan the store model does not
  have, so it stays outside the model. Assumption Q1: `withdraw` writes only `ready`, never
  `rows` or `outcomes`, and fails only by propagating a store refusal (S4). Under Q1 this is
  `request_cancel`'s effect on rows and outcomes, which every Triggers theorem is about.
  KC4 runs it against the real `request_cancel` on the evaluator.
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
