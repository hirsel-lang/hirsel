use super::{Serve, ServingRoom};

pub(in crate::launcher) fn serve_fixture(activation: u64, candidate: Option<u64>) -> Serve {
    Serve {
        activation,
        idle: 250,
        candidate,
        store_id: None,
        witness: None,
        move_envelope: Vec::new(),
        room: ServingRoom::OwnerPool("g".into()),
        horizon: Vec::new(),
        recipe: None,
        hub_bindings: Vec::new(),
        classes: Vec::new(),
    }
}
