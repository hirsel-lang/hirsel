#[derive(Default)]
pub(super) struct ForkObservation {
    pub(super) image: u8,
    pub(super) synced: bool,
}

pub(super) fn fork_frame_start(frames: &[u8]) -> Option<usize> {
    let mut offset = 0;
    while frames.len() - offset >= 16 {
        let frames = &frames[offset..];
        let kind = u16::from_le_bytes(frames[..2].try_into().unwrap());
        let len = u32::from_le_bytes(frames[4..8].try_into().unwrap()) as usize;
        let payload = frames.get(16..16 + len)?;
        if kind == 0x0013 {
            assert_eq!(frames[2..4], [1, 0]);
            let fields = b"\x01\0\0\0\0\0\0\0\x02\0\0\0\0\0\0\0\x04\0beta";
            let watermark = payload.strip_prefix(fields).expect("journal FORK fields");
            let schema_pages = 2;
            let pack_list_pages = 1;
            let put_height = 2;
            let put_reservation = 6 * put_height + 2;
            let next_stamp: u64 = 1 + schema_pages + pack_list_pages + put_reservation;
            assert_eq!(
                watermark,
                next_stamp.to_le_bytes(),
                "journal FORK watermark"
            );
            return Some(offset);
        }
        offset += 16 + len;
    }
    None
}
