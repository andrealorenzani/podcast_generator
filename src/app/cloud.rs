// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Renting from Vast.ai: credit, offers, quotes and the start of rented jobs.

use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use uuid::Uuid;

use super::App;
use super::offers::{ProviderLine, Run};
use crate::actors::Voice;
use crate::choices::{self, Choices};
use crate::cloud_render::{self, CloudRender, MIXED_WARNING};
use crate::cost::{
    Basis, Forecast, Purpose, Quote, QuoteRequest, RentalInput, RentalOptions, Work,
    estimate_total, forecast,
};
use crate::engine::VoiceSpec;
use crate::error::{Result, refused};
use crate::generation::{LineState, Manifest, Origin, ResolvedVoice, plan};
use crate::jobs::{Job, Kind, Monitor};
use crate::providers::{ProviderKind, gpuai, packetai, runpod};
use crate::rental::Rental;
use crate::secrets::Secret;
use crate::settings::{LastRental, ModelSize, TrainingSpeed};
use crate::training::{self, Detail, Done, Plan, TrainingInput, TrainingRun};
use crate::vast::{BASE_URL, CloudApi, Offer, OfferFilter, VastClient};

/// Gives a connection to a cloud provider for a key.
pub trait CloudProvider: Send + Sync {
    fn connect(&self, kind: ProviderKind, key: Secret) -> Result<Box<dyn CloudApi>>;
}

/// The real providers.
pub struct RealProviders;

impl CloudProvider for RealProviders {
    fn connect(&self, kind: ProviderKind, key: Secret) -> Result<Box<dyn CloudApi>> {
        let backoff = Duration::from_secs(2);
        Ok(match kind {
            ProviderKind::Vast => Box::new(VastClient::new(BASE_URL, key, backoff)?),
            ProviderKind::GpuAi => {
                Box::new(gpuai::GpuAiClient::new(gpuai::BASE_URL, key, backoff)?)
            }
            ProviderKind::PacketAi => Box::new(packetai::PacketAiClient::new(
                packetai::BASE_URL,
                key,
                backoff,
                packetai::default_key_file(),
            )?),
            ProviderKind::RunPod => {
                Box::new(runpod::RunPodClient::new(runpod::BASE_URL, key, backoff)?)
            }
        })
    }
}

pub const UPLOAD_NOTICE: &str = "Your recordings, and for cloud rendering and training your voice \
model (with the episode text when rendering), are copied to a computer run by a third party. The \
trained model or the episode audio stays there until this computer has downloaded it. Everything \
is removed when the machine is destroyed, but the host may keep a copy.";
const PREPAID_REMINDER: &str =
    "Vast.ai is prepaid: add only a small credit and keep auto top-up off.";

const TRIAL_ADVICE: &str = "You have not run the short trial yet. It costs little and checks the \
whole chain before the long training.";

fn timer_notice(kind: ProviderKind, max_hours: f64, wait_hours: f64) -> String {
    if kind != ProviderKind::Vast {
        return format!(
            "The machine is destroyed as soon as this computer has downloaded and checked the results. \
             If this computer is off, the app is closed or the download fails when the job ends, the machine \
             waits up to {wait_hours} hours, billed; what ends it then is described in the warning \
             below. A job not finished after {max_hours} hours is stopped by a limit on the machine, and \
             this computer destroys the machine when it can."
        );
    }
    format!(
        "The machine is destroyed as soon as this computer has downloaded and checked the results. \
         If this computer is off, the app is closed or the download fails when the job ends, the \
         machine waits {wait_hours} hours, billed, and then destroys itself: results not \
         downloaded by then are lost. A job not finished after {max_hours} hours is stopped and \
         its machine destroyed. A timer on the machine does this with the key Vast.ai gives each \
         machine; this has not yet been confirmed on the live service, so check your Vast.ai page \
         after an interrupted job."
    )
}

#[derive(Debug, Serialize)]
pub struct Credit {
    pub usd: f64,
    pub reminder: &'static str,
}

/// An offer with what the whole job would cost on it.
#[derive(Debug, Serialize)]
pub struct OfferView {
    #[serde(flatten)]
    pub offer: Offer,
    pub estimated_hours: f64,
    pub estimated_total: f64,
}

