//! Selection within one authenticated member projection and recovered operator calls.
use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding<'a> {
    pub key: &'a str,
    pub interface: &'a str,
    pub identity: &'a [u8],
}

fn name(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes().enumerate().all(|(i, b)| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || (i != 0 && b"_.-".contains(&b))
        })
}

impl Binding<'_> {
    fn valid(self) -> bool {
        name(self.key) && name(self.interface) && (1..=1024).contains(&self.identity.len())
    }

    fn compare(self, other: Self) -> Ordering {
        // With the offer bounds a ULEB length has at most two bytes. Compare
        // the continuation bit and low group first, then the remaining bits.
        let length = |n: usize| (n >= 128, n & 127, n >> 7);
        (
            self.key.len(),
            self.key,
            self.interface.len(),
            self.interface,
            length(self.identity.len()),
            self.identity,
        )
            .cmp(&(
                other.key.len(),
                other.key,
                other.interface.len(),
                other.interface,
                length(other.identity.len()),
                other.identity,
            ))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionError {
    Invalid,
    WrongMember,
    Duplicate,
    Unordered,
    Missing,
}

/// Check the entire projection, including the suffix after the selected row.
/// Keep the returned offer's metadata and the projection's exact scope together.
pub fn select_offer<'a, T>(
    member: &str,
    offers: &'a [T],
    wanted: Binding<'_>,
    fields: impl Fn(&T) -> (&str, Binding<'_>),
) -> Result<&'a T, SelectionError> {
    if !name(member) || !wanted.valid() || offers.len() > 64 {
        return Err(SelectionError::Invalid);
    }
    let mut previous: Option<Binding<'_>> = None;
    let mut selected = None;
    for offer in offers {
        let (owner, binding) = fields(offer);
        if owner != member {
            return Err(SelectionError::WrongMember);
        }
        if !binding.valid() {
            return Err(SelectionError::Invalid);
        }
        if let Some(last) = previous {
            match last.compare(binding) {
                Ordering::Equal => return Err(SelectionError::Duplicate),
                Ordering::Greater => return Err(SelectionError::Unordered),
                Ordering::Less => {}
            }
        }
        previous = Some(binding);
        if binding == wanted {
            selected = Some(offer);
        }
    }
    selected.ok_or(SelectionError::Missing)
}

pub type Id = [u8; 16];

/// G and S are the operator's complete AppGrant and scoped AppSelection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Intent<G, S> {
    pub grant: G,
    pub selection: S,
    pub args: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record<G, S> {
    pub intent: Intent<G, S>,
    pub request: Option<Id>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum CallError<E> {
    /// The caller operation is already bound to another intent.
    ConflictClass,
    InvalidAnswer,
    Storage(E),
    Refused(E),
    Uncertain(E),
}

/// Store each operation durably in the caller's namespace. Never drop a
/// binding while the operation can be resumed.
pub trait Journal<G, S> {
    type Error;

    /// Atomically insert the intent if absent and return the persisted record.
    /// On collision return the original intent so call can classify a conflict.
    fn begin(&mut self, operation: Id, intent: &Intent<G, S>) -> Result<Record<G, S>, Self::Error>;
    /// Commit the request to that operation, refusing a different prior ID.
    fn issued(&mut self, operation: Id, request: Id) -> Result<(), Self::Error>;
}

pub enum Ask<'a, G, S> {
    AppIssueAsk(&'a G, Id, &'a S, &'a [u8]),
    AppDispatchAsk(&'a G, &'a S, Id, &'a [u8]),
}

pub enum Answer {
    AppRequestAnswer(Vec<u8>),
    AppResultAnswer(Vec<u8>),
}

/// Use the same caller operation on every resume. Only an unacknowledged
/// issuance is reconciled via AppIssueAsk. Dispatch always uses the saved ID.
pub fn call<G: Eq, S: Eq, J: Journal<G, S>>(
    journal: &mut J,
    mut operator: impl FnMut(Ask<'_, G, S>) -> Result<Answer, CallError<J::Error>>,
    operation: Id,
    intent: &Intent<G, S>,
) -> Result<Vec<u8>, CallError<J::Error>> {
    let saved = journal
        .begin(operation, intent)
        .map_err(CallError::Storage)?;
    if saved.intent != *intent {
        return Err(CallError::ConflictClass);
    }
    let Intent {
        grant,
        selection,
        args,
    } = intent;
    let request = match saved.request {
        Some(id) => id,
        None => {
            let Answer::AppRequestAnswer(bytes) =
                operator(Ask::AppIssueAsk(grant, operation, selection, args))?
            else {
                return Err(CallError::InvalidAnswer);
            };
            let id = bytes.try_into().map_err(|_| CallError::InvalidAnswer)?;
            journal.issued(operation, id).map_err(CallError::Storage)?;
            id
        }
    };
    match operator(Ask::AppDispatchAsk(grant, selection, request, args))? {
        Answer::AppResultAnswer(result) => Ok(result),
        _ => Err(CallError::InvalidAnswer),
    }
}
