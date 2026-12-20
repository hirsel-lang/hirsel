#[cfg(any(feature = "unit-check", feature = "testing"))]
use super::Funding;
use super::Payer;

#[derive(Clone, Copy, Debug)]
pub enum AdmissionSite {
    Block,
    Frame,
    Scope,
    #[cfg(any(feature = "testing", feature = "charge-observation"))]
    Inline(u64),
}

impl Payer {
    #[inline(always)]
    pub(crate) fn injected(
        self,
        site: AdmissionSite,
        requested: Option<u64>,
        available: u64,
    ) -> bool {
        #[cfg(any(feature = "unit-check", feature = "testing"))]
        {
            let forest = self.forest();
            forest.attempts += 1;
            if forest
                .fail
                .is_some_and(|(n, later)| forest.attempts == n || later && forest.attempts >= n)
            {
                return true;
            }
        }
        #[cfg(feature = "charge-observation")]
        return crate::admission_sweep::probe(site, requested, available);
        #[cfg(not(feature = "charge-observation"))]
        {
            let _ = (site, requested, available);
            false
        }
    }
}

#[cfg(any(feature = "unit-check", feature = "testing"))]
impl Funding {
    pub fn inject(&self, n: usize, later: bool) {
        let f = self.payer.get().forest();
        f.attempts = 0;
        f.fail = Some((n, later));
    }
    pub fn attempts(&self) -> usize {
        self.payer.get().forest().attempts
    }
    pub fn records(&self) -> usize {
        let f = self.payer.get().forest();
        f.slots()
            .filter(|slot| unsafe { (*slot.state().links.get()).occupied })
            .count()
    }
}
