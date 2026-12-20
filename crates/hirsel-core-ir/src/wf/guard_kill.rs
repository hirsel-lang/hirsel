use super::metering_with_budget;
use crate::Module;
use crate::decode::{DecodeBudget, DecodeLimits};
use std::cell::{Cell, RefCell};
use std::panic::Location;

pub(crate) type Site = &'static Location<'static>;

thread_local! {
    static SILENCED: Cell<Option<Site>> = const { Cell::new(None) };
    static FIRED: RefCell<Option<Vec<Site>>> = const { RefCell::new(None) };
    static RECORDED: RefCell<Option<Vec<Module>>> = const { RefCell::new(None) };
}

pub(super) fn silenced(at: Site) -> bool {
    FIRED.with_borrow_mut(|fired| {
        if let Some(fired) = fired {
            fired.push(at);
        }
    });
    SILENCED.get() == Some(at)
}

pub(super) fn record(m: &Module) {
    RECORDED.with_borrow_mut(|recorded| {
        if let Some(recorded) = recorded {
            recorded.push(m.clone());
        }
    });
}

pub(crate) fn recording(run: impl FnOnce()) -> Vec<Module> {
    RECORDED.set(Some(Vec::new()));
    run();
    RECORDED.take().unwrap_or_default()
}

pub(crate) fn replay(module: &Module, silence: Option<Site>) -> (String, Vec<Site>) {
    SILENCED.set(silence);
    FIRED.set(Some(Vec::new()));
    let run = std::panic::catch_unwind(|| {
        let budget = DecodeBudget::new(DecodeLimits {
            bytes: 4 << 30,
            members: 1 << 26,
            slots: 1 << 26,
            depth: crate::decode::NESTING,
            deadline: Some(std::time::Instant::now() + std::time::Duration::from_secs(5)),
        });
        format!("{:?}", metering_with_budget(module, &budget.debit()))
    });
    SILENCED.set(None);
    let outcome = run.unwrap_or_else(|panic| {
        let text = panic.downcast_ref::<String>().cloned();
        let text = text.or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()));
        format!("panic: {}", text.unwrap_or_default())
    });
    (outcome, FIRED.take().unwrap_or_default())
}
