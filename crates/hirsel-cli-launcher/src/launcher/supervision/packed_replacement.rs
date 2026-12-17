use super::{Child, ChildSupervisor, HostCommand, HostReply, Image, Launch, Mode, Order, Relay};
use crate::launcher::pack_host::Stage;

impl ChildSupervisor {
    pub(in crate::launcher::supervision) fn front_release_matches(
        &self,
        child: &Child,
        expected: &crate::launcher::session::Selection,
    ) -> bool {
        self.packs().filter(|pack| pack.holds(child)).all(|pack| {
            !pack.replaced.contains(child)
                && !pack
                    .relays
                    .iter()
                    .any(|r| &r.child == child && matches!(r.command, HostCommand::Published))
                && pack.launches.get(child).is_some_and(|launch| {
                    launch.assembly == expected.assembly && launch.generation == expected.generation
                })
        })
    }

    pub(in crate::launcher::supervision) fn awaiting_dev_stage(&self, child: &Child) -> bool {
        self.dev_members.is_some() && self.packs().any(|pack| pack.answering.contains(child))
    }

    pub(in crate::launcher::supervision) fn answer_packed(
        &mut self,
        child: &Child,
        accepted: bool,
    ) {
        let Some(pack) = self.pack_for_child(child) else {
            return;
        };
        if pack.answering.remove(child) && !accepted {
            pack.tell(&Order::Abandon(child.clone()));
        }
    }

    pub(in crate::launcher) fn relay_packed(
        &mut self,
        child: &Child,
        command: &HostCommand,
        image: Option<&Image>,
    ) -> Result<(), Box<HostReply>> {
        let dev_stage = self.dev_members.is_some() && matches!(command, HostCommand::Stage { .. });
        let lost = |why: String| {
            Box::new(if dev_stage {
                HostReply::Uncertain
            } else {
                HostReply::Refused(why)
            })
        };
        let refused = |why: String| Box::new(HostReply::Refused(why));
        let pack = self
            .pack_for_child(child)
            .ok_or_else(|| lost("the pack host was lost".into()))?;
        let (order, cold) = match (command, image) {
            (
                HostCommand::Stage {
                    activation,
                    generation,
                    max_pause_ms,
                    ..
                },
                Some(image),
            ) => {
                let packed = image.place().ok_or_else(|| {
                    refused("the staged release serves in a dedicated process".into())
                })?;
                if *generation != [0; 32]
                    && pack
                        .launches
                        .get(child)
                        .is_none_or(|head| head.generation != *generation)
                {
                    drop(
                        crate::launcher::assets::open_tree(
                            &pack.config.protected.state,
                            generation,
                        )
                        .map_err(refused)?,
                    );
                }
                let order = Order::Stage(Box::new(Stage {
                    dev_pause_ms: pack.config.dev.then_some(*max_pause_ms),
                    generation: *generation,
                    child: child.clone(),
                    code: packed.code.clone(),
                    root: packed.root,
                    decoded_bytes: packed.decoded_bytes,
                    module: packed.module.clone(),
                    digest: image.digest,
                    n_place: image.n_place,
                }));
                (
                    order,
                    pack.launches
                        .get(child)
                        .filter(|_| !pack.config.dev)
                        .map(|head| cold_launch(head, *activation, *generation, image)),
                )
            }
            (HostCommand::Published, None) => (Order::Publish(child.clone()), None),
            _ => return Err(refused("invalid packed replacement command".into())),
        };
        let running = pack
            .running
            .as_mut()
            .ok_or_else(|| lost("the pack host was lost".into()))?;
        if let Err(error) = running.order(&order, vec![]) {
            return Err(lost(format!("the pack host was lost: {error}")));
        }
        pack.relays.push_back(Relay {
            child: child.clone(),
            command: command.clone(),
            cold,
        });
        Ok(())
    }
}

fn cold_launch(head: &Launch, activation: u64, generation: [u8; 32], image: &Image) -> Launch {
    let mut launch = head.clone();
    launch.generation = generation;
    launch.assembly = image.assembly.to_vec();
    if let Mode::Serving(_, serve) = &mut launch.mode {
        serve.activation = activation;
        serve.recipe = image.recipe;
    }
    launch
}
