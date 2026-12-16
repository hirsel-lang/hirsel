//! Project operator wire records into the sealed preview renderer. The request
//! tag order and the two projections below match operator_preview.Request.
use crate::launcher::session::{Grants, Wire, Writer};
use crate::operator::{ClassLine, Decision, Forward, Front, Preview, ProcessReason};
use serde::de::DeserializeOwned;
use serde_json::Value;

type Renderer = dyn Fn(Vec<u8>) -> Result<Vec<u8>, String>;
thread_local! {
    static PREVIEW: Box<Renderer> = Box::new(hirsel_core_eval::validate::prepare_program(
        "hirsel.operator-preview.v1",
        include_bytes!(concat!("../../operator-preview.", "ir")),
        include_bytes!(concat!("../../operator-preview.", "digest")),
    ).expect("sealed operator preview"));
}

fn render<T: DeserializeOwned>(tag: u32, write: impl FnOnce(&mut Writer)) -> T {
    let mut w = Writer::default();
    w.u32(tag);
    write(&mut w);
    let output = PREVIEW
        .with(|run| run(w.0))
        .expect("operator preview wire format");
    serde_json::from_slice(&output).expect("operator preview JSON")
}

pub fn grants_text(grants: &Grants) -> Vec<String> {
    render(0, |w| grants.put(w))
}

pub fn preview_json(preview: &Preview) -> Value {
    render(1, |w| preview.put(w))
}

pub fn decision_json(decision: &Decision) -> Value {
    render(2, |w| decision.put(w))
}

pub fn classes_json(classes: &[ClassLine], tenant: &str, app: &str, string_counts: bool) -> Value {
    render(3, |w| {
        w.bytes(tenant.as_bytes());
        w.bytes(app.as_bytes());
        w.bool(string_counts);
        w.len(classes.len());
        for class in classes {
            class.put(w);
            w.strings(&class.ceiling.lines().collect::<Vec<_>>());
            w.u32(match class.process_reason() {
                None => 0,
                Some(ProcessReason::Grant(_)) => 1,
                Some(ProcessReason::Allowance(_)) => 2,
            });
        }
    })
}

/// The preview has no use for header values. Omit them from the request too.
pub fn fronts_json(fronts: &[Front]) -> Value {
    render(4, |w| {
        w.len(fronts.len());
        for front in fronts {
            front.names.put(w);
            let Forward::Http(routes) = &front.forward else {
                front.forward.put(w);
                continue;
            };
            w.u32(0);
            w.len(routes.len());
            for route in routes {
                route.prefix.put(w);
                route.exposure.put(w);
                route.methods.put(w);
                w.bool(route.allow_query);
                route.trusted_peer.put(w);
                route.rate.put(w);
                route.concurrent_max.put(w);
                route.body_max.put(w);
                route.body_timeout_ms.put(w);
                w.len(route.headers.len());
                for header in &route.headers {
                    header.name.put(w);
                }
                w.bool(route.strip_cookie);
            }
        }
    })
}
