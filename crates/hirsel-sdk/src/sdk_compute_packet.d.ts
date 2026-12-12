export type GrantRefusal = {tag:'Refused'; error:{kind:
  'WrongBinding'|'Expired'|'Revoked'|'Spent'|'InvalidGrant'|'IncompleteImport'}};

/** Separate traffic inputs for the local endpoint. The SDK consumes and erases both arrays. */
export interface PacketTraffic {send: Uint8Array; receive: Uint8Array}
export interface PacketGrant {
  /** Lowercase SHA-256 hex of the reservation's recipient seed. */
  readonly recipient: string;
  /** Exclusive expiry, in milliseconds since the Unix epoch. */
  readonly expiresAt: number;
  readonly signal?: AbortSignal;
  /** Authenticates and unwraps the grant. `seed` is borrowed until this call returns. */
  unwrap(seed: Uint8Array, signal: AbortSignal): Promise<PacketTraffic>;
}
/** Issues a grant for this authenticated session and carrier. The SDK erases `seed` on return. */
export type MintPacketGrant = (seed: Uint8Array, signal: AbortSignal) => Promise<PacketGrant>;