/// What one detail level of training would mean.
#[derive(Debug, Serialize)]
pub struct Preset {
    pub detail: Detail,
    pub epochs: u32,
    pub effect: &'static str,
    pub hours: f64,
    /// On the preselected offer.
    pub cost: Option<f64>,
}

/// The offers that fit the owner's choices.
#[derive(Debug, Serialize)]
pub struct Offers {
    /// Cheapest first, of every provider with a key.
    pub offers: Vec<OfferView>,
    /// The one used unless the owner picks another.
    pub selected: Option<OfferRef>,
    /// Providers that could not be asked, and why.
    pub notes: Vec<String>,
    pub rental: RentalOptions,
    pub estimated_hours: f64,
    pub model_size: ModelSize,
    /// Training only.
    pub plan: Option<Plan>,
    pub presets: Vec<Preset>,
    /// `true` once a training has measured how long an epoch takes on this GPU model.
    pub speed_measured: bool,
    /// The dropdowns of the form: from the offers, or the app's own lists.
    pub choices: Choices,
    /// Every provider with a key: its state, and the error of a failed search.
    pub providers: Vec<ProviderLine>,
}

/// What Check costs shows: time and cost on the offer the form starts from. Nothing is
/// rented, reserved or quoted.
#[derive(Debug, Serialize)]
pub struct CostCheck {
    pub forecast: Forecast,
    pub offer: Offer,
    pub notes: Vec<String>,
    pub choices: Choices,
    pub providers: Vec<ProviderLine>,
}

/// How long a search that is running is waited for before asking again.
const SEARCH_WAIT: Duration = Duration::from_secs(40);

/// A list older than this is searched again (it is renewed at every Send to a provider).
const MAX_LIST_AGE: Duration = Duration::from_secs(600);

/// Asks a provider for its offers; they carry the provider that gave them.
fn ask(api: &dyn CloudApi, kind: ProviderKind, filter: &OfferFilter) -> Result<Vec<Offer>> {
    Ok(api
        .search_offers(filter)?
        .into_iter()
        .map(|o| Offer {
            provider: kind,
            ..o
        })
        .collect())
}

/// An offer of a provider.
#[derive(Debug, Clone, Serialize)]
pub struct OfferRef {
    pub provider: ProviderKind,
    pub id: u64,
}

/// Hours of audio the training goes through; a trial goes through a handful of clips only.
fn training_audio_hours(report: &training::CheckReport, trial: bool) -> f64 {
    let share = if trial {
        (12.0 / report.clips.max(1) as f64).min(1.0)
    } else {
        1.0
    };
    report.minutes / 60.0 * share
}

/// Size in bytes of the 48 kHz, 24-bit, mono clips that are sent (estimate).
fn audio_bytes(hours: f64) -> u64 {
    (hours * 3600.0 * 48_000.0 * 3.0) as u64
}

/// A job about to be priced.
struct Request {
    rental: RentalOptions,
    hours: f64,
    /// Bytes sent to the machine (estimate).
    upload_bytes: u64,
    model_gb: f64,
    model_size: ModelSize,
}

/// The picked offer, or the best one to start from (the owner's last rental if it still
/// fits, else the cheapest).
fn pick(offers: &[Offer], rental: &RentalOptions, last: Option<&LastRental>) -> Result<Offer> {
    match rental.offer_id {
        Some(id) => offers
            .iter()
            .find(|o| o.id == id && rental.provider.is_none_or(|p| p == o.provider))
            .cloned()
            .ok_or_else(|| refused("that offer is gone: look at the offers again")),
        None => choices::best_offer(offers, last)
            .map(|i| offers[i].clone())
            .ok_or_else(|| {
                refused(format!(
                    "no machine with {} GB of GPU memory is offered under {:.2} USD per hour right \
                     now: try later, raise the price limit or change your choices",
                    rental.min_gpu_ram_gb, rental.max_price_per_hour
                ))
            }),
    }
}

impl App {
    pub(super) fn cloud_api_for(&self, kind: ProviderKind) -> Result<Box<dyn CloudApi>> {
        let key = self
            .key_store(kind)
            .and_then(|store| store.get())
            .ok_or_else(|| {
                refused(format!(
                    "enter your {} API key in Settings first",
                    kind.name()
                ))
            })?;
        self.cloud.connect(kind, key)
    }

