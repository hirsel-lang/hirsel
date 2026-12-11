/// Darwin has no `/proc/<pid>/smaps`; return `None` so callers skip Linux-only VMA RSS assertions.
pub(crate) fn suffix_rss_kb(_pid: u32, _suffix: &str) -> Option<(usize, u64)> {
    None
}
