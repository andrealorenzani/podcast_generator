// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The training data folder: `training-data/<voice name>/` holds the takes of one voice.
//!
//! The folder is named with the voice name, but the voice is identified by the UUID in
//! the `set.json` inside it, so a folder renamed by hand is found again. Nothing here
//! copies or deletes takes, except [`delete_takes`], which the owner confirms first.
//! `training-data/.index.json` keeps a copy of every `set.json` to tell a missing folder
//! from a voice that never existed.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use uuid::Uuid;

use super::RecordingSet;
use crate::actors::{same_name, validate_name};
use crate::error::{Error, Result, invalid, refused};
use crate::store::{DataDir, create_private_dir, read_json, write_json};
use crate::voices;

const INDEX: &str = ".index.json";
const SET: &str = "set.json";

fn index_path(data: &DataDir) -> PathBuf {
    data.training_data().join(INDEX)
}

fn read_index(data: &DataDir) -> BTreeMap<Uuid, RecordingSet> {
    read_json(&index_path(data)).unwrap_or_default()
}

fn write_index(data: &DataDir, index: &BTreeMap<Uuid, RecordingSet>) -> Result<()> {
    write_json(&index_path(data), index)
}

/// What a look at `training-data/` found.
#[derive(Debug, Default)]
pub struct Scan {
    /// Voices with exactly one folder.
    pub found: BTreeMap<Uuid, (PathBuf, RecordingSet)>,
    /// Voices whose identifier is in more than one folder: refused.
    pub duplicates: BTreeMap<Uuid, Vec<PathBuf>>,
    /// Every folder name in use, as written.
    pub names: Vec<String>,
}

/// Reads `training-data/*/set.json` and refreshes where each voice is.
pub fn scan(data: &DataDir) -> Scan {
    let mut every: BTreeMap<Uuid, Vec<(PathBuf, RecordingSet)>> = BTreeMap::new();
    let mut names = Vec::new();
    if let Ok(entries) = fs::read_dir(data.training_data()) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                names.push(name.to_string());
            }
            if let Ok(set) = read_json::<RecordingSet>(&path.join(SET)) {
                every.entry(set.id).or_default().push((path, set));
            }
        }
    }
    let mut scan = Scan {
        names,
        ..Scan::default()
    };
    for (id, mut list) in every {
        if list.len() == 1 {
            let (path, set) = list.remove(0);
            data.remember_folder(id, Some(path.clone()));
            scan.found.insert(id, (path, set));
        } else {
            data.remember_folder(id, None);
            list.sort_by(|a, b| a.0.cmp(&b.0));
            scan.duplicates
                .insert(id, list.into_iter().map(|(p, _)| p).collect());
        }
    }
    scan
}

/// The folder of a voice; a path that does not exist when it has none.
pub fn locate(data: &DataDir, id: Uuid) -> PathBuf {
    if let Some(path) = data.known_folder(id)
        && path.join(SET).is_file()
    {
        return path;
    }
    match scan(data).found.remove(&id) {
        Some((path, _)) => path,
        None => data.training_data().join(id.to_string()),
    }
}

fn name_taken(data: &DataDir, name: &str, except: Option<Uuid>) -> bool {
    let scanned = scan(data);
    let in_use = scanned.names.iter().any(|n| same_name(n, name))
        && !scanned
            .found
            .iter()
            .any(|(id, (path, _))| Some(*id) == except && same_folder(path, name));
    let indexed = read_index(data)
        .values()
        .any(|s| Some(s.id) != except && same_name(&s.name, name));
    in_use || indexed
}

fn same_folder(path: &Path, name: &str) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| same_name(n, name))
}

/// The name as it is used for a folder: trimmed and valid under the actor name rules.
pub fn check_name(name: &str) -> Result<String> {
    let name = name.trim();
    validate_name(name)?;
    Ok(name.to_string())
}