    pub fn credit(&self) -> Result<Credit> {
        self.credit_of(ProviderKind::Vast)
    }

    pub fn credit_of(&self, kind: ProviderKind) -> Result<Credit> {
        if kind != ProviderKind::Vast {
            return Err(refused(format!(
                "{} does not tell the credit that is left",
                kind.name()
            )));
        }
        Ok(Credit {
            usd: self.cloud_api_for(kind)?.credit()?,
            reminder: PREPAID_REMINDER,
        })
    }

    /// The offers of every provider with a key (or of the provider picked), cheapest
    /// first. A list that the board already holds for these choices is used as it is;
    /// else the provider is asked here (never on the window's thread: the callers run on
    /// a worker). A provider that does not answer is named in the notes, the others stay;
    /// if none answers the error is returned.
    fn search(&self, rental: &RentalOptions) -> Result<(Vec<Offer>, Vec<String>)> {
        let mut providers = self.keyed_providers();
        if let Some(only) = rental.provider {
            providers.retain(|p| *p == only);
        }
        if providers.is_empty() {
            return Err(refused(
                "enter the API key of a GPU provider in Settings first",
            ));
        }
        let filter = rental.filter();
        let (mut offers, mut notes) = (Vec::new(), Vec::new());
        let mut last = None;
        let mut answered = 0;
        for kind in providers {
            match self.provider_offers(kind, &filter) {
                Ok(found) => {
                    answered += 1;
                    offers.extend(found);
                }
                Err(error) => {
                    notes.push(format!("{}: {error}", kind.name()));
                    last = Some(error);
                }
            }
        }
        if answered == 0
            && let Some(error) = last
        {
            return Err(error);
        }
        offers.sort_by(|a, b| a.price_per_hour.total_cmp(&b.price_per_hour));
        Ok((offers, notes))
    }

    /// The offers of one provider for these choices, from the board or from the provider.
    fn provider_offers(&self, kind: ProviderKind, filter: &OfferFilter) -> Result<Vec<Offer>> {
        let oldest = self.system.now().saturating_sub(MAX_LIST_AGE.as_secs());
        // The last list is used even while a newer one is on its way.
        if let Some(found) = self.offers.cached(kind, filter, oldest) {
            return Ok(found);
        }
        // With no list, a search that is running for this provider is waited for, not repeated.
        let started = std::time::Instant::now();
        while self.offers.is_running(kind) && started.elapsed() < SEARCH_WAIT {
            std::thread::sleep(Duration::from_millis(5));
        }
        if let Some(found) = self.offers.cached(kind, filter, oldest) {
            return Ok(found);
        }
        let found = ask(&*self.cloud_api_for(kind)?, kind, filter);
        let stored = found
            .as_ref()
            .map(Clone::clone)
            .map_err(ToString::to_string);
        self.offers.store(kind, filter, stored, self.system.now());
        found
    }

    /// Starts, in the background, a search of the offers of every provider that has a
    /// key. It returns at once: the answers arrive on the board (REQ-138, REQ-139).
    pub fn start_offer_search(self: &Arc<Self>, filter: OfferFilter) {
        for kind in self.keyed_providers() {
            if let Some(run) = self
                .offers
                .request(kind, filter.clone(), std::time::Instant::now())
            {
                self.spawn_search(kind, run);
            }
        }
    }

    fn spawn_search(self: &Arc<Self>, kind: ProviderKind, first: Run) {
        let app = self.clone();
        std::thread::spawn(move || {
            let mut run = first;
            loop {
                std::thread::sleep(run.wait);
                let result = app
                    .cloud_api_for(kind)
                    .and_then(|api| ask(&*api, kind, &run.filter))
                    .map_err(|e| e.to_string());
                match app.offers.finish(
                    kind,
                    &run,
                    result,
                    std::time::Instant::now(),
                    app.system.now(),
                ) {
                    Some(next) => run = next,
                    None => break,
                }
            }
        });
    }

