# Presence

`Presence[T]` is the type of a record field that tells a key left out of a JSON
object from an explicit `null`. Its cases are `Absent`, `Null` and `Value(T)`.
[JSON for codec types](json.md#json-for-codec-types) shows a patch record and
states what each format reads and writes.

A Presence is `codec` only as the type of a field of a `codec` record, directly
or through a type parameter or an alias. The checker refuses it as a list
element, a map key or value, a tuple part, a sum payload, the type of an Option
and the type passed to `codec.of` or `json.typed`: none of these can be left
out. It also refuses `Presence[Option[T]]`, `Presence[Presence[T]]` and
`Presence[()]`, where `null` would have two readings.

The binary codec writes a Presence as the sum it is: a `u32` tag, 0 for Absent,
1 for Null and 2 for Value, then the value. Its schema and fingerprint are
those of a sum with the definition path `std.presence.Presence`, and the field's
schema records the default Absent.

- Data stored before a Presence field was added reads the field as Absent.
- A stored `Option[T]` field cannot be read as `Presence[T]`, or the other way:
  the schema change is refused with `TypeChanged`. A stored None does not say
  whether the key was missing or null.
- `std.show` prints the case, `name: Absent`.
- Typed HDATA refuses a type that holds a Presence. A path or query parameter of
  an HTTP operation cannot be one, and the operation is refused when bound.
