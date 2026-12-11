// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Every question the owner answers before a training, with its default and its effect
//! on time and cost.

use serde::{Deserialize, Serialize};

use crate::cost::{Limits, Needs, RentalInput, RentalOptions};
use crate::error::{Result, invalid};
use crate::settings::ModelSize;
use crate::text::Language;

/// What a training machine needs.
pub const NEEDS: Needs = Needs {
    gpu_ram_gb: 24,
    min_gpu_ram_gb: 16,
    disk_gb: 80,
    min_disk_gb: 40,
};
/// Renting and installing the software, in hours (estimate).
const SETUP_HOURS: f64 = 0.25;
/// Downloading the models and the results, in hours (estimate).
const DOWNLOAD_HOURS: f64 = 0.1;
/// GPU hours for one epoch over one hour of audio (estimate, not measured). A finished
/// training replaces it with what it really took.
pub const ASSUMED_HOURS_PER_EPOCH: f64 = 0.25;
const MAX_CHECKPOINTS: u32 = 5;

/// How thorough the training is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Detail {
    Quick,
    #[default]
    Standard,
    Detailed,
    Maximum,
}

impl Detail {
    pub const ALL: [Detail; 4] = [
        Detail::Quick,
        Detail::Standard,
        Detail::Detailed,
        Detail::Maximum,
    ];

    /// Passes over the recordings.
    pub fn epochs(self) -> u32 {
        match self {
            Detail::Quick => 3,
            Detail::Standard => 6,
            Detail::Detailed => 10,
            Detail::Maximum => 15,
        }
    }

    pub fn effect(self) -> &'static str {
        match self {
            Detail::Quick => "fastest and cheapest; the voice may sound less like you",
            Detail::Standard => "a good balance",
            Detail::Detailed => "closer to your voice; takes longer and costs more",
            Detail::Maximum => {
                "longest and most expensive; may start to copy the recordings too closely, so \
                 compare several checkpoints"
            }
        }
    }
}

/// The answers as they come from the page; anything left out takes the default.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct TrainingInput {
    pub detail: Option<Detail>,
    /// How many checkpoints to compare by ear at the end.
    pub checkpoints: Option<u32>,
    pub languages: Option<Vec<Language>>,
    /// A short run on a few clips that checks the whole chain.
    pub trial: bool,
    pub model_size: Option<ModelSize>,
    pub batch_size: Option<u32>,
    pub learning_rate: Option<f64>,
    #[serde(flatten)]
    pub rental: RentalInput,
}

/// The complete answers about the training itself.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    pub detail: Detail,
    pub epochs: u32,
    pub checkpoints: u32,
    pub languages: Vec<Language>,
    pub trial: bool,
    pub batch_size: u32,
    pub learning_rate: f64,
}

/// The languages chosen, without repetitions; both by default.
pub fn chosen_languages(languages: Option<&[Language]>) -> Result<Vec<Language>> {
    let all = [Language::It, Language::En];
    let chosen: Vec<Language> = match languages {
        None => all.to_vec(),
        Some(list) => all.into_iter().filter(|l| list.contains(l)).collect(),
    };
    if chosen.is_empty() {
        Err(invalid("choose at least one language to train"))
    } else {
        Ok(chosen)
    }
}

impl TrainingInput {
    /// Fills in the defaults and checks every answer.
    pub fn resolve(
        &self,
        default_model: ModelSize,
        limits: &Limits,
    ) -> Result<(Plan, ModelSize, RentalOptions)> {
        let detail = self.detail.unwrap_or_default();
        // A trial is one pass and one result, whatever the detail.
        let epochs = if self.trial { 1 } else { detail.epochs() };
        let checkpoints = if self.trial {
            1
        } else {
            self.checkpoints.unwrap_or(2)
        };
        if !(1..=MAX_CHECKPOINTS.min(epochs)).contains(&checkpoints) {
            return Err(invalid(format!(
                "choose from 1 to {} checkpoints to compare",
                MAX_CHECKPOINTS.min(epochs)
            )));
        }
        let batch_size = self.batch_size.unwrap_or(2);
        if !(1..=8).contains(&batch_size) {
            return Err(invalid("the batch size must be from 1 to 8"));
        }
        let learning_rate = self.learning_rate.unwrap_or(2e-6);
        if !(1e-7..=1e-4).contains(&learning_rate) {
            return Err(invalid(
                "the learning rate must be from 0.0000001 to 0.0001",
            ));
        }
        let plan = Plan {
            detail,
            epochs,
            checkpoints,
            languages: chosen_languages(self.languages.as_deref())?,
            trial: self.trial,
            batch_size,
            learning_rate,
        };
        let rental = self.rental.resolve(NEEDS, limits)?;
        Ok((plan, self.model_size.unwrap_or(default_model), rental))
    }
}

/// Size of the models the rented machine downloads (estimate).
pub fn model_gb(model: ModelSize) -> f64 {
    match model {
        ModelSize::Large => 10.0,
        ModelSize::Small => 7.0,
    }
}

/// Hours of the setup of the machine and of the download of the results (estimates).
pub const fn fixed_hours() -> (f64, f64) {
    (SETUP_HOURS, DOWNLOAD_HOURS)
}