    /// Train a voice model was clicked: the offers are searched with what the form
    /// starts from (REQ-138).
    pub fn start_training_search(self: &Arc<Self>) {
        let config = self.config.get();
        if let Ok((_, _, rental)) =
            TrainingInput::default().resolve(config.model_size, &config.limits)
        {
            self.start_offer_search(rental.filter());
        }
    }

    /// Send to a provider was clicked in the training popup: the offers are renewed
    /// with the choices of the form (REQ-139).
    pub fn renew_training_offers(self: &Arc<Self>, input: &TrainingInput) -> Result<()> {
        let config = self.config.get();
        let (_, _, rental) = input.resolve(config.model_size, &config.limits)?;
        self.start_offer_search(rental.filter());
        Ok(())
    }

    /// The same for the encoding popup.
    pub fn renew_render_offers(self: &Arc<Self>, episode: Uuid, input: &RentalInput) -> Result<()> {
        let (request, _) = self.render_request(episode, input)?;
        self.start_offer_search(request.rental.filter());
        Ok(())
    }

    /// The providers with a coded integration and a key, as the form shows them.
    pub fn provider_lines(&self) -> Vec<ProviderLine> {
        self.keyed_providers()
            .into_iter()
            .map(|kind| self.offers.line(kind))
            .collect()
    }

    fn offer_list(&self, request: Request) -> Result<Offers> {
        let (found, notes) = self.search(&request.rental)?;
        let hours = request.hours.min(request.rental.max_hours);
        let config = self.config.get();
        let best = choices::best_offer(&found, config.last_rental.as_ref());
        let choices = choices::build(
            &found,
            &self.keyed_providers(),
            &request.rental,
            best.map(|i| &found[i]),
        );
        let selected = best.map(|i| OfferRef {
            provider: found[i].provider,
            id: found[i].id,
        });
        let offers: Vec<OfferView> = found
            .into_iter()
            .map(|offer| OfferView {
                estimated_total: estimate_total(
                    &offer,
                    hours,
                    request.rental.disk_gb,
                    request.model_gb,
                ),
                estimated_hours: request.hours,
                offer,
            })
            .collect();
        Ok(Offers {
            selected,
            choices,
            offers,
            notes,
            rental: request.rental,
            estimated_hours: request.hours,
            model_size: request.model_size,
            plan: None,
            presets: Vec::new(),
            speed_measured: false,
            providers: self.provider_lines(),
        })
    }

    fn issue(
        &self,
        purpose: Purpose,
        request: Request,
        training: Option<Plan>,
        mut notices: Vec<String>,
    ) -> Result<Quote> {
        let last = self.config.get().last_rental;
        let offer = pick(
            &self.search(&request.rental)?.0,
            &request.rental,
            last.as_ref(),
        )?;
        notices.push(UPLOAD_NOTICE.to_string());
        let rental = &request.rental;
        notices.push(timer_notice(
            offer.provider,
            rental.max_hours,
            rental.wait_hours,
        ));
        self.quotes.issue(
            QuoteRequest {
                purpose,
                offer,
                estimated_hours: request.hours,
                model_gb: request.model_gb,
                rental: request.rental,
                limits: self.config.get().limits,
                model_size: request.model_size,
                training,
                notices,
            },
            self.system.now(),
        )
    }

    /// The owner's click: takes the quote, and records that he has read about uploads.
    fn confirm(&self, quote: Uuid, accept_upload_notice: bool, accept_risk: bool) -> Result<Quote> {
        let config = self.config.get();
        // Checked before the quote is used up, so that the owner can accept and try again.
        if self.quotes.needs_risk_confirmation(quote) == Some(true) && !accept_risk {
            return Err(refused(
                "this provider needs your confirmation of the risk shown under the price: accept it for this rental",
            ));
        }
        if !config.upload_notice_accepted && !accept_upload_notice {
            return Err(refused(format!(
                "confirm that you have read this first: {UPLOAD_NOTICE}"
            )));
        }
        let quote = self
            .quotes
            .confirm(quote, &config.limits, self.system.now())?;
        self.config.update(|c| {
            c.upload_notice_accepted = true;
            c.last_rental = Some(LastRental {
                provider: quote.offer.provider,
                gpu_name: quote.offer.gpu_name.clone(),
                disk_gb: quote.disk_gb,
                max_hours: quote.max_hours,
                wait_hours: quote.waiting_hours,
            });
            Ok(())
        })?;
        Ok(quote)
    }

