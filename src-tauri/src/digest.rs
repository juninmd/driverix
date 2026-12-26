//! SHA-256 of every file of an exported driver package, recorded when the backup is made and checked
//! before a rollback removes the driver that works now. It catches damaged, missing and stray files.
//! It is not a defence against someone who can also rewrite the manifest: the folder ACL is.

use crate::error::{Error, Result};
use crate::sys::is_reparse_point;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileDigest {
    /// Relative to the package folder, with `/` on every system.
    pub path: String,
    pub size: u64,
    /// Lowercase hex.
    pub sha256: String,
}

fn hash_file(path: &Path) -> Result<(u64, String)> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut size = 0u64;
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        size += n as u64;
    }
    let hash = hasher.finalize();
    Ok((size, hash.iter().map(|b| format!("{b:02x}")).collect()))
}

/// Every file below `package`, sorted by path. Links are refused: pnputil would follow them out of
/// the protected folder.
pub fn of_package(package: &Path) -> Result<Vec<FileDigest>> {
    fn walk(dir: &Path, prefix: &str, out: &mut Vec<FileDigest>) -> Result<()> {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let full = entry.path();
            let path = format!("{prefix}{}", entry.file_name().to_string_lossy());
            if is_reparse_point(&full) {
                return Err(Error::Denied(format!("{path} é um link")));
            }
            if entry.file_type()?.is_dir() {
                walk(&full, &format!("{path}/"), out)?;
            } else {
                let (size, sha256) = hash_file(&full)?;
                out.push(FileDigest { path, size, sha256 });
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(package, "", &mut out)?;
    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(out)
}

/// Compares the package on disk with what was recorded and names the first file that differs.
pub fn verify(package: &Path, recorded: &[FileDigest]) -> Result<()> {
    let now = of_package(package)?;
    let changed = recorded.iter().find(|f| !now.contains(f));
    let stray = now
        .iter()
        .find(|f| !recorded.iter().any(|r| r.path == f.path));
    match (changed, stray) {
        (Some(f), _) if now.iter().any(|n| n.path == f.path) => {
            Err(Error::Denied(format!("{} mudou desde a cópia", f.path)))
        }
        (Some(f), _) => Err(Error::Denied(format!("falta {}", f.path))),
        (None, Some(f)) => Err(Error::Denied(format!(
            "{} não fazia parte da cópia",
            f.path
        ))),
        (None, None) => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn package(tag: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("driverix-digest-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(p.join("x64")).unwrap();
        std::fs::write(p.join("a.inf"), b"abc").unwrap();
        std::fs::write(p.join("x64").join("a.sys"), vec![7u8; 200_000]).unwrap();
        p
    }

    #[test]
    fn records_every_file_with_a_known_hash() {
        let p = package("known");
        let files = of_package(&p).unwrap();
        let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, ["a.inf", "x64/a.sys"]);
        assert_eq!(files[0].size, 3);
        // The FIPS 180 example for "abc".
        assert_eq!(
            files[0].sha256,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(files[1].size, 200_000);
        verify(&p, &files).unwrap();
        std::fs::remove_dir_all(p).unwrap();
    }

    #[test]
    fn names_the_file_that_changed_is_missing_or_was_added() {
        let p = package("diff");
        let files = of_package(&p).unwrap();
        let why = || verify(&p, &files).unwrap_err().to_string();

        std::fs::write(p.join("extra.dll"), b"x").unwrap();
        assert_eq!(why(), "extra.dll não fazia parte da cópia");
        std::fs::remove_file(p.join("extra.dll")).unwrap();

        // Same size, one byte different.
        let mut sys = vec![7u8; 200_000];
        sys[150_000] = 8;
        std::fs::write(p.join("x64").join("a.sys"), sys).unwrap();
        assert_eq!(why(), "x64/a.sys mudou desde a cópia");

        std::fs::remove_file(p.join("x64").join("a.sys")).unwrap();
        assert_eq!(why(), "falta x64/a.sys");
        std::fs::remove_dir_all(p).unwrap();
    }
}
