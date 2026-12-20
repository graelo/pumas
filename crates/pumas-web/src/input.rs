//! Decode bounded JSONL records on the stdin thread and publish the latest.

use std::{
    io::{self, BufRead, Read},
    process,
    sync::Arc,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use pumas_collector::Sample;
use serde::Serialize;
use tokio::sync::watch;

const MAX_RECORD_BYTES: usize = 1024 * 1024;

pub(crate) type Latest = Option<Arc<Snapshot>>;

pub(crate) struct Snapshot {
    pub id: String,
    pub received: Instant,
    pub json: String,
}

#[derive(Serialize)]
struct Record {
    received_at_ms: u64,
    sample: Sample,
}

pub(crate) fn ingest(mut input: impl BufRead, latest: &watch::Sender<Latest>) -> io::Result<()> {
    let born = since_epoch();
    // Disambiguate sequence numbers across server restarts in an open tab.
    let session = format!("{}-{}", process::id(), born.as_nanos());
    let mut line = 0_u64;
    let mut sequence = 0_u64;
    let mut record = Vec::new();
    loop {
        line += 1;
        record.clear();
        // Take at most one byte past the limit; drain the remainder without
        // allocating so it cannot be confused with the next record.
        let len = (&mut input)
            .take((MAX_RECORD_BYTES + 1) as u64)
            .read_until(b'\n', &mut record)?;
        if len == 0 {
            return Ok(());
        }
        if len > MAX_RECORD_BYTES {
            eprintln!("ignoring oversized JSONL record on line {line}");
            if !record.ends_with(b"\n") {
                input.skip_until(b'\n')?;
            }
            continue;
        }
        let Some(sample) = std::str::from_utf8(&record)
            .ok()
            .and_then(|line| Sample::from_jsonl(line).ok())
        else {
            eprintln!("ignoring invalid Pumas JSONL record on line {line}");
            continue;
        };
        let received = Instant::now();
        let data = Record {
            received_at_ms: u64::try_from(since_epoch().as_millis()).unwrap_or(u64::MAX),
            sample,
        };
        let json = serde_json::to_string(&data)?;
        sequence += 1;
        latest.send_replace(Some(Arc::new(Snapshot {
            id: format!("{session}:{sequence}"),
            received,
            json,
        })));
    }
}

fn since_epoch() -> std::time::Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}
