use super::*;

/// Work limits for lowering source declarations. Published witnesses have a separate reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct SchemaLimits {
    nodes: usize,
    depth: usize,
}

impl SchemaLimits {
    pub const MAX_NODES: u64 = 65_536;
    pub const MAX_DEPTH: u64 = 64;

    pub fn new(nodes: u64, depth: u64) -> Result<Self, &'static str> {
        if !(1..=Self::MAX_NODES).contains(&nodes) {
            return Err("host.data.schema_nodes");
        }
        if !(1..=Self::MAX_DEPTH).contains(&depth) {
            return Err("host.data.schema_depth");
        }
        Ok(Self {
            nodes: nodes as usize,
            depth: depth as usize,
        })
    }

    pub fn nodes(self) -> usize {
        self.nodes
    }

    pub fn depth(self) -> usize {
        self.depth
    }
}

impl Default for SchemaLimits {
    fn default() -> Self {
        Self {
            nodes: Self::MAX_NODES as usize,
            depth: Self::MAX_DEPTH as usize,
        }
    }
}

impl Descriptor {
    pub fn from_parts(module: String, types: Vec<Nominal>) -> Result<Self, ReadFault> {
        if !matches!(types.first().map(|n| &n.body), Some(Body::Record(_))) {
            return Err(error(
                ErrorKind::Invalid("root must be a concrete record"),
                Span::default(),
            ));
        }
        let mut descriptor = Self {
            module,
            types,
            digest: String::new(),
            validation: None,
        };
        descriptor.digest = digest_hex(&descriptor.bytes());
        Ok(descriptor)
    }

    /// Reconstitute a descriptor emitted by the build-time lowerer. The bytes
    /// and digest are pinned by the consumer together in its binary.
    pub fn embedded(bytes: &'static [u8], digest: &'static str) -> Result<Self, ReadFault> {
        let invalid = || {
            error(
                ErrorKind::Invalid("invalid embedded descriptor"),
                Span::default(),
            )
        };
        if digest_hex(bytes) != digest {
            return Err(invalid());
        }
        let (version, module, types): (u8, String, Vec<Nominal>) =
            serde_json::from_slice(bytes).map_err(|_| invalid())?;
        if version != 1 || !matches!(types.first().map(|n| &n.body), Some(Body::Record(_))) {
            return Err(invalid());
        }
        Ok(Self {
            module,
            types,
            digest: digest.into(),
            validation: None,
        })
    }
}

fn digest_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
