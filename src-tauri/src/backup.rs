use crate::digest::FileDigest;
use crate::error::{Error, Result};
use crate::guard::{is_backup_id, is_oem_inf};
use crate::model::Device;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// Every device that used `old_inf` before the update; rollback re-reads what they use now.
    pub instance_ids: Vec<String>,
    pub device_name: String,
    /// Package the devices used before the update (`oem7.inf`).
    pub old_inf: String,
    pub old_version: String,
    /// What was exported, checked before a rollback. Empty in backups made before this was recorded.
    #[serde(default)]
    pub files: Vec<FileDigest>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub id: String,
    pub created_unix: u64,
    /// `recent`, `created` or `skipped`.
    pub restore_point: String,
    pub entries: Vec<Entry>,
}

pub fn dir_for(root: &Path, id: &str) -> Result<PathBuf> {
    if !is_backup_id(id) {
        return Err(Error::Denied("Identificador de backup inválido".into()));
    }
    Ok(root.join(id))
}

/// Folder inside a backup that holds one exported package.
pub fn package_dir(backup: &Path, inf: &str) -> PathBuf {
    backup.join(inf.trim_end_matches(".inf").trim_end_matches(".INF"))
}

/// `pnputil` installs `*.inf` from the top of the package folder, so a folder without one cannot
/// restore anything. Checked before a rollback deletes the driver that is working now.
pub fn package_is_restorable(pkg: &Path) -> bool {
    std::fs::read_dir(pkg).is_ok_and(|entries| {
        entries.flatten().any(|e| {
            e.file_type().is_ok_and(|t| t.is_file())
                && e.path()
                    .extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("inf"))
        })
    })
}

/// One entry per third-party package in use. Inbox drivers are skipped: they are not in the store
/// as `oem*.inf`, so the restore point is their only way back.
pub fn plan_entries(devices: &[Device], target_ids: &[String]) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    for d in devices
        .iter()
        .filter(|d| target_ids.contains(&d.instance_id) && is_oem_inf(&d.inf))
    {
        match entries
            .iter_mut()
            .find(|e| e.old_inf.eq_ignore_ascii_case(&d.inf))
        {
            Some(e) => e.instance_ids.push(d.instance_id.clone()),
            None => entries.push(Entry {
                instance_ids: vec![d.instance_id.clone()],
                device_name: d.name.clone(),
                old_inf: d.inf.clone(),
                old_version: d.version.clone(),
                files: Vec::new(),
            }),
        }
    }
    entries
}

pub fn write_manifest(root: &Path, m: &Manifest) -> Result<()> {
    let dir = dir_for(root, &m.id)?;
    std::fs::create_dir_all(&dir)?;
    // Written aside, flushed and renamed: a crash or a full disk while writing must not leave half a
    // manifest, because this record is the only way back to the exported drivers.
    let tmp = dir.join("manifest.json.tmp");
    let mut file = std::fs::File::create(&tmp)?;
    file.write_all(&serde_json::to_vec_pretty(m)?)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(tmp, dir.join("manifest.json"))?;
    Ok(())
}

pub fn read_manifest(root: &Path, id: &str) -> Result<Manifest> {
    let raw = std::fs::read(dir_for(root, id)?.join("manifest.json"))?;
    let m: Manifest = serde_json::from_slice(&raw)?;
    if m.id != id {
        return Err(Error::Parse("manifesto não corresponde ao backup".into()));
    }
    // The manifest sits in a folder an attacker may once have written to; only plain `oemN.inf`
    // names may reach a path join or pnputil.
    if let Some(bad) = m.entries.iter().find(|e| !is_oem_inf(&e.old_inf)) {
        return Err(Error::Parse(format!(
            "nome de INF inválido no manifesto: {}",
            bad.old_inf
        )));
    }
    Ok(m)
}

/// A backup folder whose manifest could not be read. Its exported drivers may still be on disk.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Unreadable {
    pub id: String,
    pub reason: String,
}

/// A manifest plus what it costs on disk, which is measured on every read and never stored.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listed {
    #[serde(flatten)]
    pub manifest: Manifest,
    pub size_bytes: u64,
}

