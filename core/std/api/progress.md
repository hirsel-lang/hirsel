# Image progress

[API overview](../API.md) · [Source](../progress.hirsel) · [Client contract](../../../docs/spec/CLIENT-SPEC.md#2-ordered-publication)

Use one `std.progress.Book` per session scope. Start with `new()` at open,
Reset, transport loss or a change of scope. The caller resolves a round's
live queue handles to stable tokens and subscription instances to host handles
before calling `publish` once per validated batch. Pass all Complete handles,
including repairs when the round is absent. Use `forget` when an interest ends
or is restored. Only a live Complete establishes a proof.

`evidence` reports whether the image is due for repair and its proof for the
given token. `Through(None)` precedes position zero. `Through(Some(p))`
includes every decision through p. `Unattested` gives no information.
`undecided` seeds a queue that has never issued a position, including on
images waiting for repair. An issued prefix or a delivery version alone
cannot seed a proof.

Storage is bounded by the caller's admitted queues Q and live handles H.
Following images share one terminal map. Each due image holds at most one
earlier map, shared by images frozen at the same cut. No rounds or outcomes
are retained. Worst case space is O(H + Q × (1 + H)).
