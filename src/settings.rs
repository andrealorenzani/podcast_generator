// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Settings kept in `config.json`: cost limits, model size, actors, pronunciation lists.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use serde::{Deserialize, Serialize};

use crate::actors::Actors;
use crate::cost::Limits;
use crate::error::{Result, invalid};
use crate::store::{read_json_or_default, write_json};
use crate::text::Language;
use crate::text::normalize::Pronunciation;

const MAX_PRONUNCIATIONS: usize = 500;

/// The two selectable speech models, both Apache-2.0.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModelSize {
    #[default]
    #[serde(rename = "1.7B")]
    Large,
    #[serde(rename = "0.6B")]
    Small,
}

impl ModelSize {
    /// Model identifier on Hugging Face.
    pub fn base_model(self) -> &'static str {
        match self {
            ModelSize::Large => "Qwen/Qwen3-TTS-12Hz-1.7B-Base",
            ModelSize::Small => "Qwen/Qwen3-TTS-12Hz-0.6B-Base",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PronunciationLists {
    pub it: Vec<Pronunciation>,
    pub en: Vec<Pronunciation>,
}

impl PronunciationLists {
    pub fn for_language(&self, language: Language) -> &[Pronunciation] {
        match language {
            Language::It => &self.it,
            Language::En => &self.en,
        }
    }

    fn validate(&self) -> Result<()> {
        for list in [&self.it, &self.en] {
            if list.len() > MAX_PRONUNCIATIONS {
                return Err(invalid(format!(
                    "a pronunciation list has at most {MAX_PRONUNCIATIONS} entries"
                )));
            }
            for entry in list {
                let bad = |s: &str| s.trim().is_empty() || s.chars().count() > 100;
                if bad(&entry.word) || bad(&entry.say) {
                    return Err(invalid(
                        "each pronunciation needs a word and how to say it (at most 100 characters)",
                    ));
                }
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub limits: Limits,
    pub model_size: ModelSize,
    pub actors: Actors,
    pub pronunciations: PronunciationLists,
    /// The owner has read that rented machines receive his recordings or voices.
    pub upload_notice_accepted: bool,
    /// The old single speed of 0.4.0 (any GPU). Read as a fallback until a training
    /// writes [`Config::training_speed`]; never written again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub training_hours_per_epoch: Option<f64>,
    /// GPU hours per epoch and hour of audio, as the last training measured it, with the
    /// GPU model it was measured on.
    pub training_speed: Option<TrainingSpeed>,
    /// What the owner rented last: the starting point of the next form.
    pub last_rental: Option<LastRental>,
    /// Every take gets a cleaned and levelled copy (REQ-136). On unless the owner turns
    /// it off.
    pub clean_takes: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            limits: Limits::default(),
            model_size: ModelSize::default(),
            actors: Actors::default(),
            pronunciations: PronunciationLists::default(),
            upload_notice_accepted: false,
            training_hours_per_epoch: None,
            training_speed: None,
            last_rental: None,
            clean_takes: true,
        }
    }
}

/// The speed measured by a finished training, on one GPU model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrainingSpeed {
    pub gpu: String,
    pub hours_per_epoch: f64,
}

/// The choices of the last rental the owner confirmed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LastRental {
    pub provider: crate::providers::ProviderKind,
    pub gpu_name: String,
    pub disk_gb: u32,
    pub max_hours: f64,
    pub wait_hours: f64,
}

impl Config {
    /// The measured speed that applies to `gpu`: the one measured on the same GPU model,
    /// else the old 0.4.0 value (which knew no GPU) until a training measures again.
    pub fn speed_for(&self, gpu: Option<&str>) -> Option<f64> {
        match (&self.training_speed, gpu) {
            (Some(speed), Some(gpu)) if speed.gpu.eq_ignore_ascii_case(gpu) => {
                Some(speed.hours_per_epoch)
            }
            (Some(_), _) => None,
            (None, _) => self.training_hours_per_epoch,
        }
    }
}

/// The settings the Settings popup can change.
#[derive(Debug, Clone, Deserialize)]
pub struct SettingsChange {
    pub limits: Option<Limits>,
    pub model_size: Option<ModelSize>,
    pub pronunciations: Option<PronunciationLists>,
    #[serde(default)]
    pub clean_takes: Option<bool>,
}

/// The configuration in memory, saved at every change.
pub struct ConfigStore {
    path: PathBuf,
    config: Mutex<Config>,
}

impl ConfigStore {
    pub fn open(path: PathBuf) -> Result<Self> {
        let config = Mutex::new(read_json_or_default(&path)?);
        Ok(ConfigStore { path, config })
    }