    /// Checks the recordings and the answers; nothing is offered before both are good.
    fn training_request(
        &self,
        voice: Uuid,
        input: &TrainingInput,
    ) -> Result<(Request, Plan, training::CheckReport)> {
        let config = self.config.get();
        let (plan, model, rental) = input.resolve(config.model_size, &config.limits)?;
        let report = training::check(&self.data, voice, &plan.languages)?;
        training::require_ready(&report)?;
        let request = Request {
            hours: self.training_hours(
                &report,
                plan.epochs,
                plan.trial,
                model,
                self.expected_gpu(&rental).as_deref(),
            ),
            upload_bytes: audio_bytes(training_audio_hours(&report, plan.trial)),
            model_gb: training::model_gb(model),
            model_size: model,
            rental,
        };
        Ok((request, plan, report))
    }

    /// The speed per epoch and hour of audio for a GPU model: the one measured on the same
    /// model, else the assumed one.
    fn speed_for(&self, gpu: Option<&str>) -> (f64, Basis) {
        match self.config.get().speed_for(gpu) {
            Some(measured) => (measured, Basis::Measured),
            None => (training::ASSUMED_HOURS_PER_EPOCH, Basis::Assumed),
        }
    }

    /// The GPU model the estimate assumes before an offer is picked: the one the owner
    /// asked for, else the one of the last measured training.
    fn expected_gpu(&self, rental: &RentalOptions) -> Option<String> {
        rental
            .gpu_name
            .clone()
            .or_else(|| self.config.get().training_speed.map(|s| s.gpu))
    }

    fn training_hours(
        &self,
        report: &training::CheckReport,
        epochs: u32,
        trial: bool,
        model: ModelSize,
        gpu: Option<&str>,
    ) -> f64 {
        let (speed, _) = self.speed_for(gpu);
        training::estimated_hours(epochs, training_audio_hours(report, trial), speed, model)
    }

    /// The offers for these training choices, and what each detail level would take.
    pub fn training_offers(&self, voice: Uuid, input: &TrainingInput) -> Result<Offers> {
        let (request, plan, report) = self.training_request(voice, input)?;
        let disk = request.rental.disk_gb;
        let model_gb = request.model_gb;
        let max_hours = request.rental.max_hours;
        let model = request.model_size;
        let gpu = self.expected_gpu(&request.rental);
        let mut offers = self.offer_list(request)?;
        let selected = offers
            .selected
            .as_ref()
            .and_then(|r| {
                offers
                    .offers
                    .iter()
                    .find(|o| o.offer.id == r.id && o.offer.provider == r.provider)
            })
            .map(|o| o.offer.clone());
        let gpu = selected.as_ref().map(|o| o.gpu_name.clone()).or(gpu);
        offers.presets = Detail::ALL
            .into_iter()
            .map(|detail| {
                let hours =
                    self.training_hours(&report, detail.epochs(), false, model, gpu.as_deref());
                Preset {
                    detail,
                    epochs: detail.epochs(),
                    effect: detail.effect(),
                    hours,
                    cost: selected
                        .as_ref()
                        .map(|o| estimate_total(o, hours.min(max_hours), disk, model_gb)),
                }
            })
            .collect();
        offers.speed_measured = self.speed_for(gpu.as_deref()).1 == Basis::Measured;
        offers.plan = Some(plan);
        Ok(offers)
    }

    pub fn training_quote(&self, voice: Uuid, input: &TrainingInput) -> Result<Quote> {
        let (request, plan, report) = self.training_request(voice, input)?;
        let mut notices = Vec::new();
        if !plan.trial && !report.trial_passed {
            notices.push(TRIAL_ADVICE.to_string());
        }
        if request.hours > request.rental.max_hours {
            notices.push(format!(
                "The training is estimated at {:.1} hours, more than your maximum run time: it \
                 would be cut off. Raise the maximum or choose less detail.",
                request.hours
            ));
        }
        let purpose = Purpose::Training {
            voice,
            trial: plan.trial,
        };
        self.issue(purpose, request, Some(plan), notices)
    }

