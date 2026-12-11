// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Everything that involves Vast.ai: credit, prices, rented jobs, leftover machines.

use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use uuid::Uuid;

use super::App;
use crate::cloud_render::{self, CloudRender, MIXED_WARNING};
use crate::cost::{Purpose, Quote, QuoteRequest};
use crate::error::{Result, refused};
use crate::generation::{Manifest, Origin, plan};
use crate::jobs::{Job, Kind, Monitor};
use crate::rental::{Rental, destroy_and_confirm, leftovers};
use crate::secrets::Secret;
use crate::training::{self, TrainingRun};
use crate::vast::{BASE_URL, CloudApi, Instance, OfferFilter, VastClient};

/// Gives a connection to the cloud provider for a key.
pub trait CloudProvider: Send + Sync {
    fn connect(&self, key: Secret) -> Result<Box<dyn CloudApi>>;
}

/// The real Vast.ai.
pub struct VastProvider;

impl CloudProvider for VastProvider {
    fn connect(&self, key: Secret) -> Result<Box<dyn CloudApi>> {
        Ok(Box::new(VastClient::new(
            BASE_URL,
            key,
            Duration::from_secs(2),
        )?))
    }
}

pub const UPLOAD_NOTICE: &str = "Your recordings (and, for cloud rendering, your voice model and \
the episode text) are copied to a computer run by a third party. They are removed when the \
machine is destroyed, but the host may keep a copy.";
const PREPAID_REMINDER: &str =
    "Vast.ai is prepaid: add only a small credit and keep auto top-up off.";

fn timer_notice(hours: f64) -> String {
    format!(
        "A timer on the rented machine destroys it after {hours} hours, even if this laptop is off. \
         It relies on the key Vast.ai gives each machine; this has not yet been confirmed on the \
         live service, so check your Vast.ai page after an interrupted job."
    )
}

#[derive(Debug, Serialize)]
pub struct Credit {
    pub usd: f64,
    pub reminder: &'static str,
}

impl App {
    fn cloud_api(&self) -> Result<Box<dyn CloudApi>> {
        let key = self
            .keys
            .get()
            .ok_or_else(|| refused("enter your Vast.ai API key in Settings first"))?;
        self.cloud.connect(key)
    }

    pub fn credit(&self) -> Result<Credit> {
        Ok(Credit {
            usd: self.cloud_api()?.credit()?,
            reminder: PREPAID_REMINDER,
        })
    }

    /// Searches the cheapest fitting offer and turns it into a quote.
    fn quote(
        &self,
        purpose: Purpose,
        gpu_ram_gb: u32,
        disk_gb: u32,
        estimated_hours: f64,
        mut notices: Vec<String>,
    ) -> Result<Quote> {
        let config = self.config.get();
        let offers = self.cloud_api()?.search_offers(&OfferFilter {
            min_gpu_ram_gb: gpu_ram_gb,
            max_price_per_hour: config.limits.max_price_per_hour,
            disk_gb,
        })?;
        let offer = offers
            .into_iter()
            .min_by(|a, b| a.price_per_hour.total_cmp(&b.price_per_hour))
            .ok_or_else(|| {
                refused(format!(
                    "no {gpu_ram_gb} GB machine is offered under {:.2} USD per hour right now: \
                     try later or raise the limit in Settings",
                    config.limits.max_price_per_hour
                ))
            })?;
        notices.push(UPLOAD_NOTICE.to_string());
        notices.push(timer_notice(config.limits.max_hours));
        self.quotes.issue(
            QuoteRequest {
                purpose,
                offer,
                estimated_hours,
                limits: config.limits,
                model_size: config.model_size,
                notices,
            },
            self.system.now(),
        )
    }

    /// The owner's click: takes the quote, and records that he has read about uploads.
    fn confirm(&self, quote: Uuid, accept_upload_notice: bool) -> Result<Quote> {
        let config = self.config.get();
        if !config.upload_notice_accepted && !accept_upload_notice {
            return Err(refused(format!(
                "confirm that you have read this first: {UPLOAD_NOTICE}"
            )));
        }
        let quote =
            self.quotes
                .confirm(quote, &config.limits, config.model_size, self.system.now())?;
        self.config.update(|c| {
            c.upload_notice_accepted = true;
            Ok(())
        })?;
        Ok(quote)
    }

    pub fn training_quote(&self, voice: Uuid, trial: bool) -> Result<Quote> {
        training::allowed(&self.data, voice, trial)?;
        self.quote(
            Purpose::Training { voice, trial },
            training::GPU_RAM_GB,
            training::REMOTE_DISK_GB,
            training::estimated_hours(trial),
            Vec::new(),
        )
    }