    fn lock(&self) -> MutexGuard<'_, Config> {
        self.config.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn get(&self) -> Config {
        self.lock().clone()
    }

    /// Applies a change and saves it; nothing changes if the change or the save fails.
    pub fn update<T>(&self, change: impl FnOnce(&mut Config) -> Result<T>) -> Result<T> {
        let mut current = self.lock();
        let mut next = current.clone();
        let out = change(&mut next)?;
        write_json(&self.path, &next)?;
        *current = next;
        Ok(out)
    }

    pub fn apply(&self, change: SettingsChange) -> Result<()> {
        if let Some(limits) = &change.limits {
            limits.validate()?;
        }
        if let Some(lists) = &change.pronunciations {
            lists.validate()?;
        }
        self.update(|config| {
            if let Some(limits) = change.limits {
                config.limits = limits;
            }
            if let Some(size) = change.model_size {
                config.model_size = size;
            }
            if let Some(lists) = change.pronunciations {
                config.pronunciations = lists;
            }
            if let Some(clean) = change.clean_takes {
                config.clean_takes = clean;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // covers: REQ-006
    #[test]
    fn only_the_two_models_can_be_selected() {
        assert_eq!(Config::default().model_size, ModelSize::Large);
        for (json, id) in [
            ("\"1.7B\"", "Qwen/Qwen3-TTS-12Hz-1.7B-Base"),
            ("\"0.6B\"", "Qwen/Qwen3-TTS-12Hz-0.6B-Base"),
        ] {
            let size: ModelSize = serde_json::from_str(json).unwrap();
            assert_eq!(size.base_model(), id);
        }
        assert!(serde_json::from_str::<ModelSize>("\"xtts-v2\"").is_err());
    }

    // covers: REQ-136
    #[test]
    fn cleaning_is_on_by_default_also_in_an_old_config() {
        assert!(Config::default().clean_takes);
        let old: Config = serde_json::from_str(r#"{"model_size":"0.6B"}"#).unwrap();
        assert!(old.clean_takes);
    }

    // covers: REQ-003, REQ-011, REQ-071
    #[test]
    fn changes_are_validated_and_saved() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.json");
        let store = ConfigStore::open(path.clone()).unwrap();
        let limits = Limits {
            max_price_per_hour: 0.4,
            max_hours: 3.0,
            spending_limit: 2.0,
        };
        let lists = PronunciationLists {
            it: vec![Pronunciation {
                word: "Qwen".into(),
                say: "cuen".into(),
            }],
            en: vec![],
        };
        store
            .apply(SettingsChange {
                limits: Some(limits),
                model_size: Some(ModelSize::Small),
                pronunciations: Some(lists),
                clean_takes: Some(false),
            })
            .unwrap();
        let reloaded = ConfigStore::open(path).unwrap().get();
        assert_eq!(reloaded.limits.max_hours, 3.0);
        assert!(!reloaded.clean_takes);
        assert_eq!(reloaded.model_size, ModelSize::Small);
        assert_eq!(reloaded.pronunciations.for_language(Language::It).len(), 1);
        assert!(
            reloaded
                .pronunciations
                .for_language(Language::En)
                .is_empty()
        );

        let bad_limits = SettingsChange {
            limits: Some(Limits {
                max_price_per_hour: -1.0,
                ..limits
            }),
            model_size: None,
            pronunciations: None,
            clean_takes: None,
        };
        assert!(store.apply(bad_limits).is_err());
        let bad_list = SettingsChange {
            limits: None,
            model_size: None,
            pronunciations: Some(PronunciationLists {
                it: vec![],
                en: vec![Pronunciation {
                    word: " ".into(),
                    say: "x".into(),
                }],
            }),
            clean_takes: None,
        };
        assert!(store.apply(bad_list).is_err());
        assert_eq!(store.get().limits.max_hours, 3.0);
    }
}
