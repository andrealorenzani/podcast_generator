// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Saved voices: one folder each, with the checkpoint, a reference clip, the pinned
//! versions and a checksum of every file. Export and import as one tar file.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{Error, Result, invalid, refused};
use crate::store::{
    DataDir, copy_tree, create_private_dir, is_safe_relative, list_files, read_json, sha256_file,
    write_atomic, write_json,
};
use crate::text::Language;

pub(crate) const META: &str = "voice.json";
const REFERENCE: &str = "reference.wav";
const CHECKPOINT: &str = "checkpoint";
/// One reference clip per language and emotional style (0.6.1).
const REFERENCES: &str = "references";
const REFERENCES_FILE: &str = "references.json";
const HOW_TO_LOAD: &str = "how-to-load.txt";
/// Reference clips are chosen between these lengths, the nearest to the target.
const CLIP_MIN_SECONDS: f64 = 3.0;
const CLIP_MAX_SECONDS: f64 = 10.0;
const CLIP_TARGET_SECONDS: f64 = 6.0;
/// Limits of an imported file.
const MAX_IMPORT_BYTES: u64 = 20 * 1024 * 1024 * 1024;
const MAX_IMPORT_FILES: usize = 500;

/// Written consent of a person other than the owner, as confirmed by the owner.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Consent {
    pub person: String,
    /// Date of the consent, `YYYY-MM-DD`.
    pub date: String,
}

