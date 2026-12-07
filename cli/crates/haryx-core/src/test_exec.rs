//! Writing fake programs for tests.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

/// Writes `body` to `path` as an executable, without this process ever holding `path` open for
/// writing. A test that writes a script and then runs it can fail with "Text file busy" (ETXTBSY):
/// another test thread that forks at that moment gives its child a copy of the write descriptor,
/// which stays open until that child execs. `/bin/sh` writes the file here instead.
pub(crate) fn write_exec(path: &Path, body: &str) {
    let mut child = Command::new("/bin/sh")
        .args(["-c", "cat > \"$1\" && chmod 755 \"$1\"", "sh"])
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(body.as_bytes())
        .unwrap();
    assert!(
        child.wait().unwrap().success(),
        "writing {}",
        path.display()
    );
}
