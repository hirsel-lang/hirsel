use super::*;
use crate::launcher::session::{ClassBound, Recording, ServingRoom};
use crate::launcher::supervision::ChildSupervisor;
use hirsel_launch::{CallSource, CalledSlot, PlacesService};

#[test]
fn child_call_requires_its_own_installed_manager_at_launch() {
    let asm = [0u8; 32];
    let mut image = TestImages {
        paths: vec![PathBuf::from("unused")],
    }
    .resolve(asm)
    .unwrap();
    image.services.places = Some(PlacesService {
        params: vec![(2, "other".into()), (5, "runs".into())],
        called: vec![CalledSlot {
            position: 6,
            name: "stop".into(),
            source: CallSource::OwningHub {
                manager: "runs".into(),
            },
        }],
        seed: false,
    });
    let accepted = |manager, room, recording| {
        let mut assignment = serve(1, None);
        assignment.room = room;
        assignment.classes.push(ClassBound {
            param: manager,
            tag: vec![1; 5],
            bound: 2,
            fence: vec![7; 32],
            key_bytes: 128,
            seed_bytes: 4096,
            front_origin: String::new(),
            name: "runs".into(),
            incarnation: 1,
            room: crate::operator::ClassRoom::Process,
            tenant: String::new(),
            hub: ("owner".into(), 1),
        });
        let Request::Start(mut launch) = start_req(grp("owner"), 0, Mode::Serving(1, assignment))
        else {
            unreachable!("start fixture always produces Start")
        };
        launch.recording = recording;
        ChildSupervisor::check_launched_recipe(&launch, asm, &image).is_ok()
    };
    let root = ServingRoom::OwnerPool("owner".into());
    assert!(accepted(5, root.clone(), None));
    assert!(!accepted(2, root.clone(), None));
    assert!(!accepted(
        5,
        ServingRoom::Required(crate::launcher::session::ResolvedRoom::Process),
        None
    ));
    assert!(!accepted(
        5,
        root,
        Some(Recording {
            id: vec![1; 16],
            capture: None
        })
    ));
}
