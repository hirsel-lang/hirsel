use hirsel_core_ids::native_import::{self, Symbol};

/// The only operations on a live callback memory borrow (FFI-12).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub enum GuestOp {
    Size,
    Read,
    ReadInto,
    Write,
    LoadU32,
    LoadU64,
    StoreU32,
    StoreU64,
}

impl GuestOp {
    pub const ALL: [Self; 8] = [
        Self::Size,
        Self::Read,
        Self::ReadInto,
        Self::Write,
        Self::LoadU32,
        Self::LoadU64,
        Self::StoreU32,
        Self::StoreU64,
    ];

    pub fn symbol(self) -> Symbol {
        match self {
            Self::Size => native_import::hirsel_core_guest_size,
            Self::Read => native_import::hirsel_core_guest_read,
            Self::ReadInto => native_import::hirsel_core_guest_read_into,
            Self::Write => native_import::hirsel_core_guest_write,
            Self::LoadU32 => native_import::hirsel_core_load_u32,
            Self::LoadU64 => native_import::hirsel_core_load_u64,
            Self::StoreU32 => native_import::hirsel_core_store_u32,
            Self::StoreU64 => native_import::hirsel_core_store_u64,
        }
    }

    pub fn name(self) -> &'static str {
        self.symbol().name().strip_prefix("hirsel_core_").unwrap()
    }
}
