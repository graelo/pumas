//! Read bounded records and replace the snapshot only on valid input.

use std::{
    io::{self, BufRead, Read},
    time::Instant,
};

use pumas_collector::Sample;

use crate::{http::Latest, metrics};

const MAX_RECORD_BYTES: usize = 1024 * 1024;

pub(crate) fn ingest(mut input: impl BufRead, latest: &Latest) -> io::Result<()> {
    let mut record = Vec::new();
    let mut line = 0_u64;
    loop {
        line += 1;
        record.clear();
        // Limit allocation even when stdin never sends a newline. Skip the
        // rest of an oversized record before interpreting the next line.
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
        if let Some(sample) = std::str::from_utf8(&record)
            .ok()
            .and_then(|line| Sample::from_jsonl(line).ok())
        {
            latest.replace(metrics::encode(&sample.metrics), Instant::now());
        } else {
            eprintln!("ignoring invalid Pumas JSONL record on line {line}");
        }
    }
}