    pub fn start_training(
        self: &Arc<Self>,
        quote_id: Uuid,
        accept_upload_notice: bool,
    ) -> Result<Job> {
        let quote = self.confirm(quote_id, accept_upload_notice)?;
        let Purpose::Training { voice, trial } = quote.purpose else {
            return Err(refused("this price is not for a training"));
        };
        let api = self.cloud_api()?;
        let name = crate::recording::load_set(&self.data, voice)?.name;
        let title = if trial {
            format!("Trial training of {name}")
        } else {
            format!("Training of {name}")
        };
        let app = self.clone();
        self.jobs.submit(
            Kind::Training,
            Some(voice),
            title,
            Box::new(move |job| {
                TrainingRun {
                    data: &app.data,
                    rental: app.rental(api.as_ref()),
                    engines: app.engines.as_ref(),
                }
                .run(&quote, voice, trial, job.id, job)
            }),
        )
    }

    fn rental<'a>(&'a self, api: &'a dyn CloudApi) -> Rental<'a> {
        Rental {
            api,
            shells: self.shells.as_ref(),
            ledger: &self.ledger,
            system: self.system.as_ref(),
            timing: self.timing,
        }
    }

    /// The manifest the episode would be rendered with now.
    fn cloud_plan(
        &self,
        episode: Uuid,
    ) -> Result<(Manifest, Vec<crate::generation::ResolvedVoice>, String)> {
        let (meta, segments) = self.script(episode)?;
        let names: Vec<&str> = segments.iter().map(|s| s.actor.as_str()).collect();
        let voices = self.resolve_voices(&names, meta.language, None)?;
        let folder = self.data.episode(episode);
        let previous = Manifest::load(&folder)?;
        let manifest = plan(
            &segments,
            &voices,
            meta.language,
            previous.as_ref(),
            &folder,
        )?;
        Ok((manifest, voices, meta.title))
    }

    pub fn cloud_quote(&self, episode: Uuid) -> Result<Quote> {
        let (manifest, _, _) = self.cloud_plan(episode)?;
        if manifest.pending() == 0 {
            return Err(refused(
                "every line is already generated: there is nothing to rent",
            ));
        }
        let characters: usize = manifest
            .lines
            .iter()
            .filter(|l| l.state == crate::generation::LineState::Pending)
            .map(|l| l.text.chars().count())
            .sum();
        let model = self.config.get().model_size;
        let hours = cloud_render::estimated_hours(characters as f64 / 14.0, model);
        let notices = if manifest.done_by(Origin::Local) > 0 {
            vec![MIXED_WARNING.to_string()]
        } else {
            Vec::new()
        };
        self.quote(
            Purpose::Render { episode },
            cloud_render::gpu_ram_gb(model),
            cloud_render::REMOTE_DISK_GB,
            hours,
            notices,
        )
    }

    pub fn cloud_encode(
        self: &Arc<Self>,
        quote_id: Uuid,
        accept_upload_notice: bool,
    ) -> Result<Job> {
        let quote = self.confirm(quote_id, accept_upload_notice)?;
        let Purpose::Render { episode } = quote.purpose else {
            return Err(refused("this price is not for an episode"));
        };
        // A local job on the same episode would write the same files.
        if self.jobs.is_active(episode) {
            return Err(refused("stop the job on this episode first"));
        }
        let api = self.cloud_api()?;
        let title = self.cloud_plan(episode)?.2;
        let app = self.clone();
        self.jobs.submit(
            Kind::CloudRender,
            Some(episode),
            format!("Cloud encoding of {title}"),
            Box::new(move |job| {
                job.progress(0.0, "checking the voices");
                let (mut manifest, voices, title) = app.cloud_plan(episode)?;
                CloudRender {
                    rental: app.rental(api.as_ref()),
                    episode: &app.data.episode(episode),
                    work: &app.data.job_work(job.id),
                    title: &title,
                }
                .run(&quote, &mut manifest, &voices, job.id, job)
            }),
        )
    }

    fn instances_in_use(&self) -> Vec<u64> {
        self.jobs
            .list()
            .into_iter()
            .filter(|j| j.state.is_active())
            .filter_map(|j| j.instance_id)
            .collect()
    }

    /// Machines left over from earlier runs. Without a key there can be none.
    pub fn leftovers(&self) -> Result<Vec<Instance>> {
        if self.keys.get().is_none() {
            return Ok(Vec::new());
        }
        leftovers(self.cloud_api()?.as_ref(), &self.instances_in_use())
    }

    pub fn destroy_leftover(&self, instance: u64) -> Result<()> {
        let api = self.cloud_api()?;
        if !leftovers(api.as_ref(), &self.instances_in_use())?
            .iter()
            .any(|i| i.id == instance)
        {
            return Err(refused("this is not a leftover machine of this app"));
        }
        destroy_and_confirm(api.as_ref(), instance, self.timing)?;
        self.ledger.settle_instance(instance)
    }
}