/// Makes the folder of a new voice and saves its `set.json`.
pub fn create(data: &DataDir, set: &RecordingSet) -> Result<PathBuf> {
    check_name(&set.name)?;
    if name_taken(data, &set.name, None) {
        return Err(refused(format!(
            "a voice or a takes folder called {} exists: choose another name",
            set.name
        )));
    }
    let folder = data.training_data().join(&set.name);
    create_private_dir(&folder)?;
    write_json(&folder.join(SET), set)?;
    data.remember_folder(set.id, Some(folder.clone()));
    let mut index = read_index(data);
    index.insert(set.id, set.clone());
    write_index(data, &index)?;
    Ok(folder)
}

/// Saves `set.json` of an existing folder (and the copy in the index).
pub fn save(data: &DataDir, set: &RecordingSet) -> Result<()> {
    let folder = locate(data, set.id);
    if !folder.join(SET).is_file() {
        return Err(Error::NotFound("no such recording".into()));
    }
    write_json(&folder.join(SET), set)?;
    let mut index = read_index(data);
    index.insert(set.id, set.clone());
    write_index(data, &index)
}

/// Every voice with a folder, oldest first (voices deleted by the owner are not here).
pub fn sets(data: &DataDir) -> Vec<RecordingSet> {
    let mut out: Vec<RecordingSet> = scan(data)
        .found
        .into_values()
        .map(|(_, set)| set)
        .filter(|s| !s.deleted)
        .collect();
    out.sort_by_key(|s| (s.created, s.id));
    out
}

/// The result of the one-time move of the 0.4.0 folders.
#[derive(Debug, Default, Serialize)]
pub struct Migration {
    pub moved: usize,
    pub problems: Vec<String>,
}

/// The name a 0.4.0 voice gets as a folder: its own when valid, else made valid.
fn migrated_name(old: &str) -> String {
    if validate_name(old).is_ok() {
        return old.to_string();
    }
    let mut name: String = old
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .take(40)
        .collect();
    if !name.chars().next().is_some_and(char::is_alphabetic) {
        name.insert_str(0, "Voice_");
    }
    if validate_name(&name).is_err() {
        name = format!("Voice_{}", name.trim_start_matches("Voice_"));
    }
    name
}

/// Moves `recordings/<id>/` to `training-data/<name>/`, once. Idempotent: what is
/// already moved is not there any more. A failure keeps the old folder.
pub fn migrate(data: &DataDir) -> Migration {
    let mut done = Migration::default();
    let Ok(entries) = fs::read_dir(data.legacy_recordings()) else {
        return done;
    };
    let mut old: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    old.sort();
    for path in old {
        let shown = path.display().to_string();
        let Ok(mut set) = read_json::<RecordingSet>(&path.join(SET)) else {
            done.problems
                .push(format!("{shown}: no readable set.json, left where it is"));
            continue;
        };
        let name = migrated_name(&set.name);
        if name_taken(data, &name, Some(set.id)) {
            done.problems.push(format!(
                "{shown}: the name {name} is used, left where it is"
            ));
            continue;
        }
        let target = data.training_data().join(&name);
        if let Err(error) = fs::rename(&path, &target) {
            done.problems.push(format!(
                "{shown}: cannot move it ({error}), left where it is"
            ));
            continue;
        }
        data.remember_folder(set.id, Some(target.clone()));
        if set.name != name {
            set.name = name;
            if let Err(error) = write_json(&target.join(SET), &set) {
                done.problems.push(format!(
                    "{}: moved, but the name is not saved: {error}",
                    target.display()
                ));
            }
        }
        let mut index = read_index(data);
        index.insert(set.id, set);
        if let Err(error) = write_index(data, &index) {
            done.problems
                .push(format!("the index of voices is not saved: {error}"));
        }
        done.moved += 1;
    }
    done
}

/// Gives back to a folder the name its `set.json` says (after an interrupted rename).
/// Returns how many folders were renamed.
pub fn repair_names(data: &DataDir) -> usize {
    let mut repaired = 0;
    for (path, set) in scan(data).found.into_values() {
        if path.file_name().and_then(|n| n.to_str()) == Some(set.name.as_str())
            || validate_name(&set.name).is_err()
            || name_taken(data, &set.name, Some(set.id))
        {
            continue;
        }
        let target = data.training_data().join(&set.name);
        if fs::rename(&path, &target).is_ok() {
            tracing::info!("takes folder {} renamed to {}", path.display(), set.name);
            data.remember_folder(set.id, Some(target));
            repaired += 1;
        }
    }
    repaired
}

