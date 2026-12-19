//! Library checks against the pinned guest producer, as the local release.

use super::*;

fn local_release() -> hirsel_core_ids::hirsel_version::HirselVersion {
    hirsel_core_ids::hirsel_version::HirselVersion::from_release(None).unwrap()
}

/// The guest producer the test build pinned, sharing `host`'s seats.
pub(super) fn guest_producer(host: &Service) -> worker::guest::Producer {
    let read = |name: &str| std::fs::read(test_executable(name)).unwrap();
    let pin: [u8; 32] = read("HIRSEL_GUEST_PIN").try_into().unwrap();
    worker::guest::Producer::open(
        &test_executable("HIRSEL_GUEST_WORKER"),
        &read("HIRSEL_GUEST_MANIFEST"),
        &read("HIRSEL_GUEST_PROVIDERS"),
        ContentHash(pin),
        local_release(),
        0,
        host,
    )
    .unwrap()
}

/// One library check on these workers, as the local release.
pub(super) trait CheckLibrary {
    fn check_library_with_caps(
        &self,
        request: &CheckLibraryRequest<'_>,
        caps: CheckLibraryCaps,
    ) -> Result<CheckedLibrary, Refusal>;

    fn check_library(&self, request: &CheckLibraryRequest<'_>) -> Result<CheckedLibrary, Refusal> {
        self.check_library_with_caps(request, CheckLibraryCaps::REGISTRY)
    }
}

impl CheckLibrary for Service {
    fn check_library_with_caps(
        &self,
        request: &CheckLibraryRequest<'_>,
        caps: CheckLibraryCaps,
    ) -> Result<CheckedLibrary, Refusal> {
        check_library::run(self, &local_release(), request, caps)
    }
}

impl CheckLibrary for worker::guest::Producer {
    fn check_library_with_caps(
        &self,
        request: &CheckLibraryRequest<'_>,
        caps: CheckLibraryCaps,
    ) -> Result<CheckedLibrary, Refusal> {
        let (service, running) = self.library()?;
        check_library::run(service, running, request, caps)
    }
}