#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listing {
    /// Newest first.
    pub backups: Vec<Listed>,
    /// Reported instead of hidden, so a damaged backup never reads as "no backup".
    pub unreadable: Vec<Unreadable>,
}

/// Bytes below `dir`. Links are not followed and unreadable entries count as zero: this is a hint for
/// the user, not a check.
fn size_of(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|e| !crate::sys::is_reparse_point(&e.path()))
        .map(|e| match e.metadata() {
            Ok(m) if m.is_dir() => size_of(&e.path()),
            Ok(m) => m.len(),
            Err(_) => 0,
        })
        .sum()
}

/// One corrupt backup neither hides the others nor disappears.
pub fn list(root: &Path) -> Listing {
    let mut out = Listing::default();
    let Ok(rd) = std::fs::read_dir(root) else {
        return out;
    };
    let ids = rd
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|id| is_backup_id(id) && root.join(id).is_dir());
    for id in ids {
        match read_manifest(root, &id) {
            Ok(manifest) => out.backups.push(Listed {
                size_bytes: size_of(&root.join(&id)),
                manifest,
            }),
            Err(e) => out.unreadable.push(Unreadable {
                id,
                reason: match e {
                    // The manifest is written before anything is installed, so this run changed nothing.
                    Error::Io(io) if io.kind() == std::io::ErrorKind::NotFound => {
                        "sem manifest.json, a cópia parou antes da instalação".into()
                    }
                    other => other.to_string(),
                },
            }),
        }
    }
    out.backups
        .sort_by_key(|b| std::cmp::Reverse(b.manifest.created_unix));
    out.unreadable.sort_by(|a, b| b.id.cmp(&a.id));
    out
}