    /// Check costs for a training: the time and the cost on the offer the form starts
    /// from, as a range. It only reads offers; nothing is rented, reserved or quoted.
    pub fn check_costs_training(&self, voice: Uuid, input: &TrainingInput) -> Result<CostCheck> {
        let (request, plan, report) = self.training_request(voice, input)?;
        let (disk, model_gb, model_size) =
            (request.rental.disk_gb, request.model_gb, request.model_size);
        let offers = self.offer_list(request)?;
        let offer = self.chosen_offer(&offers)?;
        let (speed, basis) = self.speed_for(Some(&offer.gpu_name));
        let audio = training_audio_hours(&report, plan.trial);
        let (setup, download) = training::fixed_hours();
        let job = Work {
            setup,
            work: training::work_hours(plan.epochs, audio, speed, model_size),
            download,
            upload_bytes: audio_bytes(audio),
            basis,
        };
        let mut notes = offers.notes.clone();
        if basis == Basis::Assumed {
            notes.push("The speed is assumed for this GPU: no training was measured on it.".into());
        }
        Ok(CostCheck {
            forecast: forecast(job, &offer, disk, model_gb),
            offer,
            notes,
            choices: offers.choices,
            providers: offers.providers,
        })
    }

    /// Check costs for rendering an episode on a provider.
    pub fn check_costs_render(&self, episode: Uuid, input: &RentalInput) -> Result<CostCheck> {
        let (request, _) = self.render_request(episode, input)?;
        let (disk, model_gb, hours, upload_bytes) = (
            request.rental.disk_gb,
            request.model_gb,
            request.hours,
            request.upload_bytes,
        );
        let offers = self.offer_list(request)?;
        let offer = self.chosen_offer(&offers)?;
        let job = Work {
            setup: cloud_render::setup_hours(),
            work: hours - cloud_render::setup_hours(),
            download: 0.0,
            upload_bytes,
            // Rendering has one fixed speed ratio: it is not measured per GPU.
            basis: Basis::Assumed,
        };
        Ok(CostCheck {
            forecast: forecast(job, &offer, disk, model_gb),
            offer,
            notes: offers.notes.clone(),
            choices: offers.choices,
            providers: offers.providers,
        })
    }

    /// The offer of a list that the form starts from (or that the owner picked).
    fn chosen_offer(&self, offers: &Offers) -> Result<Offer> {
        let by = offers
            .rental
            .offer_id
            .map(|id| (id, offers.rental.provider));
        let wanted = match by {
            Some((id, provider)) => offers
                .offers
                .iter()
                .find(|o| o.offer.id == id && provider.is_none_or(|p| p == o.offer.provider)),
            None => offers.selected.as_ref().and_then(|r| {
                offers
                    .offers
                    .iter()
                    .find(|o| o.offer.id == r.id && o.offer.provider == r.provider)
            }),
        };
        wanted.map(|o| o.offer.clone()).ok_or_else(|| {
            refused(format!(
                "no machine with {} GB of GPU memory is offered under {:.2} USD per hour right \
                 now: try later, raise the price limit or change your choices",
                offers.rental.min_gpu_ram_gb, offers.rental.max_price_per_hour
            ))
        })
    }

    pub fn start_training(
        self: &Arc<Self>,
        quote_id: Uuid,
        accept_upload_notice: bool,
        accept_risk: bool,
    ) -> Result<Job> {
        let quote = self.confirm(quote_id, accept_upload_notice, accept_risk)?;
        let Purpose::Training { voice, trial } = quote.purpose else {
            return Err(refused("this price is not for a training"));
        };
        let api = self.cloud_api_for(quote.offer.provider)?;
        let name = crate::recording::load_set(&self.data, voice)?.name;
        let title = if trial {
            format!("Trial training of {name}")
        } else {
            format!("Training of {name}")
        };
        let app = self.clone();
        let gpu = quote.offer.gpu_name.clone();
        self.jobs.submit(
            Kind::Training,
            Some(voice),
            title,
            Box::new(move |job| {
                let done = TrainingRun {
                    data: &app.data,
                    rental: app.rental(api.as_ref()),
                    engines: app.engines.as_ref(),
                }
                .run(&quote, voice, job.id, job)?;
                app.remember_speed(done, &gpu)
            }),
        )
    }

