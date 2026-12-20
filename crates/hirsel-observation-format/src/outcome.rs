pub const OUTCOME_FD_ENV: &str = "HIRSEL_OUTCOME_FD";
const OUTCOME_MAGIC: [u8; 4] = *b"HOUT";
const OUTCOME_VERSION: u8 = 1;

const TAG_CAUSE_CHAIN: u8 = 1;
const TAG_RUN_STOP: u8 = 2;
const TAG_NOT_STARTED: u8 = 3;
const TAG_MAIN_ERROR: u8 = 4;

const FLAG_SITE: u8 = 1 << 0;
const FLAG_MESSAGE: u8 = 1 << 1;
const FLAG_DETAIL: u8 = 1 << 2;
const FLAG_CAPACITY: u8 = 1 << 3;
const FLAG_ROOT_LIMIT: u8 = 1 << 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CauseRecord {
    pub kind: u8,
    pub site: Option<String>,
    pub message: Option<String>,
    pub detail: Option<String>,
    pub requested: Option<u64>,
    pub available: Option<u64>,
    pub root_limit: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OutcomeRecord {
    CauseChain(Vec<CauseRecord>),
    RunStop { name: String },
    NotStarted { message: String },
    MainError { message: String },
}

/// Async-signal-safe, zero-allocation encoding of `OutcomeRecord::RunStop` into `buf`.
/// Returns the number of bytes written (0 if `buf` is too small for the header).
pub fn encode_stop_into(name: &[u8], buf: &mut [u8]) -> usize {
    const HEADER: usize = 4 + 1 + 1 + 4;
    if buf.len() < HEADER {
        return 0;
    }
    let max_name = buf.len() - HEADER;
    let take = name.len().min(max_name);
    buf[0..4].copy_from_slice(&OUTCOME_MAGIC);
    buf[4] = OUTCOME_VERSION;
    buf[5] = TAG_RUN_STOP;
    buf[6..10].copy_from_slice(&(take as u32).to_le_bytes());
    buf[10..10 + take].copy_from_slice(&name[..take]);
    HEADER + take
}

fn push_str(out: &mut Vec<u8>, value: &str) {
    let bytes = value.as_bytes();
    let len = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&bytes[..len as usize]);
}

pub fn encode(record: &OutcomeRecord) -> Vec<u8> {
    let mut out = Vec::with_capacity(64);
    out.extend_from_slice(&OUTCOME_MAGIC);
    out.push(OUTCOME_VERSION);
    match record {
        OutcomeRecord::CauseChain(causes) => {
            out.push(TAG_CAUSE_CHAIN);
            let count = u16::try_from(causes.len()).unwrap_or(u16::MAX);
            out.extend_from_slice(&count.to_le_bytes());
            for cause in causes.iter().take(usize::from(count)) {
                out.push(cause.kind);
                let mut flags = 0u8;
                if cause.site.is_some() {
                    flags |= FLAG_SITE;
                }
                if cause.message.is_some() {
                    flags |= FLAG_MESSAGE;
                }
                if cause.detail.is_some() {
                    flags |= FLAG_DETAIL;
                }
                if cause.requested.is_some() && cause.available.is_some() {
                    flags |= FLAG_CAPACITY;
                }
                if cause.root_limit.is_some() {
                    flags |= FLAG_ROOT_LIMIT;
                }
                out.push(flags);
                if let Some(site) = &cause.site {
                    push_str(&mut out, site);
                }
                if let Some(message) = &cause.message {
                    push_str(&mut out, message);
                }
                if let Some(detail) = &cause.detail {
                    push_str(&mut out, detail);
                }
                if let (Some(requested), Some(available)) = (cause.requested, cause.available) {
                    out.extend_from_slice(&requested.to_le_bytes());
                    out.extend_from_slice(&available.to_le_bytes());
                }
                if let Some(root_limit) = cause.root_limit {
                    out.extend_from_slice(&root_limit.to_le_bytes());
                }
            }
        }
        OutcomeRecord::RunStop { name } => {
            out.push(TAG_RUN_STOP);
            push_str(&mut out, name);
        }
        OutcomeRecord::NotStarted { message } => {
            out.push(TAG_NOT_STARTED);
            push_str(&mut out, message);
        }
        OutcomeRecord::MainError { message } => {
            out.push(TAG_MAIN_ERROR);
            push_str(&mut out, message);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outcome_wire_bytes() {
        let chain = OutcomeRecord::CauseChain(vec![
            CauseRecord {
                kind: 4,
                site: Some("main".into()),
                message: Some("fail".into()),
                detail: Some("x".into()),
                requested: None,
                available: None,
                root_limit: None,
            },
            CauseRecord {
                kind: 6,
                site: None,
                message: None,
                detail: None,
                requested: Some(4096),
                available: Some(1024),
                root_limit: Some(65536),
            },
        ]);
        assert_eq!(
            encode(&chain),
            b"HOUT\x01\x01\x02\0\x04\x07\x04\0\0\0main\x04\0\0\0fail\x01\0\0\0x\x06\x18\
              \0\x10\0\0\0\0\0\0\0\x04\0\0\0\0\0\0\0\0\x01\0\0\0\0\0"
        );
        assert_eq!(
            encode(&OutcomeRecord::NotStarted {
                message: "no".into()
            }),
            b"HOUT\x01\x03\x02\0\0\0no"
        );
        assert_eq!(
            encode(&OutcomeRecord::MainError {
                message: "boom".into()
            }),
            b"HOUT\x01\x04\x04\0\0\0boom"
        );
    }

    #[test]
    fn signal_stop_respects_the_buffer_and_wire_length() {
        let mut buf = [0xaa; 18];
        assert_eq!(encode_stop_into(b"Deadlock", &mut buf[..9]), 0);
        assert_eq!(buf, [0xaa; 18]);
        assert_eq!(encode_stop_into(b"Deadlock", &mut buf[..13]), 13);
        assert_eq!(&buf[..13], b"HOUT\x01\x02\x03\0\0\0Dea");
        assert_eq!(&buf[13..], &[0xaa; 5]);
        assert_eq!(encode_stop_into(b"Deadlock", &mut buf), 18);
        let wire = b"HOUT\x01\x02\x08\0\0\0Deadlock";
        assert_eq!(&buf, wire);
        assert_eq!(
            encode(&OutcomeRecord::RunStop {
                name: "Deadlock".into()
            }),
            wire
        );
    }
}
