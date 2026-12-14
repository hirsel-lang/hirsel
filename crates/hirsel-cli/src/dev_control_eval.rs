//! Eval runs on a worker thread so the control accept loop stays open for nested `b"desk "` callbacks.
use super::super::compiler::{self, Compiler};
use super::{IO_WAIT, State, at_socket, socket_path};
use crate::eval::{EvalWireReply, EvalWireRequest};
use std::{
    fs,
    io::{self, Read, Write},
    os::unix::net::UnixStream,
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
    thread,
    time::Duration,
};

pub(super) const EVAL_PREFIX: &[u8] = b"eval ";
const MAX_CONCURRENT_EVAL: usize = 8;
const EVAL_IO_WAIT: Duration = Duration::from_secs(30);

static ACTIVE_EVALS: AtomicUsize = AtomicUsize::new(0);

/// One of a bounded request kind's concurrent slots, released on drop.
pub(super) struct Active(&'static AtomicUsize);

impl Drop for Active {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Runs `work` on its own thread while it holds one of `active`'s `max`
/// slots. Returns the refusal to send the client when no slot or thread is
/// available; the slot is released on every path, including a failed spawn.
pub(super) fn spawn_admitted(
    active: &'static AtomicUsize,
    max: usize,
    what: &str,
    work: impl FnOnce() + Send + 'static,
) -> Result<(), String> {
    spawn_admitted_on(thread::Builder::new(), active, max, what, work)
}

pub(super) fn spawn_admitted_on(
    builder: thread::Builder,
    active: &'static AtomicUsize,
    max: usize,
    what: &str,
    work: impl FnOnce() + Send + 'static,
) -> Result<(), String> {
    if active.fetch_add(1, Ordering::Relaxed) >= max {
        active.fetch_sub(1, Ordering::Relaxed);
        return Err(format!("too many concurrent dev {what} requests"));
    }
    let slot = Active(active);
    builder
        .spawn(move || {
            let _slot = slot;
            work();
        })
        .map(drop)
        .map_err(|error| {
            format!("the dev session could not start a thread for the {what}: {error}")
        })
}

pub(super) fn spawn_serve(peer: UnixStream, state: State, body: Vec<u8>) -> io::Result<()> {
    let mut refusal = peer.try_clone()?;
    if let Err(why) = spawn_admitted(&ACTIVE_EVALS, MAX_CONCURRENT_EVAL, "eval", move || {
        let _ = serve_eval(peer, &state, &body);
    }) {
        let _ = serde_json::to_writer(&mut refusal, &eval_error(why));
    }
    Ok(())
}

fn eval_error(message: String) -> EvalWireReply {
    EvalWireReply::error_reply(1, message, "EVAL")
}

pub(super) fn eval_on_worker(state: &State, req: EvalWireRequest) -> EvalWireReply {
    let mut slot = state.compiler.lock().unwrap();
    let timing = state.timing;
    let worker = match compiler::live(&mut slot, || Compiler::start(timing)) {
        Ok(worker) => worker,
        Err(error) => {
            return eval_error(format!("failed to start dev compiler worker: {error}"));
        }
    };
    match worker.eval(req) {
        Ok(reply) => reply,
        Err(error) => {
            let worker = slot.take().expect("live compiler");
            eval_error(worker.lost(&error))
        }
    }
}

fn serve_eval(mut peer: UnixStream, state: &State, body: &[u8]) -> io::Result<()> {
    hirsel_host_tools::socket_option(peer.set_write_timeout(Some(EVAL_IO_WAIT)))?;
    let req: EvalWireRequest = match serde_json::from_slice(body) {
        Ok(req) => req,
        Err(error) => {
            let reply = eval_error(format!("malformed dev eval request: {error}"));
            serde_json::to_writer(&mut peer, &reply)?;
            return Ok(());
        }
    };
    let reply = eval_on_worker(state, req);
    serde_json::to_writer(&mut peer, &reply)?;
    Ok(())
}

pub(crate) fn eval_on_dev(project: &Path, req: &EvalWireRequest) -> Result<EvalWireReply, String> {
    let project = fs::canonicalize(project)
        .map_err(|e| format!("invalid dev directory {}: {e}", project.display()))?;
    let socket = socket_path(&project).map_err(|e| e.to_string())?;
    let stream = match at_socket(&socket, |p| UnixStream::connect(p)) {
        Ok(stream) => stream,
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
            ) =>
        {
            return Err(format!(
                "no live hirsel dev session for {}",
                project.display()
            ));
        }
        Err(e) => return Err(e.to_string()),
    };
    let peer = hirsel_host_tools::peer_uid(&stream).map_err(|e| e.to_string())?;
    if peer != crate::operator::operator_uid() {
        return Err("dev socket has a different peer UID".into());
    }
    exchange(stream, req, EVAL_IO_WAIT)
}

/// Sends one eval request and waits at most `wait` for its whole reply.
/// Transport failures name the stage they hit; an evaluator refusal (row,
/// read, step or byte limit) arrives as an ordinary reply and passes through.
pub(super) fn exchange(
    mut stream: UnixStream,
    req: &EvalWireRequest,
    wait: Duration,
) -> Result<EvalWireReply, String> {
    hirsel_host_tools::socket_option(stream.set_read_timeout(Some(wait)))
        .map_err(|e| e.to_string())?;
    hirsel_host_tools::socket_option(stream.set_write_timeout(Some(IO_WAIT)))
        .map_err(|e| e.to_string())?;
    let mut payload = Vec::from(EVAL_PREFIX);
    serde_json::to_writer(&mut payload, req).map_err(|e| e.to_string())?;
    stream
        .write_all(&payload)
        .and_then(|()| stream.shutdown(std::net::Shutdown::Write))
        .map_err(|error| {
            if timed_out(&error) {
                format!("the dev session did not accept the eval request within {IO_WAIT:?}")
            } else {
                format!("sending the eval request to the dev session failed: {error}")
            }
        })?;
    let mut response = Vec::new();
    let max_reply = (crate::operator::MAX_FRAME as u64).max(1 << 20);
    if let Err(error) = (&mut stream).take(max_reply).read_to_end(&mut response) {
        let received = match response.len() {
            0 => String::new(),
            n => format!(" ({n} bytes of a partial reply arrived)"),
        };
        return Err(if timed_out(&error) {
            format!(
                "the dev session did not finish answering within {wait:?}{received}; the eval \
                 may still be running there and holds the dev compiler until it ends. Nothing \
                 was retried: rerun once the dev session is idle"
            )
        } else {
            format!("the dev eval connection failed{received}: {error}")
        });
    }
    if response.is_empty() {
        return Err("dev session closed the eval connection".into());
    }
    serde_json::from_slice(&response).map_err(|error| {
        if response.len() as u64 >= max_reply {
            format!("the dev eval reply exceeded {max_reply} bytes")
        } else if error.is_eof() {
            format!(
                "dev session closed the eval connection after {} bytes of a partial reply",
                response.len()
            )
        } else {
            format!("malformed dev eval reply: {error}")
        }
    })
}

/// A socket deadline expiry: Linux reports `EAGAIN` (os error 11) for
/// `SO_RCVTIMEO`/`SO_SNDTIMEO`, other platforms may report `ETIMEDOUT`.
fn timed_out(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
    )
}

pub(crate) fn has_live_dev(project: &Path) -> bool {
    let Ok(project) = fs::canonicalize(project) else {
        return false;
    };
    let Ok(socket) = socket_path(&project) else {
        return false;
    };
    // Avoid `socket(2)` when no dev control socket exists on disk (e.g. under
    // the offline LSP test seccomp sandbox).
    if !socket.exists() {
        return false;
    }
    at_socket(&socket, |p| UnixStream::connect(p)).is_ok()
}
