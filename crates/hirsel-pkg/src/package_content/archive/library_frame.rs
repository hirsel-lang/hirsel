use super::*;

impl Library {
    pub(super) fn read_frame_observed(
        reader: impl Read,
        len: Option<u64>,
        observe: impl FnMut(&Vec<u8>, usize, &DCtx<'_>),
    ) -> Result<(Root, Self), String> {
        if len.is_some_and(|len| len > FRAME_LIMIT as u64) {
            return Err("compressed frame exceeds 65 MiB".into());
        }
        let mut decoder = DCtx::try_create().ok_or("could not allocate a Zstandard decoder")?;
        decoder
            .set_parameter(DParameter::WindowLogMax(WINDOW_LOG))
            .map_err(zstd_safe::get_error_name)?;
        let (root, encoded) = entry(
            reader.take(FRAME_LIMIT as u64 + 1),
            len.map(|len| len as usize),
            &mut 0,
            ARCHIVE_LIMIT,
            &mut decoder,
            observe,
        )?;
        Ok((root, decode_verified(root, encoded, false)?))
    }
}