/// Renames a voice: its folder first, then `set.json`, then the trained voice.
pub fn rename(data: &DataDir, id: Uuid, new_name: &str) -> Result<RecordingSet> {
    let name = check_name(new_name)?;
    let folder = locate(data, id);
    let mut set: RecordingSet =
        read_json(&folder.join(SET)).map_err(|_| Error::NotFound("no such recording".into()))?;
    if name_taken(data, &name, Some(id)) {
        return Err(refused(format!(
            "another voice is called {name}: choose another name"
        )));
    }
    let target = data.training_data().join(&name);
    if folder != target {
        fs::rename(&folder, &target)?;
    }
    data.remember_folder(id, Some(target));
    set.name = name.clone();
    save(data, &set)?;
    if let Ok(mut meta) = voices::load(data, id) {
        meta.name = name;
        write_json(&data.voice(id).join(voices::META), &meta)?;
    }
    Ok(set)
}

/// Why a voice cannot be recorded now.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "problem", rename_all = "lowercase")]
pub enum Problem {
    /// No folder holds the identifier of the voice.
    Missing { expected: String },
    /// Two or more folders do.
    Duplicate { folders: Vec<String> },
}

#[derive(Debug, Clone, Serialize)]
pub struct Trouble {
    pub id: Uuid,
    pub name: String,
    #[serde(flatten)]
    pub problem: Problem,
}

/// The voices that are known but cannot be used: missing or duplicated folders.
pub fn troubles(data: &DataDir) -> Vec<Trouble> {
    let scanned = scan(data);
    let mut out = Vec::new();
    for (id, folders) in &scanned.duplicates {
        let name = read_index(data)
            .get(id)
            .map_or_else(|| id.to_string(), |s| s.name.clone());
        out.push(Trouble {
            id: *id,
            name,
            problem: Problem::Duplicate {
                folders: folders.iter().map(|p| p.display().to_string()).collect(),
            },
        });
    }
    for (id, set) in read_index(data) {
        if !scanned.found.contains_key(&id) && !scanned.duplicates.contains_key(&id) {
            out.push(Trouble {
                id,
                name: set.name.clone(),
                problem: Problem::Missing {
                    expected: data.training_data().join(&set.name).display().to_string(),
                },
            });
        }
    }
    out
}

/// After a missing folder: starts again with an empty folder. A folder in the way is
/// kept under another name, never deleted.
pub fn start_again(data: &DataDir, id: Uuid) -> Result<RecordingSet> {
    let set = read_index(data)
        .remove(&id)
        .ok_or_else(|| Error::NotFound("no such recording".into()))?;
    if scan(data).found.contains_key(&id) || scan(data).duplicates.contains_key(&id) {
        return Err(refused(
            "the folder of this voice is there: nothing to start again",
        ));
    }
    let target = data.training_data().join(&set.name);
    if target.exists() {
        let short = &id.to_string()[..8];
        fs::rename(
            &target,
            data.training_data()
                .join(format!("{} (old-{short})", set.name)),
        )?;
    }
    create_private_dir(&target)?;
    write_json(&target.join(SET), &set)?;
    data.remember_folder(id, Some(target));
    Ok(set)
}

/// The takes of a deleted voice, waiting for the owner to delete them.
#[derive(Debug, Clone, Serialize)]
pub struct Orphan {
    pub id: Uuid,
    pub name: String,
    pub takes: usize,
}

fn count_wavs(folder: &Path) -> usize {
    let Ok(entries) = fs::read_dir(folder) else {
        return 0;
    };
    entries
        .flatten()
        .map(|e| {
            let path = e.path();
            if path.is_dir() {
                count_wavs(&path)
            } else {
                // A cleaned copy is not another take.
                let copy = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.ends_with(".clean.wav") || n.ends_with(".clean.part"));
                usize::from(!copy && path.extension().is_some_and(|x| x == "wav"))
            }
        })
        .sum()
}