/// Hours of the training itself. `hours_per_epoch` is per hour of audio.
pub fn work_hours(epochs: u32, audio_hours: f64, hours_per_epoch: f64, model: ModelSize) -> f64 {
    let size = match model {
        ModelSize::Large => 1.0,
        ModelSize::Small => 0.6,
    };
    f64::from(epochs) * audio_hours * hours_per_epoch * size
}

/// Estimated hours of rental. `hours_per_epoch` is per hour of audio.
pub fn estimated_hours(
    epochs: u32,
    audio_hours: f64,
    hours_per_epoch: f64,
    model: ModelSize,
) -> f64 {
    SETUP_HOURS + DOWNLOAD_HOURS + work_hours(epochs, audio_hours, hours_per_epoch, model)
}

/// What a finished training says about the speed, if the numbers make sense.
pub fn measured_hours_per_epoch(
    training_seconds: u64,
    epochs: u32,
    audio_hours: f64,
) -> Option<f64> {
    let work = f64::from(epochs) * audio_hours;
    let measured = training_seconds as f64 / 3600.0 / work;
    (work > 0.0 && (0.02..=20.0).contains(&measured)).then_some(measured)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolve(input: &TrainingInput) -> Result<(Plan, ModelSize, RentalOptions)> {
        input.resolve(ModelSize::Large, &Limits::default())
    }

    // covers: REQ-090, REQ-027
    #[test]
    fn every_question_has_a_default() {
        let (plan, model, rental) = resolve(&TrainingInput::default()).unwrap();
        assert_eq!(plan.detail, Detail::Standard);
        assert_eq!((plan.epochs, plan.checkpoints), (6, 2));
        assert_eq!(plan.languages, vec![Language::It, Language::En]);
        assert!(!plan.trial);
        // The wait for the download is a question like the others.
        assert_eq!(rental.wait_hours, 3.0);
        assert_eq!((plan.batch_size, plan.learning_rate), (2, 2e-6));
        assert_eq!(model, ModelSize::Large);
        assert_eq!((rental.min_gpu_ram_gb, rental.disk_gb), (24, 80));
        assert_eq!((rental.max_price_per_hour, rental.max_hours), (0.60, 6.0));
        let epochs: Vec<u32> = Detail::ALL.iter().map(|d| d.epochs()).collect();
        assert_eq!(epochs, vec![3, 6, 10, 15]);
        assert!(Detail::ALL.iter().all(|d| !d.effect().is_empty()));
    }

    // covers: REQ-090, REQ-095
    #[test]
    fn every_answer_can_be_changed_and_is_checked() {
        let input: TrainingInput = serde_json::from_str(
            r#"{"detail":"maximum","checkpoints":4,"languages":["en","en"],
                "wait_hours":8,"model_size":"0.6B","batch_size":4,
                "learning_rate":0.00001,"gpu_name":"RTX 4090","min_gpu_ram_gb":48,
                "disk_gb":200,"max_price_per_hour":1.2,"max_hours":12,"offer_id":5}"#,
        )
        .unwrap();
        let (plan, model, rental) = resolve(&input).unwrap();
        assert_eq!((plan.epochs, plan.checkpoints), (15, 4));
        assert_eq!(plan.languages, vec![Language::En]);
        assert_eq!(rental.wait_hours, 8.0);
        assert_eq!(model, ModelSize::Small);
        assert_eq!(rental.gpu_name.as_deref(), Some("RTX 4090"));
        assert_eq!((rental.disk_gb, rental.offer_id), (200, Some(5)));
        // A trial is one pass whatever else is chosen.
        let trial = TrainingInput {
            trial: true,
            ..input
        };
        let (plan, _, _) = resolve(&trial).unwrap();
        assert_eq!((plan.epochs, plan.checkpoints), (1, 1));
        for bad in [
            r#"{"detail":"quick","checkpoints":4}"#,
            r#"{"checkpoints":0}"#,
            r#"{"languages":[]}"#,
            r#"{"batch_size":0}"#,
            r#"{"learning_rate":1.0}"#,
            r#"{"disk_gb":5}"#,
        ] {
            let input: TrainingInput = serde_json::from_str(bad).unwrap();
            assert!(resolve(&input).is_err(), "{bad}");
        }
    }

    // covers: REQ-090
    #[test]
    fn more_detail_and_more_audio_take_longer_and_a_measure_replaces_the_guess() {
        let hours = |epochs, audio, k| estimated_hours(epochs, audio, k, ModelSize::Large);
        assert!(hours(15, 1.0, 0.25) > hours(3, 1.0, 0.25));
        assert!(hours(6, 2.0, 0.25) > hours(6, 1.0, 0.25));
        assert!(estimated_hours(6, 1.0, 0.25, ModelSize::Small) < hours(6, 1.0, 0.25));
        // 6 epochs over 1 h of audio took 3 h: half an hour per epoch.
        assert_eq!(measured_hours_per_epoch(3 * 3600, 6, 1.0), Some(0.5));
        assert_eq!(measured_hours_per_epoch(1, 6, 1.0), None);
        assert_eq!(measured_hours_per_epoch(3600, 0, 1.0), None);
        assert!(model_gb(ModelSize::Large) > model_gb(ModelSize::Small));
    }
}
