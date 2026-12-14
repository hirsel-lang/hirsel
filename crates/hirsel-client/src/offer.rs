//! The record a connection offers in its Hello.

/// Runner refuses a `socket.max_frame` below this, so every Piece but the last carries at least
/// `PIECE_FRAME_FLOOR - PIECE_HEADER` record bytes.
const PIECE_FRAME_FLOOR: u64 = 41_248;
const PIECE_HEADER: u64 = 24;

/// The largest record whose frames, sent back to back, fit `room`: a record past the frame floor
/// may arrive as Pieces, each adding its header.
pub(crate) fn record_offer(room: u64) -> u64 {
    if room <= PIECE_FRAME_FLOOR {
        return room;
    }
    let full = room / PIECE_FRAME_FLOOR;
    PIECE_FRAME_FLOOR
        .max(full * (PIECE_FRAME_FLOOR - PIECE_HEADER))
        .max(room - PIECE_HEADER * (full + 1))
}