pub fn orphans(data: &DataDir) -> Vec<Orphan> {
    scan(data)
        .found
        .into_values()
        .filter(|(_, set)| set.deleted)
        .map(|(path, set)| Orphan {
            id: set.id,
            name: set.name,
            takes: count_wavs(&path),
        })
        .collect()
}

/// The owner deletes a voice: the voice model goes, the takes stay (listed as takes
/// without a voice).
pub fn delete_voice(data: &DataDir, id: Uuid) -> Result<()> {
    let mut set: RecordingSet = read_json(&locate(data, id).join(SET))
        .map_err(|_| Error::NotFound("no such recording".into()))?;
    set.deleted = true;
    save(data, &set)?;
    if voices::load(data, id).is_ok() {
        voices::remove(data, id)?;
    }
    Ok(())
}

/// Deletes the takes of a deleted voice. The caller has asked the owner first.
pub fn delete_takes(data: &DataDir, id: Uuid) -> Result<()> {
    let (folder, set) = scan(data)
        .found
        .remove(&id)
        .ok_or_else(|| Error::NotFound("no such takes folder".into()))?;
    if !set.deleted {
        return Err(invalid("the voice is not deleted: delete the voice first"));
    }
    fs::remove_dir_all(&folder)?;
    data.remember_folder(id, None);
    let mut index = read_index(data);
    index.remove(&id);
    write_index(data, &index)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recording::{create_set, list_sets, load_set, takes};
    use crate::testkit::recorded_set;
    use crate::text::Language;

    fn data() -> (tempfile::TempDir, DataDir) {
        let tmp = tempfile::tempdir().unwrap();
        let data = DataDir::open(tmp.path()).unwrap();
        (tmp, data)
    }

    fn wavs(folder: &Path) -> usize {
        count_wavs(folder)
    }

    // covers: REQ-135
    #[test]
    fn count_wavs_ignores_clean_copies() {
        let tmp = tempfile::tempdir().unwrap();
        for name in ["a-t1.wav", "a-t1.clean.wav", "a-t1.clean.part", "b-t1.wav"] {
            fs::write(tmp.path().join(name), b"x").unwrap();
        }
        assert_eq!(count_wavs(tmp.path()), 2);
    }

    /// A voice as 0.4.0 stored it: `recordings/<id>/` with the takes of a set.
    fn legacy(data: &DataDir, name: &str, takes_count: usize) -> (Uuid, PathBuf) {
        let set = recorded_set(data, takes_count);
        let moved = data.legacy_recordings().join(set.id.to_string());
        fs::create_dir_all(data.legacy_recordings()).unwrap();
        fs::rename(locate(data, set.id), &moved).unwrap();
        let mut old = set.clone();
        old.name = name.to_string();
        write_json(&moved.join(SET), &old).unwrap();
        // Forget the new place: the app that is starting knows nothing yet.
        data.remember_folder(set.id, None);
        fs::remove_file(index_path(data)).unwrap();
        (set.id, moved)
    }

    // covers: REQ-122
    #[test]
    fn voice_names_are_safe_path_components() {
        let (_tmp, data) = data();
        for bad in [
            "",
            "  ",
            "../etc",
            "a/b",
            "a\\b",
            "..",
            "1abc",
            "my voice",
            "xml1",
            "discussion",
            "a.b",
        ] {
            assert!(check_name(bad).is_err(), "{bad}");
            assert!(create_set(&data, bad, true, None, 1).is_err(), "{bad}");
        }
        assert_eq!(check_name("  Andrea_2-b ").unwrap(), "Andrea_2-b");
        let set = create_set(&data, "Andrea", true, None, 1).unwrap();
        // Always one component, inside training-data, whatever the name.
        let folder = locate(&data, set.id);
        assert_eq!(folder.parent().unwrap(), data.training_data());
        assert_eq!(folder.file_name().unwrap(), "Andrea");
        // The same name ignoring case is refused.
        assert!(create_set(&data, "ANDREA", true, None, 1).is_err());
    }

    // covers: REQ-121
    #[test]
    fn takes_folder_is_found_by_voice_id_after_a_hand_rename() {
        let (tmp, data) = data();
        let set = recorded_set(&data, 3);
        fs::rename(
            data.training_data().join("Andrea"),
            data.training_data().join("Moved by hand"),
        )
        .unwrap();
        // A new start of the app: nothing is cached.
        let again = DataDir::open(tmp.path()).unwrap();
        assert_eq!(list_sets(&again).unwrap().len(), 1);
        assert_eq!(takes(&again, set.id, Language::It).unwrap().len(), 3);
        assert!(locate(&again, set.id).ends_with("Moved by hand"));
        // The name in set.json comes back at the next look (repair).
        assert_eq!(repair_names(&again), 1);
        assert!(locate(&again, set.id).ends_with("Andrea"));
        assert_eq!(takes(&again, set.id, Language::It).unwrap().len(), 3);
    }

    // covers: REQ-121
    #[test]
    fn migration_moves_each_voice_once_and_keeps_takes() {
        let (_tmp, data) = data();
        let (first, _) = legacy(&data, "Andrea", 4);
        let (second, _) = legacy(&data, "My voice!", 2);
        let before = wavs(&data.legacy_recordings());
        assert_eq!(before, 6);
        let done = migrate(&data);
        assert_eq!(
            (done.moved, done.problems.len()),
            (2, 0),
            "{:?}",
            done.problems
        );
        // The same number of takes, in the new place; nothing left behind.
        assert_eq!(wavs(&data.training_data()), before);
        assert_eq!(wavs(&data.legacy_recordings()), 0);
        assert_eq!(takes(&data, first, Language::It).unwrap().len(), 4);
        assert_eq!(takes(&data, second, Language::It).unwrap().len(), 2);
        // A name that is not valid is made valid, in set.json too.
        assert_eq!(load_set(&data, second).unwrap().name, "My_voice_");
        assert!(data.training_data().join("My_voice_").is_dir());
        // Running it again changes nothing.
        let again = migrate(&data);
        assert_eq!((again.moved, again.problems.len()), (0, 0));
        assert_eq!(wavs(&data.training_data()), before);
    }

    // covers: REQ-121
    #[test]
    fn migration_keeps_a_folder_it_cannot_move() {
        let (_tmp, data) = data();
        let (id, old) = legacy(&data, "Andrea", 2);
        // The name is already used by a folder that is not this voice.
        fs::create_dir_all(data.training_data().join("andrea")).unwrap();
        let done = migrate(&data);
        assert_eq!(done.moved, 0);
        assert_eq!(done.problems.len(), 1);
        assert!(old.join(SET).is_file());
        assert_eq!(wavs(&old), 2);
        assert!(!data.training_data().join("andrea").join(SET).exists());
        // A legacy folder without a readable set.json is listed and left.
        let junk = data.legacy_recordings().join("junk");
        fs::create_dir_all(&junk).unwrap();
        assert_eq!(migrate(&data).problems.len(), 2);
        assert!(junk.is_dir());
        let _ = id;
    }

    // covers: REQ-121
    #[test]
    fn missing_folder_is_reported_not_crashed() {
        let (_tmp, data) = data();
        let set = recorded_set(&data, 2);
        let folder = locate(&data, set.id);
        fs::rename(&folder, data.root().join("elsewhere")).unwrap();
        assert!(list_sets(&data).unwrap().is_empty());
        assert!(load_set(&data, set.id).is_err());
        assert!(takes(&data, set.id, Language::It).unwrap().is_empty());
        let troubles = troubles(&data);
        assert_eq!(troubles.len(), 1);
        assert!(
            matches!(&troubles[0].problem, Problem::Missing { expected } if expected.ends_with("Andrea"))
        );
        // Start again: an empty folder, and the voice records again.
        start_again(&data, set.id).unwrap();
        assert!(list_sets(&data).unwrap().iter().any(|s| s.id == set.id));
        assert!(troubles_of(&data).is_empty());
        assert!(takes(&data, set.id, Language::It).unwrap().is_empty());
        // The old takes were never touched.
        assert_eq!(wavs(&data.root().join("elsewhere")), 2);
        assert!(start_again(&data, set.id).is_err());
    }

    fn troubles_of(data: &DataDir) -> Vec<Trouble> {
        troubles(data)
    }

    // covers: REQ-121
    #[test]
    fn duplicate_voice_folders_are_refused() {
        let (_tmp, data) = data();
        let set = recorded_set(&data, 2);
        let copy = data.training_data().join("Andrea copy");
        fs::create_dir_all(&copy).unwrap();
        fs::copy(locate(&data, set.id).join(SET), copy.join(SET)).unwrap();
        data.remember_folder(set.id, None);
        // Neither folder is used.
        assert!(list_sets(&data).unwrap().is_empty());
        assert!(takes(&data, set.id, Language::It).unwrap().is_empty());
        let found = troubles(&data);
        assert!(matches!(&found[0].problem, Problem::Duplicate { folders } if folders.len() == 2));
        // The owner removes one: the voice is back with its takes.
        fs::remove_dir_all(&copy).unwrap();
        assert_eq!(takes(&data, set.id, Language::It).unwrap().len(), 2);
        assert!(troubles(&data).is_empty());
    }

    // covers: REQ-122
    #[test]
    fn rename_keeps_takes_and_updates_set_name() {
        let (_tmp, data) = data();
        let set = recorded_set(&data, 3);
        let renamed = rename(&data, set.id, " Bea ").unwrap();
        assert_eq!(renamed.name, "Bea");
        assert!(data.training_data().join("Bea").is_dir());
        assert!(!data.training_data().join("Andrea").exists());
        assert_eq!(load_set(&data, set.id).unwrap().name, "Bea");
        assert_eq!(takes(&data, set.id, Language::It).unwrap().len(), 3);
        // Only the case changes: allowed for the same voice.
        assert_eq!(rename(&data, set.id, "BEA").unwrap().name, "BEA");
        assert!(data.training_data().join("BEA").is_dir());
    }

    // covers: REQ-122
    #[test]
    fn rename_refuses_name_used_ignoring_case() {
        let (_tmp, data) = data();
        let first = recorded_set(&data, 1);
        let other = create_set(&data, "Bea", true, None, 2).unwrap();
        assert!(rename(&data, other.id, "andrea").is_err());
        assert!(rename(&data, other.id, "has space").is_err());
        assert!(rename(&data, other.id, "").is_err());
        assert_eq!(load_set(&data, other.id).unwrap().name, "Bea");
        assert!(data.training_data().join("Bea").is_dir());
        assert!(rename(&data, Uuid::new_v4(), "Nobody").is_err());
        let _ = first;
    }

    // covers: REQ-122
    #[test]
    fn interrupted_rename_is_repaired_at_next_scan() {
        let (_tmp, data) = data();
        let set = recorded_set(&data, 2);
        // The folder was renamed but set.json still has the old name: a crash between steps.
        fs::rename(
            data.training_data().join("Andrea"),
            data.training_data().join("Half"),
        )
        .unwrap();
        data.remember_folder(set.id, None);
        assert_eq!(takes(&data, set.id, Language::It).unwrap().len(), 2);
        assert_eq!(repair_names(&data), 1);
        assert!(data.training_data().join("Andrea").is_dir());
        assert_eq!(repair_names(&data), 0);
        assert_eq!(takes(&data, set.id, Language::It).unwrap().len(), 2);
    }

    // covers: REQ-122
    #[test]
    fn deleted_voice_keeps_its_takes_until_they_are_deleted() {
        let (_tmp, data) = data();
        let set = recorded_set(&data, 3);
        assert!(
            delete_takes(&data, set.id).is_err(),
            "the voice is not deleted yet"
        );
        delete_voice(&data, set.id).unwrap();
        assert!(list_sets(&data).unwrap().is_empty());
        let orphans = orphans(&data);
        assert_eq!((orphans.len(), orphans[0].takes), (1, 3));
        // The name is still taken by the takes.
        assert!(create_set(&data, "Andrea", true, None, 1).is_err());
        delete_takes(&data, set.id).unwrap();
        assert!(orphans_of(&data).is_empty());
        assert!(!data.training_data().join("Andrea").exists());
        assert!(create_set(&data, "Andrea", true, None, 1).is_ok());
    }

    fn orphans_of(data: &DataDir) -> Vec<Orphan> {
        orphans(data)
    }
}