/// A voice is either the owner's or needs a recorded consent.
pub fn check_consent(owner: bool, consent: Option<&Consent>) -> Result<()> {
    if owner {
        return Ok(());
    }
    let valid_date = |d: &str| {
        let b = d.as_bytes();
        b.len() == 10
            && b.iter().enumerate().all(|(i, c)| match i {
                4 | 7 => *c == b'-',
                _ => c.is_ascii_digit(),
            })
    };
    match consent {
        Some(c) if !c.person.trim().is_empty() && c.person.len() <= 200 && valid_date(&c.date) => {
            Ok(())
        }
        _ => Err(refused(
            "a voice of another person needs their written consent: enter their name and the date",
        )),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileSum {
    pub path: String,
    #[serde(default)]
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceMeta {
    pub id: Uuid,
    pub name: String,
    /// Speaker name inside the checkpoint.
    pub speaker: String,
    pub languages: Vec<Language>,
    pub base_model: String,
    pub base_revision: String,
    /// Versions of the software that made the voice.
    pub runtime: BTreeMap<String, String>,
    /// Which checkpoint of the training was chosen.
    pub checkpoint: String,
    pub reference_text: String,
    pub owner: bool,
    pub consent: Option<Consent>,
    pub created: u64,
    #[serde(default)]
    pub files: Vec<FileSum>,
}

impl VoiceMeta {
    /// Changes whenever the weights change, so that old clips are not reused.
    pub fn fingerprint(&self) -> String {
        let weights: Vec<&str> = self.files.iter().map(|f| f.sha256.as_str()).collect();
        crate::store::sha256_hex(weights.join(",").as_bytes())
    }
}

pub fn model_dir(data: &DataDir, id: Uuid) -> PathBuf {
    data.voice(id).join(CHECKPOINT)
}

pub fn reference_file(data: &DataDir, id: Uuid) -> PathBuf {
    data.voice(id).join(REFERENCE)
}

pub fn load(data: &DataDir, id: Uuid) -> Result<VoiceMeta> {
    let path = data.voice(id).join(META);
    if !path.exists() {
        return Err(Error::NotFound("no such voice model".into()));
    }
    read_json(&path)
}

pub fn list(data: &DataDir) -> Result<Vec<VoiceMeta>> {
    let mut out = Vec::new();
    for entry in fs::read_dir(data.voices())? {
        let entry = entry?;
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if let Ok(meta) = read_json::<VoiceMeta>(&entry.path().join(META)) {
            out.push(meta);
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    Ok(out)
}

/// Checks every file of a voice folder against its recorded checksum.
fn verify_folder(folder: &Path, meta: &VoiceMeta) -> Result<()> {
    if meta.files.is_empty() {
        return Err(invalid("the voice has no files"));
    }
    for file in &meta.files {
        if !is_safe_relative(&file.path) {
            return Err(invalid("the voice lists a file outside its folder"));
        }
        let path = folder.join(&file.path);
        if !path.is_file() || sha256_file(&path)? != file.sha256 {
            return Err(invalid(format!(
                "the voice '{}' is damaged: {} does not match its checksum; import a backup",
                meta.name, file.path
            )));
        }
    }
    Ok(())
}

/// Loads a voice and verifies its files before use.
pub fn verify(data: &DataDir, id: Uuid) -> Result<VoiceMeta> {
    let meta = load(data, id)?;
    verify_folder(&data.voice(id), &meta)?;
    Ok(meta)
}

/// A take that could become the reference clip of a style.
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    pub language: Language,
    pub style: String,
    /// The audio to copy: the cleaned copy when there is one.
    pub source: PathBuf,
    pub text: String,
    pub seconds: f64,
    /// File name of the take, for the record.
    pub take: String,
}

/// What `references.json` says about one clip.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClipInfo {
    pub language: Language,
    pub style: String,
    /// Path inside the voice folder.
    pub file: String,
    pub text: String,
    pub seconds: f64,
    pub take: String,
}

/// The reference clip of each language and style: a take with its text, 3 to 10 seconds
/// long, the closest to 6 seconds; the earlier one when two are equally close.
pub fn choose_references(candidates: &[Candidate]) -> Vec<&Candidate> {
    let mut best: Vec<&Candidate> = Vec::new();
    for item in candidates {
        let fits = (CLIP_MIN_SECONDS..=CLIP_MAX_SECONDS).contains(&item.seconds)
            && !item.text.trim().is_empty();
        if !fits {
            continue;
        }
        let distance = |c: &Candidate| (c.seconds - CLIP_TARGET_SECONDS).abs();
        match best
            .iter_mut()
            .find(|c| c.language == item.language && c.style == item.style)
        {
            Some(current) => {
                if distance(item) < distance(current) {
                    *current = item;
                }
            }
            None => best.push(item),
        }
    }
    best
}

/// Where the reference clip of a language and style lives, inside the voice folder.
fn clip_path(language: Language, style: &str) -> String {
    format!("{REFERENCES}/{}/{style}.wav", language.code())
}

/// Copies the chosen clips into `staging` and writes `references.json`.
fn write_references(staging: &Path, candidates: &[Candidate]) -> Result<()> {
    let mut infos = Vec::new();
    for item in choose_references(candidates) {
        let file = clip_path(item.language, &item.style);
        // The style comes from the script file, so it is checked before it names a file.
        if !is_safe_relative(&file) {
            continue;
        }
        let target = staging.join(&file);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(&item.source, &target)?;
        infos.push(ClipInfo {
            language: item.language,
            style: item.style.clone(),
            file,
            text: item.text.clone(),
            seconds: item.seconds,
            take: item.take.clone(),
        });
    }
    if !infos.is_empty() {
        write_json(&staging.join(REFERENCES_FILE), &infos)?;
    }
    Ok(())
}

/// The plain text note that goes with the folder.
fn how_to_load(meta: &VoiceMeta) -> String {
    let runtime: String = meta
        .runtime
        .iter()
        .map(|(name, version)| format!("  {name} {version}\n"))
        .collect();
    format!(
        "Voice '{name}' (private)\n\n\
         This folder is a trained voice. It does not need the app that made it.\n\
         Keep it private: the voice belongs to the person who recorded it, and using it\n\
         needs their consent.\n\n\
         Base model: {model}\nBase model revision: {revision}\n\
         Speaker name in the checkpoint: {speaker}\nCheckpoint chosen: {checkpoint}\n\
         Software versions that made it:\n{runtime}\n\
         Files:\n\
         \x20 checkpoint/            the model files (Qwen3-TTS custom voice)\n\
         \x20 reference.wav          the default reference clip; its text is reference_text in voice.json\n\
         \x20 references/<lang>/     one reference clip per language and emotional style\n\
         \x20 references.json        the text, length and source take of each clip\n\
         \x20 voice.json             settings and the SHA-256 of every file\n\n\
         To load it with the qwen-tts package of the version above:\n\
         \x20 model = Qwen3TTSModel.from_pretrained(\"checkpoint\")\n\
         \x20 model.generate_custom_voice(text=..., speaker=\"{speaker}\", language=\"Italian\")\n\
         To check the files, compare the SHA-256 of each file with voice.json.\n",
        name = meta.name,
        model = meta.base_model,
        revision = meta.base_revision,
        speaker = meta.speaker,
        checkpoint = meta.checkpoint,
    )
}

/// The reference clips of a voice for the engine; empty for voices made before 0.6.1.
#[derive(Debug, Clone, Default)]
pub struct StyleSet {
    /// The base model that clones the reference.
    pub model: String,
    pub clips: Vec<(ClipInfo, PathBuf)>,
}

impl StyleSet {
    pub fn find(&self, language: Language, style: &str) -> Option<&(ClipInfo, PathBuf)> {
        self.clips
            .iter()
            .find(|(info, _)| info.language == language && info.style == style)
    }
}

pub fn style_set(data: &DataDir, id: Uuid, meta: &VoiceMeta) -> StyleSet {
    let folder = data.voice(id);
    let infos: Vec<ClipInfo> = read_json(&folder.join(REFERENCES_FILE)).unwrap_or_default();
    StyleSet {
        model: meta.base_model.clone(),
        clips: infos
            .into_iter()
            .filter(|info| is_safe_relative(&info.file))
            .map(|info| {
                let path = folder.join(&info.file);
                (info, path)
            })
            .collect(),
    }
}

/// Folder 0700 and files 0600, so that only the owner reads the voice. Does nothing
/// outside Unix.
fn make_private(folder: &Path) -> Result<()> {
    for path in list_files(folder)? {
        crate::store::set_mode(&folder.join(path), 0o600)?;
    }
    fn dirs(folder: &Path) -> Result<()> {
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                dirs(&entry.path())?;
            }
        }
        crate::store::set_mode(folder, 0o700)?;
        Ok(())
    }
    dirs(folder)
}

/// Moves a complete staging folder into place, replacing an older version of the voice.
fn put_in_place(data: &DataDir, staging: &Path, id: Uuid) -> Result<()> {
    let target = data.voice(id);
    let old = data.voices().join(format!(".old-{id}"));
    if target.exists() {
        let _ = fs::remove_dir_all(&old);
        fs::rename(&target, &old)?;
    }
    fs::rename(staging, &target)?;
    let _ = fs::remove_dir_all(&old);
    Ok(())
}

/// Creates the folder of a new voice from a downloaded checkpoint.
pub fn install(
    data: &DataDir,
    meta: VoiceMeta,
    checkpoint: &Path,
    reference: &Path,
) -> Result<VoiceMeta> {
    install_with_references(data, meta, checkpoint, reference, &[])
}

/// Like [`install`], with the takes that may become the reference clips of the styles.
pub fn install_with_references(
    data: &DataDir,
    mut meta: VoiceMeta,
    checkpoint: &Path,
    reference: &Path,
    candidates: &[Candidate],
) -> Result<VoiceMeta> {
    check_consent(meta.owner, meta.consent.as_ref())?;
    let staging = data.voices().join(format!(".new-{}", Uuid::new_v4()));
    let result = (|| -> Result<VoiceMeta> {
        copy_tree(checkpoint, &staging.join(CHECKPOINT))?;
        fs::copy(reference, staging.join(REFERENCE))?;
        write_references(&staging, candidates)?;
        write_atomic(&staging.join(HOW_TO_LOAD), how_to_load(&meta).as_bytes())?;
        meta.files = file_sums(&staging)?;
        write_json(&staging.join(META), &meta)?;
        make_private(&staging)?;
        put_in_place(data, &staging, meta.id)?;
        Ok(meta)
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    result
}

/// Every file of the folder with its size and SHA-256.
fn file_sums(folder: &Path) -> Result<Vec<FileSum>> {
    list_files(folder)?
        .into_iter()
        .map(|path| {
            let full = folder.join(&path);
            Ok(FileSum {
                size: fs::metadata(&full)?.len(),
                sha256: sha256_file(&full)?,
                path,
            })
        })
        .collect()
}

/// Writes the voice as one tar file into `folder`; returns the file.
pub fn export(data: &DataDir, id: Uuid, folder: &Path) -> Result<PathBuf> {
    let meta = verify(data, id)?;
    if !folder.is_absolute() || !folder.is_dir() {
        return Err(invalid(
            "choose an existing folder (full path) for the backup",
        ));
    }
    let safe_name: String = meta
        .name
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .take(40)
        .collect();
    let target = folder.join(format!("voice-{safe_name}-{}.tar", &id.to_string()[..8]));
    let file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&target)
        .map_err(|e| invalid(format!("cannot create {}: {e}", target.display())))?;
    let written = (|| -> Result<()> {
        crate::store::set_mode(&target, 0o600)?;
        let mut tar = tar::Builder::new(file);
        let source = data.voice(id);
        tar.append_path_with_name(source.join(META), META)?;
        for entry in &meta.files {
            tar.append_path_with_name(source.join(&entry.path), &entry.path)?;
        }
        tar.into_inner()?.sync_all()?;
        Ok(())
    })();
    if written.is_err() {
        let _ = fs::remove_file(&target);
    }
    written.map(|()| target)
}

/// Extracts only regular files with expected relative names.
fn unpack(archive: &Path, staging: &Path) -> Result<()> {
    let bad = |why: &str| invalid(format!("this is not a valid voice backup: {why}"));
    let mut tar = tar::Archive::new(fs::File::open(archive)?);
    let (mut files, mut bytes) = (0usize, 0u64);
    for entry in tar.entries()? {
        let mut entry = entry.map_err(|e| bad(&e.to_string()))?;
        let kind = entry.header().entry_type();
        let name = entry
            .path()
            .map_err(|_| bad("unreadable file name"))?
            .to_str()
            .ok_or_else(|| bad("unreadable file name"))?
            .to_string();
        let name = name.trim_end_matches('/');
        let expected = name == META
            || name == REFERENCE
            || name == REFERENCES_FILE
            || name == HOW_TO_LOAD
            || name == CHECKPOINT
            || name == REFERENCES
            || name.starts_with("checkpoint/")
            || name.starts_with("references/");
        if !is_safe_relative(name) || !expected {
            return Err(bad("unexpected file path"));
        }
        if kind.is_dir() {
            continue;
        }
        if !kind.is_file() {
            return Err(bad("links and special files are not allowed"));
        }
        files += 1;
        bytes = bytes.saturating_add(entry.size());
        if files > MAX_IMPORT_FILES || bytes > MAX_IMPORT_BYTES {
            return Err(bad("it is too large"));
        }
        let target = staging.join(name);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)?;
        std::io::copy(&mut entry, &mut out)?;
    }
    Ok(())
}

/// Reads a backup made by [`export`]. `consent` is required when the voice is not the
/// owner's and the backup has no record of it.
pub fn import(data: &DataDir, archive: &Path, consent: Option<Consent>) -> Result<VoiceMeta> {
    if !archive.is_absolute() || !archive.is_file() {
        return Err(invalid("choose the backup file (full path)"));
    }
    let staging = data.voices().join(format!(".new-{}", Uuid::new_v4()));
    create_private_dir(&staging)?;
    let result = (|| -> Result<VoiceMeta> {
        unpack(archive, &staging)?;
        let mut meta: VoiceMeta = read_json(&staging.join(META))
            .map_err(|_| invalid("this is not a voice backup: voice.json is missing or broken"))?;
        meta.consent = meta.consent.or(consent);
        check_consent(meta.owner, meta.consent.as_ref())?;
        verify_folder(&staging, &meta)?;
        // Files that the voice does not list must not slip in.
        if list_files(&staging)?.len() != meta.files.len() + 1 {
            return Err(invalid("this voice backup contains unexpected files"));
        }
        if data.voice(meta.id).exists() {
            return Err(refused(format!(
                "the voice '{}' is already here",
                meta.name
            )));
        }
        write_json(&staging.join(META), &meta)?;
        make_private(&staging)?;
        put_in_place(data, &staging, meta.id)?;
        Ok(meta)
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    result
}

pub fn remove(data: &DataDir, id: Uuid) -> Result<()> {
    load(data, id)?;
    fs::remove_dir_all(data.voice(id))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::sample_voice;

    fn setup() -> (tempfile::TempDir, DataDir, VoiceMeta) {
        let tmp = tempfile::tempdir().unwrap();
        let data = DataDir::open(tmp.path().join("data")).unwrap();
        let meta = sample_voice(&data, "Andrea");
        (tmp, data, meta)
    }

    // covers: REQ-034
    #[test]
    fn a_saved_voice_is_a_folder_with_pinned_versions_and_checksums() {
        let (_tmp, data, meta) = setup();
        let folder = data.voice(meta.id);
        for file in [
            "voice.json",
            "reference.wav",
            "checkpoint/model.safetensors",
        ] {
            assert!(folder.join(file).is_file(), "{file}");
        }
        let loaded = verify(&data, meta.id).unwrap();
        assert_eq!(loaded.base_revision.len(), 40);
        assert!(loaded.runtime.contains_key("qwen-tts"));
        assert_eq!(list(&data).unwrap().len(), 1);
        fs::write(folder.join("checkpoint/model.safetensors"), b"tampered").unwrap();
        assert!(
            verify(&data, meta.id)
                .unwrap_err()
                .to_string()
                .contains("damaged")
        );
    }

    // covers: REQ-035, REQ-039
    #[test]
    fn export_then_import_gives_the_same_voice() {
        let (tmp, data, meta) = setup();
        let disk = tmp.path().join("disk");
        fs::create_dir(&disk).unwrap();
        assert!(export(&data, meta.id, Path::new("relative")).is_err());
        let file = export(&data, meta.id, &disk).unwrap();
        // An existing backup is never overwritten.
        assert!(export(&data, meta.id, &disk).is_err());
        assert!(
            import(&data, &file, None)
                .unwrap_err()
                .to_string()
                .contains("already")
        );
        remove(&data, meta.id).unwrap();
        assert!(load(&data, meta.id).is_err());
        let back = import(&data, &file, None).unwrap();
        assert_eq!(back.fingerprint(), meta.fingerprint());
        verify(&data, back.id).unwrap();
    }

    /// A tar entry written by hand, so that hostile names can be expressed.
    fn raw_tar(path: &Path, name: &str, kind: tar::EntryType) {
        let mut header = tar::Header::new_gnu();
        header.as_mut_bytes()[..name.len()].copy_from_slice(name.as_bytes());
        header.set_entry_type(kind);
        header.set_size(0);
        header.set_mode(0o600);
        header.set_cksum();
        let mut tar = tar::Builder::new(fs::File::create(path).unwrap());
        tar.append(&header, std::io::empty()).unwrap();
        tar.finish().unwrap();
    }

    // covers: REQ-035, REQ-039
    #[test]
    fn hostile_backups_are_refused() {
        let (tmp, data, _meta) = setup();
        let archive = tmp.path().join("bad.tar");
        for (name, kind) in [
            ("../escape", tar::EntryType::Regular),
            ("/etc/passwd", tar::EntryType::Regular),
            ("checkpoint/../../escape", tar::EntryType::Regular),
            ("checkpoint/link", tar::EntryType::Symlink),
            ("checkpoint/hard", tar::EntryType::Link),
            ("other.sh", tar::EntryType::Regular),
        ] {
            raw_tar(&archive, name, kind);
            let error = import(&data, &archive, None).unwrap_err().to_string();
            assert!(
                error.contains("not a valid voice backup"),
                "{name}: {error}"
            );
        }
        raw_tar(&archive, "reference.wav", tar::EntryType::Regular);
        assert!(import(&data, &archive, None).is_err());
        fs::write(&archive, b"not a tar file at all").unwrap();
        assert!(import(&data, &archive, None).is_err());
        assert!(import(&data, Path::new("nope.tar"), None).is_err());
        assert!(!tmp.path().join("escape").exists());
        // No staging folder is left behind.
        assert_eq!(fs::read_dir(data.voices()).unwrap().count(), 1);
    }

    // covers: REQ-038
    #[test]
    fn another_persons_voice_needs_consent() {
        let (_tmp, data, mut meta) = setup();
        meta.id = Uuid::new_v4();
        meta.owner = false;
        let checkpoint = model_dir(&data, list(&data).unwrap()[0].id);
        let reference = checkpoint.parent().unwrap().join(REFERENCE);
        assert!(install(&data, meta.clone(), &checkpoint, &reference).is_err());
        for (person, date) in [
            ("", "2026-01-01"),
            ("Bea", "yesterday"),
            ("Bea", "2026/01/01"),
        ] {
            let consent = Consent {
                person: person.into(),
                date: date.into(),
            };
            assert!(check_consent(false, Some(&consent)).is_err());
        }
        meta.consent = Some(Consent {
            person: "Beatrice Rossi".into(),
            date: "2026-12-01".into(),
        });
        let saved = install(&data, meta.clone(), &checkpoint, &reference).unwrap();
        assert_eq!(load(&data, saved.id).unwrap().consent, meta.consent);
        // Installing again replaces the voice.
        install(&data, meta, &checkpoint, &reference).unwrap();
        assert_eq!(list(&data).unwrap().len(), 2);
    }

    fn candidate(language: Language, style: &str, seconds: f64, take: &str) -> Candidate {
        Candidate {
            language,
            style: style.into(),
            source: PathBuf::from(format!("{take}.wav")),
            text: format!("text of {take}"),
            seconds,
            take: take.into(),
        }
    }

    // covers: REQ-144
    #[test]
    fn the_reference_clip_is_the_take_nearest_to_six_seconds() {
        let list = [
            candidate(Language::It, "sad", 2.9, "too-short"),
            candidate(Language::It, "sad", 10.5, "too-long"),
            candidate(Language::It, "sad", 8.0, "far"),
            candidate(Language::It, "sad", 5.0, "first-near"),
            candidate(Language::It, "sad", 7.0, "second-near"),
            candidate(Language::En, "sad", 9.0, "english"),
            candidate(Language::It, "angry", 12.0, "none-fits"),
        ];
        let chosen: Vec<&str> = choose_references(&list)
            .iter()
            .map(|c| c.take.as_str())
            .collect();
        // Equal distance: the earlier take. A style with no fitting take has no clip.
        assert_eq!(chosen, vec!["first-near", "english"]);
        let mut empty = candidate(Language::It, "tender", 6.0, "no-text");
        empty.text = " ".into();
        assert!(choose_references(&[empty]).is_empty());
    }

    fn install_with_clips(tmp: &Path, data: &DataDir) -> VoiceMeta {
        let source = tmp.join("source");
        fs::create_dir_all(source.join("checkpoint")).unwrap();
        fs::write(source.join("checkpoint/model.safetensors"), b"weights").unwrap();
        fs::write(source.join("reference.wav"), b"reference").unwrap();
        fs::write(source.join("take.wav"), b"a cheerful take").unwrap();
        let mut meta = crate::testkit::sample_voice(data, "Seed");
        meta.id = Uuid::new_v4();
        meta.files.clear();
        let clips = [Candidate {
            language: Language::It,
            style: "cheerful".into(),
            source: source.join("take.wav"),
            text: "Che bella giornata.".into(),
            seconds: 6.0,
            take: "it-cheerful-t1.wav".into(),
        }];
        install_with_references(
            data,
            meta,
            &source.join("checkpoint"),
            &source.join("reference.wav"),
            &clips,
        )
        .unwrap()
    }

    // covers: REQ-146, REQ-144
    #[test]
    fn the_folder_holds_the_style_clips_and_a_note_to_load_it_elsewhere() {
        let (tmp, data, _seed) = setup();
        let meta = install_with_clips(tmp.path(), &data);
        let folder = data.voice(meta.id);
        let paths: Vec<&str> = meta.files.iter().map(|f| f.path.as_str()).collect();
        for expected in [
            "references/it/cheerful.wav",
            "references.json",
            "how-to-load.txt",
            "reference.wav",
        ] {
            assert!(paths.contains(&expected), "{expected}");
        }
        assert!(meta.files.iter().all(|f| f.size > 0));
        let note = fs::read_to_string(folder.join("how-to-load.txt")).unwrap();
        for needle in [
            meta.base_model.as_str(),
            meta.base_revision.as_str(),
            meta.speaker.as_str(),
            "qwen-tts 0.1.1",
            "SHA-256",
        ] {
            assert!(note.contains(needle), "{needle}");
        }
        let set = style_set(&data, meta.id, &meta);
        let (info, path) = set.find(Language::It, "cheerful").unwrap();
        assert_eq!(info.text, "Che bella giornata.");
        assert!(path.is_file());
        assert!(set.find(Language::En, "cheerful").is_none());
        // A voice without clips has an empty set, not an error.
        let (_tmp2, plain_data, plain) = setup();
        assert!(style_set(&plain_data, plain.id, &plain).clips.is_empty());
    }

    // covers: REQ-146
    #[test]
    fn export_and_import_carry_the_listed_files_only() {
        let (tmp, data, _seed) = setup();
        let meta = install_with_clips(tmp.path(), &data);
        let disk = tmp.path().join("disk");
        fs::create_dir(&disk).unwrap();
        let backup = export(&data, meta.id, &disk).unwrap();
        remove(&data, meta.id).unwrap();
        let back = import(&data, &backup, None).unwrap();
        assert_eq!(back.files.len(), meta.files.len());
        assert!(
            data.voice(back.id)
                .join("references/it/cheerful.wav")
                .is_file()
        );
        // A file the voice does not list is refused, even under an allowed name.
        remove(&data, meta.id).unwrap();
        let extra = tmp.path().join("extra.tar");
        let mut out = tar::Builder::new(fs::File::create(&extra).unwrap());
        let mut input = tar::Archive::new(fs::File::open(&backup).unwrap());
        for entry in input.entries().unwrap() {
            let entry = entry.unwrap();
            let mut header = entry.header().clone();
            let name = entry.path().unwrap().into_owned();
            out.append_data(&mut header, name, entry).unwrap();
        }
        let mut header = tar::Header::new_gnu();
        header.set_size(1);
        header.set_mode(0o600);
        out.append_data(&mut header, "references/it/extra.wav", &b"x"[..])
            .unwrap();
        out.finish().unwrap();
        let error = import(&data, &extra, None).unwrap_err().to_string();
        assert!(error.contains("unexpected files"), "{error}");
    }

    // covers: REQ-147
    // Unix only: Windows has no file modes and the step is skipped there (see the README).
    #[cfg(unix)]
    #[test]
    fn the_voice_folder_is_readable_only_by_the_owner() {
        use std::os::unix::fs::PermissionsExt;
        let (tmp, data, _seed) = setup();
        let meta = install_with_clips(tmp.path(), &data);
        let check = |data: &DataDir, id: Uuid| {
            let folder = data.voice(id);
            let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&folder), 0o700);
            assert_eq!(mode(&folder.join("references/it")), 0o700);
            for path in list_files(&folder).unwrap() {
                assert_eq!(mode(&folder.join(&path)), 0o600, "{path}");
            }
        };
        check(&data, meta.id);
        let disk = tmp.path().join("disk");
        fs::create_dir(&disk).unwrap();
        let backup = export(&data, meta.id, &disk).unwrap();
        remove(&data, meta.id).unwrap();
        let back = import(&data, &backup, None).unwrap();
        check(&data, back.id);
        // A failed install leaves no staged folder.
        let before = fs::read_dir(data.voices()).unwrap().count();
        let mut broken = meta.clone();
        broken.id = Uuid::new_v4();
        assert!(
            install(
                &data,
                broken,
                Path::new("/no/such/checkpoint"),
                Path::new("/no/ref")
            )
            .is_err()
        );
        assert_eq!(fs::read_dir(data.voices()).unwrap().count(), before);
    }
}