    /// Keeps the measured speed, with the GPU model it was measured on, for the next
    /// estimate. The old 0.4.0 key is replaced by the new one.
    pub(super) fn remember_speed(&self, done: Done, gpu: &str) -> Result<String> {
        if let Some(measured) = done.hours_per_epoch {
            self.config.update(|c| {
                c.training_hours_per_epoch = None;
                c.training_speed = Some(TrainingSpeed {
                    gpu: gpu.to_string(),
                    hours_per_epoch: measured,
                });
                Ok(())
            })?;
        }
        Ok(done.message)
    }

    pub(super) fn rental<'a>(&'a self, api: &'a dyn CloudApi) -> Rental<'a> {
        Rental {
            api,
            shells: self.shells.as_ref(),
            ledger: &self.ledger,
            system: self.system.as_ref(),
            timing: self.timing,
        }
    }

    /// The manifest the episode would be rendered with now.
    fn cloud_plan(&self, episode: Uuid) -> Result<(Manifest, Vec<ResolvedVoice>, String)> {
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

    /// The model size the voices were made with: a rented machine cannot change it.
    fn voices_model(&self, voices: &[ResolvedVoice]) -> Result<ModelSize> {
        let actors = self.config.get().actors;
        for voice in voices {
            let model = match actors.get(voice.actor_id).map(|a| &a.voice) {
                Ok(Voice::Model { voice_id }) => {
                    crate::voices::load(&self.data, *voice_id)?.base_model
                }
                _ => match &voice.spec {
                    VoiceSpec::Cloned { model, .. } => model.clone(),
                    _ => continue,
                },
            };
            // One large voice is enough to need the large machine.
            if model != ModelSize::Small.base_model() {
                return Ok(ModelSize::Large);
            }
        }
        Ok(ModelSize::Small)
    }

    fn render_request(&self, episode: Uuid, input: &RentalInput) -> Result<(Request, Vec<String>)> {
        let (manifest, voices, _) = self.cloud_plan(episode)?;
        if manifest.pending() == 0 {
            return Err(refused(
                "every line is already generated: there is nothing to rent",
            ));
        }
        let characters: usize = manifest
            .lines
            .iter()
            .filter(|l| l.state == LineState::Pending)
            .map(|l| l.text.chars().count())
            .sum();
        let model = self.voices_model(&voices)?;
        let rental = input.resolve(cloud_render::needs(model), &self.config.get().limits)?;
        let notices = if manifest.done_by(Origin::Local) > 0 {
            vec![MIXED_WARNING.to_string()]
        } else {
            Vec::new()
        };
        let request = Request {
            hours: cloud_render::estimated_hours(characters as f64 / 14.0, model),
            // The voices of the episode and its text (estimate).
            upload_bytes: voices.len() as u64 * 100_000_000 + characters as u64,
            model_gb: cloud_render::model_gb(model),
            model_size: model,
            rental,
        };
        Ok((request, notices))
    }

    /// The offers for rendering this episode with these choices.
    pub fn render_offers(&self, episode: Uuid, input: &RentalInput) -> Result<Offers> {
        let (request, _) = self.render_request(episode, input)?;
        self.offer_list(request)
    }

    pub fn cloud_quote(&self, episode: Uuid, input: &RentalInput) -> Result<Quote> {
        let (request, notices) = self.render_request(episode, input)?;
        self.issue(Purpose::Render { episode }, request, None, notices)
    }

    pub fn cloud_encode(
        self: &Arc<Self>,
        quote_id: Uuid,
        accept_upload_notice: bool,
        accept_risk: bool,
    ) -> Result<Job> {
        let quote = self.confirm(quote_id, accept_upload_notice, accept_risk)?;
        let Purpose::Render { episode } = quote.purpose else {
            return Err(refused("this price is not for an episode"));
        };
        // A local job on the same episode would write the same files.
        if self.jobs.is_active(episode) {
            return Err(refused("stop the job on this episode first"));
        }
        let api = self.cloud_api_for(quote.offer.provider)?;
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
                    episode_id: episode,
                    episode: &app.data.episode(episode),
                    work: &app.data.job_work(job.id),
                    title: &title,
                }
                .run(&quote, &mut manifest, &voices, job.id, job)
            }),
        )
    }
}
