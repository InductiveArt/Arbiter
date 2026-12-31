use std::fs;
use std::fs::File;
use std::io::Read;
use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::mpsc::Receiver;
use std::thread;
use std::time::Duration;

// Carries one pipe to a file as the process writes it: everything is read so
// the process never stalls, up to the cap is kept, and both counts come back
// once the pipe closes.
pub struct Pump {
    into: PathBuf,
    counts: Receiver<(u64, u64)>,
}

impl Pump {
    pub fn new(pipe: Option<impl Read + Send + 'static>, into: PathBuf, cap: u64) -> Pump {
        let (send, counts) = mpsc::channel();
        let path = into.clone();
        thread::spawn(move || {
            let _ = send.send(carried(pipe, path, cap));
        });
        Pump { into, counts }
    }

    // The bytes the process wrote and those kept, once its pipe closed; none
    // while it is still open after the time given.
    pub fn closed(&self, within: Duration) -> Option<(u64, u64)> {
        self.counts.recv_timeout(within).ok()
    }

    // The same, read from the file filled so far where the pipe is still open
    // after the time given: a process outliving the one that started it holds
    // it open.
    pub fn finish(&self, within: Duration) -> (u64, u64) {
        self.closed(within).unwrap_or_else(|| {
            let bytes = fs::metadata(&self.into).map_or(0, |meta| meta.len());
            (bytes, bytes)
        })
    }
}

fn carried(pipe: Option<impl Read>, into: PathBuf, cap: u64) -> (u64, u64) {
    let mut seen: u64 = 0;
    let mut kept: u64 = 0;
    if let Some(mut pipe) = pipe {
        let mut file = File::create(&into).ok();
        let mut chunk = [0u8; 65536];
        loop {
            let n = match pipe.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => n,
            };
            seen += n as u64;
            let room = usize::try_from(cap.saturating_sub(kept))
                .unwrap_or(usize::MAX)
                .min(n);
            if room > 0 {
                if let Some(file) = file.as_mut() {
                    if file.write_all(&chunk[..room]).is_ok() {
                        kept += room as u64;
                    }
                }
            }
        }
    }
    (seen, kept)
}
