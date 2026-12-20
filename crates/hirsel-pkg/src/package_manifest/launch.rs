use super::cfg;

#[derive(Clone, Default)]
pub struct ManifestLaunch {
    pub root_limit: Option<u64>,
    pub n_place: Option<u64>,
}

impl ManifestLaunch {
    pub(super) fn read(
        build: Option<cfg::Build>,
        place: Option<cfg::Place>,
        compute: Option<cfg::Compute>,
    ) -> Result<Self, String> {
        use hirsel_config_schema::launch::{BUILD_ROOT, BUILD_WORKERS, PLACE_BYTES};
        let root_limit = build
            .as_ref()
            .and_then(|b| b.root_limit)
            .map(|value| BUILD_ROOT.check(value))
            .transpose()?;
        if let Some(workers) = build.and_then(|b| b.workers) {
            BUILD_WORKERS.check(u64::from(workers))?;
        }
        let n_place = place
            .and_then(|p| p.n_place)
            .map(|value| PLACE_BYTES.check(value))
            .transpose()?;
        if let Some(compute) = &compute
            && !(1..=hirsel_config_schema::COMPUTE_WIRE_BYTES_MAX).contains(&compute.wire_bytes)
        {
            return Err(format!(
                "compute.wire_bytes: {} is outside 1 through {}",
                compute.wire_bytes,
                hirsel_config_schema::COMPUTE_WIRE_BYTES_MAX
            ));
        }
        Ok(Self {
            root_limit,
            n_place,
        })
    }
}
