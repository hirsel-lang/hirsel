//! The release recipe of a host-only driver (DRV-3, DRV-4): its canonical
//! inventory, whose launch plan carries the pair's compiled thunk and the
//! ordered grant binding plan. It is a code-store `Recipe` object of its own
//! encoding; a Place recipe reader refuses it. The linked module that serves
//! it names it as its header `coreir` root: the store hash of these bytes.

use super::codec::{Reader, Writer};
use super::inventory::DriverInventory;
use super::{DriverAbiError, invalid};

/// Leading text of an encoded driver release recipe.
pub const DRIVER_RELEASE_RECIPE_MAGIC: &str = "hirsel.driver-release-recipe";
/// Version of the driver release recipe encoding.
pub const DRIVER_RELEASE_RECIPE_VERSION: u64 = 1;

/// One driver release: the inventory its module serves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DriverReleaseRecipe {
    pub inventory: DriverInventory,
}

impl DriverReleaseRecipe {
    /// The canonical encoding: magic, version and the framed canonical inventory.
    pub fn encode(&self) -> Result<Vec<u8>, DriverAbiError> {
        if self.inventory.entry == super::inventory::Entry::Process {
            return Err(invalid("a process driver has no host release recipe"));
        }
        let inventory = self.inventory.encode()?;
        let mut out = Writer::default();
        out.text(DRIVER_RELEASE_RECIPE_MAGIC);
        out.number(DRIVER_RELEASE_RECIPE_VERSION);
        out.frame(&inventory);
        Ok(out.finish())
    }

    /// Read a canonical encoding; anything else is refused.
    pub fn decode(bytes: &[u8]) -> Result<Self, DriverAbiError> {
        let mut input = Reader::new(bytes);
        if input.text()? != DRIVER_RELEASE_RECIPE_MAGIC {
            return Err(DriverAbiError::Malformed(
                "not a driver release recipe".into(),
            ));
        }
        let version = input.number()?;
        if version != DRIVER_RELEASE_RECIPE_VERSION {
            return Err(DriverAbiError::Malformed(format!(
                "unsupported driver release recipe version {version}"
            )));
        }
        let inventory = DriverInventory::decode(input.frame()?)?;
        input.end()?;
        let recipe = Self { inventory };
        if recipe.inventory.entry == super::inventory::Entry::Process {
            return Err(invalid("a process driver has no host release recipe"));
        }
        Ok(recipe)
    }
}
