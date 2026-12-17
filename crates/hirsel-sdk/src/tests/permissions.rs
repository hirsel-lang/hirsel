use super::*;

// Length prefixes 7f, 80 01, 80 02, 80 08, ff 01. The last two
// rows distinguish prefix order from alphabetic order for both names.
pub(super) const APP_BINDINGS: &[(&str, &str, usize, u8)] = &[
    ("z", "z", 127, 3),
    ("z", "z", 128, 3),
    ("z", "z", 256, 3),
    ("z", "z", 256, 4),
    ("z", "z", 1024, 3),
    ("z", "z", 255, 3),
    ("z", "aa", 256, 3),
    ("aa", "z", 256, 3),
];

#[test]
fn sdk_app_selection_rejects_numeric_length_order_and_duplicate_metadata_substitution() {
    use app::{Binding, SelectionError, select_offer};
    let offers: Vec<_> = APP_BINDINGS
        .iter()
        .enumerate()
        .map(|(i, &(key, interface, n, b))| (key, interface, vec![b; n], i))
        .collect();
    fn fields<'a>(row: &'a (&'static str, &'static str, Vec<u8>, usize)) -> (&'a str, Binding<'a>) {
        (
            "api",
            Binding {
                key: row.0,
                interface: row.1,
                identity: &row.2,
            },
        )
    }
    for offer in &offers {
        assert_eq!(
            select_offer("api", &offers, fields(offer).1, fields).unwrap(),
            offer
        );
    }
    for i in 1..offers.len() {
        let mut bad = offers.clone();
        bad.swap(i - 1, i);
        assert_eq!(
            select_offer("api", &bad, fields(&offers[0]).1, fields),
            Err(SelectionError::Unordered)
        );
    }
    let mut repeated = offers.clone();
    let mut different_limit = offers.last().unwrap().clone();
    different_limit.3 = 99;
    repeated.push(different_limit);
    let wanted = fields(&offers[0]).1;
    assert_eq!(
        select_offer("api", &repeated, wanted, fields),
        Err(SelectionError::Duplicate)
    );
    assert_eq!(
        select_offer("other", &offers, wanted, fields),
        Err(SelectionError::WrongMember)
    );
    assert_eq!(
        select_offer(
            "api",
            &offers,
            Binding {
                key: "new",
                ..wanted
            },
            fields
        ),
        Err(SelectionError::Missing)
    );
}

#[test]
fn sdk_app_lost_issue_reuses_one_request_and_never_dispatches_before_commit_or_on_conflict() {
    use app::{Answer::*, Ask::*, CallError::*, Id, Intent, Journal, Record, call};
    type Choice = (&'static str, &'static str, u64);
    type Saved = Record<u8, Choice>;
    struct Disk<'a> {
        row: &'a std::cell::RefCell<Option<Saved>>,
        full: bool,
    }
    impl Journal<u8, Choice> for Disk<'_> {
        type Error = &'static str;
        fn begin(&mut self, op: Id, intent: &Intent<u8, Choice>) -> Result<Saved, Self::Error> {
            assert_eq!(op, [7; 16]);
            Ok(self
                .row
                .borrow_mut()
                .get_or_insert_with(|| Record {
                    intent: intent.clone(),
                    request: None,
                })
                .clone())
        }
        fn issued(&mut self, op: Id, id: Id) -> Result<(), Self::Error> {
            assert_eq!(op, [7; 16]);
            if self.full {
                return Err("disk full");
            }
            assert_eq!(
                self.row.borrow_mut().as_mut().unwrap().request.replace(id),
                None
            );
            Ok(())
        }
    }
    let disk = std::cell::RefCell::new(None::<Saved>);
    let reopen = || Disk {
        row: &disk,
        full: false,
    };
    let intent = Intent {
        grant: 1,
        selection: ("api", "read", 12),
        args: vec![42],
    };
    let mut issues = 0;
    let mut issued = BTreeMap::new();
    let mut writes = BTreeMap::new();
    let mut operator = |ask: app::Ask<'_, u8, Choice>| match ask {
        AppIssueAsk(grant, op, selection, args) => {
            assert_eq!(
                (*grant, op, *selection, args),
                (1, [7; 16], intent.selection, &[42][..])
            );
            assert_eq!(disk.borrow().as_ref().unwrap().intent, intent);
            issues += 1;
            match issued.get(&op) {
                Some(id) => Ok(AppRequestAnswer(Vec::clone(id))),
                None => {
                    issued.insert(op, vec![9; 16]);
                    Err(Uncertain("issue reply lost"))
                }
            }
        }
        AppDispatchAsk(grant, selection, id, args) => {
            assert_eq!(
                (*grant, *selection, id, args),
                (1, intent.selection, [9; 16], &[42][..])
            );
            assert_eq!(disk.borrow().as_ref().unwrap().request, Some(id));
            if let Some(result) = writes.get(&id) {
                return Ok(AppResultAnswer(Vec::clone(result)));
            }
            writes.insert(id, vec![86]);
            Err(Uncertain("reply lost"))
        }
    };
    assert_eq!(
        call(&mut reopen(), &mut operator, [7; 16], &intent),
        Err(Uncertain("issue reply lost"))
    );
    assert_eq!(disk.borrow().as_ref().unwrap().request, None);
    let changed = Intent {
        args: vec![43],
        ..intent.clone()
    };
    assert_eq!(
        call(
            &mut reopen(),
            |_| panic!("changed intent reached issue"),
            [7; 16],
            &changed
        ),
        Err(ConflictClass)
    );
    let mut full = Disk {
        full: true,
        ..reopen()
    };
    assert_eq!(
        call(&mut full, &mut operator, [7; 16], &intent),
        Err(Storage("disk full"))
    );
    assert_eq!(disk.borrow().as_ref().unwrap().request, None);
    assert_eq!(
        call(&mut reopen(), &mut operator, [7; 16], &intent),
        Err(Uncertain("reply lost"))
    );
    for changed in [
        Intent {
            grant: 2,
            ..intent.clone()
        },
        Intent {
            selection: ("api", "write", 12),
            ..intent.clone()
        },
        Intent {
            selection: ("api", "read", 13),
            ..intent.clone()
        },
        changed,
    ] {
        assert_eq!(
            call(
                &mut reopen(),
                |_| panic!("changed intent reached operator"),
                [7; 16],
                &changed
            ),
            Err(ConflictClass)
        );
    }
    assert_eq!(
        call(&mut reopen(), &mut operator, [7; 16], &intent).unwrap(),
        [86]
    );
    assert_eq!(issues, 3);
    assert_eq!(issued, BTreeMap::from([([7; 16], vec![9; 16])]));
    assert_eq!(writes, BTreeMap::from([([9; 16], vec![86])]));
}