/// Removes one backup folder. Only the folder named by a valid id is touched, and a junction is
/// refused: deleting through one would remove whatever it points at.
pub fn delete(root: &Path, id: &str) -> Result<()> {
    let dir = dir_for(root, id)?;
    if !dir.is_dir() {
        return Err(Error::Denied("Backup não encontrado".into()));
    }
    if crate::sys::is_reparse_point(&dir) {
        return Err(Error::Denied(format!(
            "{} é um link/junção; recusando apagar",
            dir.display()
        )));
    }
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(id: &str, inf: &str) -> Device {
        Device {
            instance_id: id.into(),
            inf: inf.into(),
            version: "1.0".into(),
            ..Default::default()
        }
    }

    fn tmp(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("driverix-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn plans_one_entry_per_third_party_package_with_every_device() {
        let devices = [
            dev("a", "oem7.inf"),
            dev("b", "oem7.inf"),
            dev("c", "netrasa.inf"),
            dev("d", "oem9.inf"),
        ];
        let ids: Vec<String> = ["a", "b", "c"].iter().map(|s| s.to_string()).collect();
        let plan = plan_entries(&devices, &ids);
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].old_inf, "oem7.inf");
        assert_eq!(plan[0].instance_ids, vec!["a", "b"]);
    }

    #[test]
    fn a_tampered_manifest_cannot_smuggle_a_path_through_the_inf_name() {
        let root = tmp("tamper");
        for evil in [
            r"C:\attacker\pkg",
            r"..\..\x",
            "oem7.inf\\..\\..\\y",
            "notoem.inf",
        ] {
            let m = Manifest {
                id: "7".into(),
                created_unix: 1,
                restore_point: "x".into(),
                entries: vec![Entry {
                    instance_ids: vec![],
                    device_name: String::new(),
                    old_inf: evil.into(),
                    old_version: String::new(),
                    files: vec![],
                }],
            };
            write_manifest(&root, &m).unwrap();
            assert!(read_manifest(&root, "7").is_err(), "accepted {evil}");
            assert!(list(&root).backups.is_empty());
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn manifest_round_trips_and_lists_newest_first() {
        let root = tmp("rt");
        for (id, t) in [("100", 100), ("200", 200)] {
            let m = Manifest {
                id: id.into(),
                created_unix: t,
                restore_point: "created".into(),
                entries: vec![],
            };
            write_manifest(&root, &m).unwrap();
        }
        let all = list(&root).backups;
        assert_eq!(
            all.iter()
                .map(|b| b.manifest.id.as_str())
                .collect::<Vec<_>>(),
            ["200", "100"]
        );
        assert_eq!(read_manifest(&root, "100").unwrap().created_unix, 100);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_damaged_manifest_is_reported_next_to_the_good_backups() {
        let root = tmp("damaged");
        let good = Manifest {
            id: "100".into(),
            created_unix: 100,
            restore_point: "created".into(),
            entries: vec![],
        };
        write_manifest(&root, &good).unwrap();
        // Cut in the middle, as a power loss during a plain write leaves it.
        std::fs::create_dir_all(root.join("200")).unwrap();
        std::fs::write(root.join("200").join("manifest.json"), b"{\"id\": \"20").unwrap();
        // Exported drivers, but the run ended before the manifest was written.
        std::fs::create_dir_all(root.join("300").join("oem7")).unwrap();
        let all = list(&root);
        assert_eq!(all.backups.len(), 1);
        assert_eq!(all.backups[0].manifest, good);
        let ids: Vec<&str> = all.unreadable.iter().map(|u| u.id.as_str()).collect();
        assert_eq!(ids, ["300", "200"]);
        assert!(all.unreadable[0].reason.contains("sem manifest.json"));
        assert!(all.unreadable[1].reason.contains("dados inválidos"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_size_counts_every_file_of_the_backup() {
        let root = tmp("size");
        let m = Manifest {
            id: "100".into(),
            created_unix: 100,
            restore_point: "created".into(),
            entries: vec![],
        };
        write_manifest(&root, &m).unwrap();
        let manifest = list(&root).backups[0].size_bytes;
        assert!(manifest > 0);
        let nested = root.join("100").join("oem7").join("x64");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(nested.join("a.sys"), vec![0u8; 5000]).unwrap();
        std::fs::write(root.join("100").join("oem7").join("a.inf"), b"abc").unwrap();
        assert_eq!(list(&root).backups[0].size_bytes, manifest + 5003);
        let json = serde_json::to_value(list(&root)).unwrap();
        assert_eq!(json["backups"][0]["sizeBytes"], manifest + 5003);
        assert_eq!(json["backups"][0]["createdUnix"], 100);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_write_that_fails_half_way_keeps_the_previous_manifest() {
        let root = tmp("atomic");
        let mut m = Manifest {
            id: "9".into(),
            created_unix: 1,
            restore_point: "created".into(),
            entries: vec![],
        };
        write_manifest(&root, &m).unwrap();
        // A directory in the way of the temporary file makes the next write fail before the rename.
        std::fs::create_dir_all(root.join("9").join("manifest.json.tmp")).unwrap();
        m.created_unix = 2;
        assert!(write_manifest(&root, &m).is_err());
        assert_eq!(read_manifest(&root, "9").unwrap().created_unix, 1);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rejects_ids_that_escape_the_backup_root() {
        let root = tmp("esc");
        assert!(dir_for(&root, "..").is_err());
        assert!(read_manifest(&root, "../x").is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_manifest_claiming_another_id_is_rejected() {
        let root = tmp("id");
        let m = Manifest {
            id: "5".into(),
            created_unix: 1,
            restore_point: "x".into(),
            entries: vec![],
        };
        write_manifest(&root, &m).unwrap();
        std::fs::rename(root.join("5"), root.join("6")).unwrap();
        assert!(read_manifest(&root, "6").is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn package_dir_drops_the_extension() {
        assert_eq!(
            package_dir(Path::new("b"), "oem7.inf"),
            Path::new("b").join("oem7")
        );
    }

    #[test]
    fn delete_removes_only_the_named_backup() {
        let root = tmp("delete");
        let keep = root.join("1");
        std::fs::create_dir_all(&keep).unwrap();
        let victim = root.join("2");
        std::fs::create_dir_all(&victim).unwrap();
        std::fs::write(victim.join("manifest.json"), b"{}").unwrap();
        delete(&root, "2").unwrap();
        assert!(!victim.exists());
        assert!(keep.exists());
    }

    #[test]
    fn delete_refuses_ids_that_are_not_backup_ids_and_missing_backups() {
        let root = tmp("delete-bad");
        assert!(delete(&root, "../etc").is_err());
        assert!(delete(&root, "99").is_err());
    }
}
