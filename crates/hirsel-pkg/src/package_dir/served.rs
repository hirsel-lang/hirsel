//! The provider a served driver's protocol alias resolves to (DRV-2): the
//! protocol its package declares and that package's content root.

use crate::package_content::{Content, DriverContent, Id, Root};
use crate::package_manifest::DriverProtocol;
use hirsel_core_ids::package_input::PackageManifest;
use hirsel_core_layout::driver_abi::ProviderProtocolDecl;
use hirsel_core_layout::driver_abi::inventory::Call;
use std::collections::BTreeMap;
use std::io;

#[derive(Default)]
pub(super) struct Served {
    providers: BTreeMap<Id, (ProviderProtocolDecl, Root)>,
    driver: Option<(Id, DriverContent, DriverProtocol, Option<Id>)>,
}

impl Served {
    /// Record a package of the closure. `root` is its content root when
    /// already known; otherwise a provider's is computed from its content.
    pub(super) fn visit(
        &mut self,
        id: &Id,
        content: &Content,
        root: Option<Root>,
        serves: bool,
        bindings: &[(&str, &Id)],
    ) -> io::Result<()> {
        if let Some(declared) = &content.extension.declarations.provider {
            let root = match root {
                Some(root) => root,
                None => {
                    (content.inventory().and_then(|inventory| inventory.encode()))
                        .map_err(|error| io::Error::other(format!("{id}: {error}")))?
                        .0
                }
            };
            self.providers.insert(id.clone(), (declared.clone(), root));
        }
        if let Some(driver) = content.extension.driver.as_ref().filter(|_| serves)
            && let Some(protocol) = &driver.protocol
        {
            let provider = (bindings.iter())
                .find(|(alias, _)| *alias == protocol.provider)
                .map(|(_, id)| (*id).clone());
            self.driver = Some((id.clone(), driver.clone(), protocol.clone(), provider));
        }
        Ok(())
    }

    /// Check the served driver against its provider's protocol and bind the
    /// provider's content root into the selected program's driver.
    pub(super) fn bind(mut self, main: Option<&mut PackageManifest>) -> io::Result<()> {
        let Some((driver_id, driver, protocol, provider)) = self.driver else {
            return Ok(());
        };
        let host = (driver.callables.iter())
            .filter(|(_, callable)| callable.call == Call::Host)
            .map(|(key, _)| key.as_str());
        let (declared, root) = provider.and_then(|id| self.providers.remove(&id)).unzip();
        crate::package_manifest::check_driver_served(&protocol, host, declared.as_ref())
            .map_err(|error| io::Error::other(format!("{driver_id}: {error}")))?;
        if let Some(driver) = main
            .and_then(|package| package.namespace.as_mut())
            .and_then(|namespace| namespace.driver.as_mut())
        {
            driver.provider_root = root.map(|root| root.0);
        }
        Ok(())
    }
}
