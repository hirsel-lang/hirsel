use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::host::platform_image::{self, PlatformImage};

/// A session's platform host: an explicit program, or the host embedded in this
/// executable, resolved once per session and shared by every supervisor that starts it,
/// restarts included. The last holder's drop releases the embedded image.
#[derive(Clone)]
pub(crate) enum PlatformHost {
    Program(PathBuf),
    Embedded(Arc<PlatformImage>),
}

impl From<PathBuf> for PlatformHost {
    fn from(program: PathBuf) -> Self {
        Self::Program(program)
    }
}

impl PlatformHost {
    /// The explicit `program`, or else the embedded host, which is `None` when this
    /// executable has no host section.
    pub(crate) fn resolve(program: Option<&Path>) -> io::Result<Option<Self>> {
        Ok(match program {
            Some(program) => Some(Self::Program(std::path::absolute(program)?)),
            None => platform_image::stage()?.map(|image| Self::Embedded(Arc::new(image))),
        })
    }

    /// The program a child command names.
    pub(crate) fn program(&self) -> &Path {
        match self {
            Self::Program(program) => program,
            Self::Embedded(image) => image.program(),
        }
    }
}
