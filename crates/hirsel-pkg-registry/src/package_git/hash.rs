use std::fmt;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Format {
    Sha1,
    Sha256,
}

impl Format {
    pub fn of_rev(rev: &str) -> Option<Self> {
        match rev.len() {
            40 => Some(Self::Sha1),
            64 => Some(Self::Sha256),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Sha1 => "sha1",
            Self::Sha256 => "sha256",
        }
    }

    pub fn len(self) -> usize {
        match self {
            Self::Sha1 => 20,
            Self::Sha256 => 32,
        }
    }
}

#[derive(Clone, Copy, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Oid {
    bytes: [u8; 32],
    len: u8,
}

impl Oid {
    pub fn from_bytes(bytes: &[u8]) -> Self {
        let mut id = Self {
            bytes: [0; 32],
            len: bytes.len() as u8,
        };
        id.bytes[..bytes.len()].copy_from_slice(bytes);
        id
    }

    pub fn parse(text: &str) -> Option<Self> {
        if Format::of_rev(text).is_none()
            || !text
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return None;
        }
        let bytes: Vec<u8> = (0..text.len() / 2)
            .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
            .collect();
        Some(Self::from_bytes(&bytes))
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.len as usize]
    }
}

impl fmt::Display for Oid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in self.as_bytes() {
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

impl fmt::Debug for Oid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

pub enum Hasher {
    Sha1(Box<sha1_checked::Sha1>),
    Sha256(sha2::Sha256),
}

pub struct Collision(pub Oid);

impl Hasher {
    pub fn new(format: Format) -> Self {
        use sha2::Digest;
        match format {
            Format::Sha1 => Self::Sha1(Box::default()),
            Format::Sha256 => Self::Sha256(sha2::Sha256::new()),
        }
    }

    pub fn object(format: Format, kind: &str, size: u64) -> Self {
        let mut hasher = Self::new(format);
        hasher.update(format!("{kind} {size}\0").as_bytes());
        hasher
    }

    pub fn update(&mut self, bytes: &[u8]) {
        match self {
            Self::Sha1(hash) => sha1_checked::Digest::update(hash.as_mut(), bytes),
            Self::Sha256(hash) => sha2::Digest::update(hash, bytes),
        }
    }

    pub fn finish(self) -> Result<Oid, Collision> {
        match self {
            Self::Sha1(hash) => {
                let result = hash.try_finalize();
                let id = Oid::from_bytes(result.hash().as_slice());
                if result.has_collision() {
                    Err(Collision(id))
                } else {
                    Ok(id)
                }
            }
            Self::Sha256(hash) => Ok(Oid::from_bytes(sha2::Digest::finalize(hash).as_slice())),
        }
    }
}

pub fn object_id(format: Format, kind: &str, bytes: &[u8]) -> Result<Oid, Collision> {
    let mut hasher = Hasher::object(format, kind, bytes.len() as u64);
    hasher.update(bytes);
    hasher.finish()
}
