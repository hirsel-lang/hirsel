extern fn hirsel_core_sha256_blocks(state: u64, data: u64, blocks: u64) noalloc
extern fn hirsel_core_secret_derive_hkdf_sha256(ctx: u64, key: u64, salt: u64, info: u64, len: u64, uses: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_secret_aead_seal(ctx: u64, key: u64, alg: u64, kind: u8, nonce: u64, handle: u64, seq: u64, aad: u64, src: u64, out: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_secret_aead_open(ctx: u64, key: u64, alg: u64, kind: u8, nonce: u64, handle: u64, seq: u64, aad: u64, src: u64, out: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_secret_key_share(ctx: u64, random: u64, group: u64, out: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_secret_offer_client(ctx: u64, group: u64, random: u64, out: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_secret_answer_server(ctx: u64, group: u64, peer: u64, random: u64, out: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_secret_finish_client(ctx: u64, offer: u64, peer: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_tls_derive(ctx: u64, handle: u64, n: u64, step: u64, transcript: u64, uses: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_schedule_sealer(ctx: u64, handle: u64, space: u64, domain: u64, floor: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_schedule_opener(ctx: u64, handle: u64, space: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_schedule_next_opener(ctx: u64, handle: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_schedule_header_mask(ctx: u64, handle: u64, space: u64, local: bool, site: u64) -> Reply noalloc
extern fn hirsel_core_packet_mask(ctx: u64, handle: u64, sample: u64, at: u64, out: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_packet_seal(ctx: u64, id: u64, seq: u64, buf: u64, start: u64, at: u64, extra: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_packet_open(ctx: u64, id: u64, domain: u64, seq: u64, buf: u64, start: u64, at: u64, extra: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_packet_open_into(ctx: u64, id: u64, domain: u64, seq: u64, buf: u64, start: u64, at: u64, extra: u64, out: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_media_drop(ctx: u64, handle: u64) noalloc
extern fn hirsel_core_schedule_tls13(ctx: u64, profile: u64, suite: u64, side: u64, share: u64, peer: u64, hash: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_schedule_tls13_pq(ctx: u64, profile: u64, suite: u64, side: u64, input: u64, hash: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_tls_handshake_psk(ctx: u64, profile: u64, suite: u64, side: u64, share: u64, peer: u64, hash: u64, early: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_schedule_quic_initial(ctx: u64, side: u64, dcid: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_schedule_import_traffic(ctx: u64, profile: u64, suite: u64, key: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_schedule_finished(ctx: u64, id: u64, side: u64, hash: u64, out: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_schedule_verify_finished(ctx: u64, id: u64, side: u64, hash: u64, input: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_schedule_application(ctx: u64, handle: u64, hash: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_tls_resumption_master(ctx: u64, handle: u64, hash: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_schedule_space_info(ctx: u64, handle: u64, space: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_schedule_key_update(ctx: u64, handle: u64, local: bool, site: u64) -> Reply noalloc
extern fn hirsel_core_secret_sign_key(ctx: u64, alg: u64, random: u64, uses: u64, out: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_secret_sign(ctx: u64, id: u64, alg: u64, random: u64, msg: u64, out: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_secret_sign_tls_server_verify(ctx: u64, id: u64, alg: u64, random: u64, hash: u64, out: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_secret_unwrap(ctx: u64, kek: u64, blob: u64, uses: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_secret_ticket_seal(ctx: u64, id: u64, psk: u64, scope: u64, meta: u64, out: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_secret_ticket_open(ctx: u64, id: u64, ticket: u64, scope: u64, meta: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_ed_verify(pk: u64, msg: u64, n: u64, sig: u64) -> u64 noalloc
struct Allocation { ptr: u64, requested: u64, available: u64 }
extern fn hirsel_core_limit_enter(ctx: u64, n: u64) -> Allocation noalloc
extern fn hirsel_core_limit_exit(ctx: u64) noalloc
extern fn hirsel_core_causes_take(ctx: u64) -> u64 noalloc
extern fn hirsel_core_causes_drop(head: u64) noalloc
extern fn hirsel_core_schedule_dtls12(ctx: u64, suite: u64, side: u64, epoch: u16, share: u64, peer: u64, client: u64, server: u64, hash: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_schedule_sealer_pair(ctx: u64, handle: u64, first: u64, second: u64, domain: u64, first_floor: u64, second_floor: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_schedule_srtp(ctx: u64, handle: u64, profile: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_schedule_import_srtp(ctx: u64, profile: u64, key: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_schedule_import_sframe(ctx: u64, suite: u64, key: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_schedule_sframe_sealer(ctx: u64, handle: u64, steps: u64, kid: u64, floor: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_schedule_sframe_opener(ctx: u64, handle: u64, ahead: u64, kid: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_schedule_sframe_ratchet(ctx: u64, handle: u64, steps: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_schedule_sframe_send_overlaps(ctx: u64, handle: u64, first: u64, count: u64, site: u64) -> Reply noalloc
