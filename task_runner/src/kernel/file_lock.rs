use std::fs;
use std::fs::File;
use std::fs::TryLockError;
use std::io;
use std::path::Path;

// The file held locked until what is handed back is dropped, made where it
// is not there yet; none while another holds it, in this process or any
// other on the machine. It is never waited for here: whoever asks decides
// what goes on meanwhile.
pub fn try_locked(file: &Path) -> io::Result<Option<File>> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let held = File::create(file)?;
    match held.try_lock() {
        Ok(()) => Ok(Some(held)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(error),
    }
}
