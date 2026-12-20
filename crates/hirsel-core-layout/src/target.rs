use crate::apple_records::{IOS, IOS_SIMULATOR, MACOS};

pub struct AppleRecord {
    pub triple: &'static str,
    pub macho_platform: u32,
    pub cpu: &'static str,
    pub macho_minos: u32,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, serde::Serialize)]
pub enum OutputKind {
    #[default]
    Executable,
    StaticLibrary,
    Module,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub enum Target {
    X86_64Linux,
    Aarch64Linux,
    Aarch64Darwin,
    Aarch64Ios,
    Aarch64IosSim,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub enum BuildTarget {
    Native(Target),
    Wasm32,
}

impl BuildTarget {
    pub const ALL: [Self; 6] = [
        Self::Native(Target::X86_64Linux),
        Self::Native(Target::Aarch64Linux),
        Self::Native(Target::Aarch64Darwin),
        Self::Native(Target::Aarch64Ios),
        Self::Native(Target::Aarch64IosSim),
        Self::Wasm32,
    ];

    pub const fn triple(self) -> &'static str {
        match self {
            Self::Native(target) => target.triple(),
            Self::Wasm32 => "wasm32-unknown-unknown",
        }
    }

    pub const fn layout_id(self) -> &'static str {
        match self {
            Self::Native(_) => "form-le64-v1",
            Self::Wasm32 => "form-wasm32-v1",
        }
    }

    pub const fn source_os(self) -> &'static str {
        match self {
            Self::Native(target) => match target.os() {
                Os::Linux => "Linux",
                Os::Macos => "Macos",
                Os::Ios => "Ios",
            },
            Self::Wasm32 => "Freestanding",
        }
    }

    pub const fn source_arch(self) -> &'static str {
        match self {
            Self::Native(target) => match target.arch() {
                Arch::X86_64 => "X86_64",
                Arch::Aarch64 => "Aarch64",
            },
            Self::Wasm32 => "Wasm32",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Arch {
    X86_64,
    Aarch64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Os {
    Linux,
    Macos,
    Ios,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ObjectFormat {
    Elf,
    MachO,
}

impl Target {
    pub const ALL: [Self; 5] = [
        Self::X86_64Linux,
        Self::Aarch64Linux,
        Self::Aarch64Darwin,
        Self::Aarch64Ios,
        Self::Aarch64IosSim,
    ];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub fn from_triple(triple: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|target| target.triple() == triple)
    }

    pub fn admits(self, output: OutputKind) -> Result<(), &'static str> {
        match (self, output) {
            (_, OutputKind::StaticLibrary)
            | (
                Self::X86_64Linux | Self::Aarch64Linux | Self::Aarch64Darwin,
                OutputKind::Executable | OutputKind::Module,
            ) => Ok(()),
            (Self::Aarch64Ios | Self::Aarch64IosSim, OutputKind::Module) => {
                Err("iOS requires prelinked images (docs/spec/packing.md PACK-5)")
            }
            (Self::Aarch64Ios | Self::Aarch64IosSim, OutputKind::Executable) => {
                Err("iOS executables require an Xcode-signed app bundle (docs/spec/embed.md)")
            }
        }
    }

    pub const fn triple(self) -> &'static str {
        match self {
            Self::X86_64Linux => "x86_64-unknown-linux-gnu",
            Self::Aarch64Linux => "aarch64-unknown-linux-gnu",
            Self::Aarch64Darwin => MACOS.triple,
            Self::Aarch64Ios => IOS.triple,
            Self::Aarch64IosSim => IOS_SIMULATOR.triple,
        }
    }

    pub const fn apple(self) -> Option<&'static AppleRecord> {
        match self {
            Self::X86_64Linux | Self::Aarch64Linux => None,
            Self::Aarch64Darwin => Some(&MACOS),
            Self::Aarch64Ios => Some(&IOS),
            Self::Aarch64IosSim => Some(&IOS_SIMULATOR),
        }
    }

    pub const fn arch(self) -> Arch {
        match self {
            Self::X86_64Linux => Arch::X86_64,
            Self::Aarch64Linux | Self::Aarch64Darwin | Self::Aarch64Ios | Self::Aarch64IosSim => {
                Arch::Aarch64
            }
        }
    }

    pub const fn os(self) -> Os {
        match self {
            Self::X86_64Linux | Self::Aarch64Linux => Os::Linux,
            Self::Aarch64Darwin => Os::Macos,
            Self::Aarch64Ios | Self::Aarch64IosSim => Os::Ios,
        }
    }

    pub const fn object_format(self) -> ObjectFormat {
        match self.os() {
            Os::Linux => ObjectFormat::Elf,
            Os::Macos | Os::Ios => ObjectFormat::MachO,
        }
    }

    pub const fn symbol_prefix(self) -> &'static str {
        match self.object_format() {
            ObjectFormat::Elf => "",
            ObjectFormat::MachO => "_",
        }
    }

    pub const fn cpu(self) -> &'static str {
        match self {
            Self::X86_64Linux => "x86-64",
            Self::Aarch64Linux => "generic",
            Self::Aarch64Darwin => MACOS.cpu,
            Self::Aarch64Ios => IOS.cpu,
            Self::Aarch64IosSim => IOS_SIMULATOR.cpu,
        }
    }
}
