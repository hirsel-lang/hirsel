use serde::Serialize;

macro_rules! refusal_codes {
    ($( $(#[$meta:meta])* $variant:ident => $wire:literal, )*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
        #[serde(rename_all = "snake_case")]
        pub enum RefusalCode {
            $( $(#[$meta])* $variant, )*
        }

        impl RefusalCode {
            #[cfg(test)]
            pub(crate) const ALL: &'static [Self] = &[
                $( Self::$variant, )*
            ];

            pub const fn as_str(self) -> &'static str {
                match self {
                    $( Self::$variant => $wire, )*
                }
            }

        }
    };
}

refusal_codes! {
    GuestFailed => "guest_failed",
    ExecutionFailed => "execution_failed",
    ReplayRefused => "replay_refused",
    ReleaseMismatch => "release_mismatch",
    CredentialsRequired => "credentials_required",
    NeedsFlag => "needs_flag",
    RegistryBusy => "registry_busy",
    RegistryTrust => "registry_trust",
    InvalidInput => "invalid_input",
    Unavailable => "unavailable",
    ObjectStoreUnavailable => "object_store_unavailable",
    Busy => "busy",
    Conflict => "conflict",
    Denied => "denied",
    Held => "held",
    Full => "full",
    Exhausted => "exhausted",
    Interrupted => "interrupted",
    Deadline => "deadline",
    InvalidReply => "invalid_reply",
    FrameTooLarge => "frame_too_large",
    IntegrityFailure => "integrity_failure",
    StaleInstall => "stale_install",
    ExternallyManaged => "externally_managed",
    UnownedPrefix => "unowned_prefix",
    UnsupportedHost => "unsupported_host",
    SmokeFailed => "smoke_failed",
    NoSpace => "no_space",
    Filesystem => "filesystem",
    ReleaseMissing => "release_missing",
    UpgradeAvailable => "upgrade_available",
    UnsupportedInlineToolchain => "unsupported_inline_toolchain",
    Protocol => "protocol",
    UnknownRequest => "unknown_request",
    UnknownGroup => "unknown_group",
    UnknownActivation => "unknown_activation",
    InvalidRetention => "invalid_retention",
    RegistrationMismatch => "registration_mismatch",
    BucketRequired => "bucket_required",
    LifecycleUnknown => "lifecycle_unknown",
    LifecycleMatch => "lifecycle_match",
    LifecycleDenied => "lifecycle_denied",
    LifecycleOwnerMissing => "lifecycle_owner_missing",
    LifecycleOwnerUnexpected => "lifecycle_owner_unexpected",
    Unassembled => "unassembled",
    Store => "store",
    Uncompiled => "uncompiled",
    NotInstalledAfterRecovery => "not_installed_after_recovery",
    Red => "red",
    Failed => "failed",
}

impl std::fmt::Display for RefusalCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}
