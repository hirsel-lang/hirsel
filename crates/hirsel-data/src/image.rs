pub struct BlockImage {
    pub bytes: Vec<u8>,
    pub align: u64,
    pub charge: u64,
    pub graph: bool,
    pub parent: Option<(usize, usize)>,
    pub address: u64,
}

#[derive(Default)]
pub struct Image {
    pub blocks: Vec<BlockImage>,
}
