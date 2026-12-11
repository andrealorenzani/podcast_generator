// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Money: the owner's limits, price quotes he must confirm, and the spending record.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{Result, invalid, refused};
use crate::providers::ProviderKind;
use crate::settings::ModelSize;
use crate::store::{read_json_or_default, write_json};
use crate::training::Plan;
use crate::vast::{Charge, Offer, OfferFilter, valid_gpu_name};

/// How long a quote can be confirmed.
pub const QUOTE_SECONDS: u64 = 600;
const HOURS_PER_MONTH: f64 = 730.0;
const MAX_DISK_GB: u32 = 2000;
const MAX_GPU_RAM_GB: u32 = 200;
/// How long a finished machine waits for the download, unless the owner says otherwise.
pub const DEFAULT_WAIT_HOURS: f64 = 3.0;
const WAIT_HOURS: std::ops::RangeInclusive<f64> = 1.0..=24.0;

/// The owner's limits; the defaults are editable in Settings.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Limits {
    /// US dollars.
    pub max_price_per_hour: f64,
    pub max_hours: f64,
    /// US dollars per job, counting machines not yet confirmed destroyed.
    pub spending_limit: f64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            max_price_per_hour: 0.60,
            max_hours: 6.0,
            spending_limit: 6.0,
        }
    }
}

impl Limits {
    pub fn validate(&self) -> Result<()> {
        let ok = |v: f64, max: f64| v.is_finite() && v > 0.0 && v <= max;
        if ok(self.max_price_per_hour, 100.0)
            && ok(self.max_hours, 72.0)
            && ok(self.spending_limit, 1000.0)
        {
            Ok(())
        } else {
            Err(invalid(
                "the limits must be positive: price up to 100 USD/h, up to 72 hours, up to 1000 USD",
            ))
        }
    }
}

/// What the owner may choose about a rented machine; anything left out takes the
/// default.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RentalInput {
    pub gpu_name: Option<String>,
    pub min_gpu_ram_gb: Option<u32>,
    pub disk_gb: Option<u32>,
    pub max_price_per_hour: Option<f64>,
    pub max_hours: Option<f64>,
    /// How long the finished machine waits for the download.
    pub wait_hours: Option<f64>,
    /// The offer picked from the list; without it the cheapest one is taken.
    pub offer_id: Option<u64>,
    /// The provider of the offer picked: ids are only meaningful within a provider.
    pub provider: Option<ProviderKind>,
}

/// The complete choice about a rented machine.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RentalOptions {
    pub gpu_name: Option<String>,
    pub min_gpu_ram_gb: u32,
    pub disk_gb: u32,
    pub max_price_per_hour: f64,
    pub max_hours: f64,
    pub wait_hours: f64,
    pub offer_id: Option<u64>,
    pub provider: Option<ProviderKind>,
}

/// What a kind of job needs from a machine.
#[derive(Debug, Clone, Copy)]
pub struct Needs {
    pub gpu_ram_gb: u32,
    /// The owner cannot ask for less than this.
    pub min_gpu_ram_gb: u32,
    pub disk_gb: u32,
    pub min_disk_gb: u32,
}

impl RentalInput {
    pub fn resolve(&self, needs: Needs, limits: &Limits) -> Result<RentalOptions> {
        let options = RentalOptions {
            gpu_name: self
                .gpu_name
                .as_ref()
                .map(|n| n.trim().to_string())
                .filter(|n| !n.is_empty()),
            min_gpu_ram_gb: self.min_gpu_ram_gb.unwrap_or(needs.gpu_ram_gb),
            disk_gb: self.disk_gb.unwrap_or(needs.disk_gb),
            max_price_per_hour: self.max_price_per_hour.unwrap_or(limits.max_price_per_hour),
            max_hours: self.max_hours.unwrap_or(limits.max_hours),
            wait_hours: self.wait_hours.unwrap_or(DEFAULT_WAIT_HOURS),
            offer_id: self.offer_id,
            provider: self.provider,
        };
        if !WAIT_HOURS.contains(&options.wait_hours) {
            return Err(invalid(
                "the wait for the download must be from 1 to 24 hours",
            ));
        }
        if options
            .gpu_name
            .as_ref()
            .is_some_and(|n| !valid_gpu_name(n))
        {
            return Err(invalid("write the GPU model like RTX 3090"));
        }
        if !(needs.min_gpu_ram_gb..=MAX_GPU_RAM_GB).contains(&options.min_gpu_ram_gb) {
            return Err(invalid(format!(
                "the GPU memory must be from {} to {MAX_GPU_RAM_GB} GB",
                needs.min_gpu_ram_gb
            )));
        }
        if !(needs.min_disk_gb..=MAX_DISK_GB).contains(&options.disk_gb) {
            return Err(invalid(format!(
                "the disk must be from {} to {MAX_DISK_GB} GB",
                needs.min_disk_gb
            )));
        }
        Limits {
            max_price_per_hour: options.max_price_per_hour,
            max_hours: options.max_hours,
            spending_limit: limits.spending_limit,
        }
        .validate()?;
        Ok(options)
    }
}

impl RentalOptions {
    pub fn filter(&self) -> OfferFilter {
        OfferFilter {
            min_gpu_ram_gb: self.min_gpu_ram_gb,
            max_price_per_hour: self.max_price_per_hour,
            disk_gb: self.disk_gb,
            gpu_name: self.gpu_name.clone(),
        }
    }
}

/// Estimated total of a rental: the time of the machine, its disk for that time, and
/// the download of the speech models.
pub fn estimate_total(offer: &Offer, hours: f64, disk_gb: u32, model_gb: f64) -> f64 {
    offer.price_per_hour * hours
        + offer.storage_per_gb_month * f64::from(disk_gb) * hours / HOURS_PER_MONTH
        + offer.download_per_gb * model_gb
}

/// How fast the files reach the machine: 20 Mbit/s of uplink (estimate).
pub const UPLOAD_BYTES_PER_SECOND: f64 = 2.5e6;
/// The forecast is a range: a job usually takes between these shares of the estimate
/// (estimate).
pub const RANGE_LOW: f64 = 0.7;
pub const RANGE_HIGH: f64 = 1.5;

/// Where the speed used for the work part comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Basis {
    /// A finished training measured it on the same GPU model.
    Measured,
    /// A guess: nothing was measured on this GPU model.
    Assumed,
}

/// The hours of a job, part by part.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct HourParts {
    pub setup: f64,
    pub upload: f64,
    pub work: f64,
    pub download: f64,
}

/// What Check costs says before anything is rented (REQ-131).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Forecast {
    pub hours: f64,
    pub low_hours: f64,
    pub high_hours: f64,
    pub parts: HourParts,
    pub cost: f64,
    pub cost_low: f64,
    pub cost_high: f64,
    pub basis: Basis,
}

/// What a job needs, before an offer is chosen.
#[derive(Debug, Clone, Copy)]
pub struct Work {
    pub setup: f64,
    pub work: f64,
    pub download: f64,
    pub upload_bytes: u64,
    pub basis: Basis,
}

/// Total time and cost of a job on an offer: setup, upload of the files, work and
/// download, with the range of [`RANGE_LOW`] to [`RANGE_HIGH`]. A pure calculation: it
/// rents nothing.
pub fn forecast(job: Work, offer: &Offer, disk_gb: u32, model_gb: f64) -> Forecast {
    let Work {
        setup,
        work,
        download,
        upload_bytes,
        basis,
    } = job;
    let upload = upload_bytes as f64 / UPLOAD_BYTES_PER_SECOND / 3600.0;
    let hours = setup + upload + work + download;
    let cost = |h: f64| estimate_total(offer, h, disk_gb, model_gb);
    Forecast {
        hours,
        low_hours: hours * RANGE_LOW,
        high_hours: hours * RANGE_HIGH,
        parts: HourParts {
            setup,
            upload,
            work,
            download,
        },
        cost: cost(hours),
        cost_low: cost(hours * RANGE_LOW),
        cost_high: cost(hours * RANGE_HIGH),
        basis,
    }
}

/// What a rental is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Purpose {
    Training { voice: Uuid, trial: bool },
    Render { episode: Uuid },
}

/// An offer shown to the owner. Nothing is rented until he confirms it.
#[derive(Debug, Clone, Serialize)]
pub struct Quote {
    pub id: Uuid,
    pub purpose: Purpose,
    pub offer: Offer,
    pub max_hours: f64,
    pub disk_gb: u32,
    pub estimated_hours: f64,
    pub estimated_cost: f64,
    /// How long the finished machine waits for the download.
    pub waiting_hours: f64,
    /// What the whole wait costs, if the download never comes.
    pub waiting_cost: f64,
    /// The cost of the whole time limit and the whole wait: what is held against the
    /// spending limit.
    pub worst_case_cost: f64,
    pub expires_at: u64,
    /// Warnings the owner must see before confirming.
    pub notices: Vec<String>,
    /// The deadline the provider fixes at creation, in whole hours (GPU.ai only).
    pub deadline_hours: Option<u64>,
    /// The risks of this provider, which the owner must accept for this rental.
    pub risks: Vec<String>,
    pub needs_risk_confirmation: bool,
    /// The Settings the quote was made with.
    #[serde(skip)]
    pub limits: Limits,
    pub model_size: ModelSize,
    /// The training choices, for a training quote.
    pub training: Option<Plan>,
}

/// Quotes waiting for confirmation.
#[derive(Default)]
pub struct QuoteBook {
    quotes: Mutex<HashMap<Uuid, Quote>>,
}

pub struct QuoteRequest {
    pub purpose: Purpose,
    pub offer: Offer,
    pub rental: RentalOptions,
    pub estimated_hours: f64,
    /// Size of the speech models the machine downloads.
    pub model_gb: f64,
    pub limits: Limits,
    pub model_size: ModelSize,
    pub training: Option<Plan>,
    pub notices: Vec<String>,
}

impl QuoteBook {
    pub fn issue(&self, request: QuoteRequest, now: u64) -> Result<Quote> {
        let QuoteRequest {
            purpose,
            offer,
            rental,
            estimated_hours,
            model_gb,
            limits,
            model_size,
            training,
            notices,
        } = request;
        if offer.price_per_hour > rental.max_price_per_hour {
            return Err(refused("this offer costs more than your price limit"));
        }
        let total = |hours| estimate_total(&offer, hours, rental.disk_gb, model_gb);
        // GPU.ai bills to its one deadline, in whole hours.
        let deadline_hours = (offer.provider == ProviderKind::GpuAi)
            .then(|| (rental.max_hours + rental.wait_hours).ceil().max(1.0) as u64);
        let worst_case_cost =
            total(deadline_hours.map_or(rental.max_hours + rental.wait_hours, |h| h as f64));
        if worst_case_cost > limits.spending_limit {
            return Err(refused(format!(
                "this rental could cost {worst_case_cost:.2} USD, more than your spending limit of \
                 {:.2} USD: lower the maximum run time or the wait for the download, or raise \
                 the limit in Settings",
                limits.spending_limit
            )));
        }
        let waiting_cost = offer.price_per_hour * rental.wait_hours;
        let risks = offer
            .provider
            .risks(deadline_hours, worst_case_cost, rental.wait_hours);
        let needs_risk_confirmation = offer.provider.needs_risk_confirmation();
        let quote = Quote {
            id: Uuid::new_v4(),
            purpose,
            estimated_cost: total(estimated_hours.min(rental.max_hours)),
            offer,
            max_hours: rental.max_hours,
            waiting_hours: rental.wait_hours,
            waiting_cost,
            disk_gb: rental.disk_gb,
            estimated_hours,
            worst_case_cost,
            expires_at: now + QUOTE_SECONDS,
            notices,
            deadline_hours,
            risks,
            needs_risk_confirmation,
            limits,
            model_size,
            training,
        };
        let mut quotes = self.quotes.lock().unwrap_or_else(|e| e.into_inner());
        quotes.retain(|_, q| q.expires_at >= now);
        quotes.insert(quote.id, quote.clone());
        Ok(quote)
    }

    /// Whether the quote exists, is still valid and asks for the owner's acceptance of a
    /// risk; it is not consumed.
    pub fn needs_risk_confirmation(&self, id: Uuid) -> Option<bool> {
        let quotes = self.quotes.lock().unwrap_or_else(|e| e.into_inner());
        quotes.get(&id).map(|q| q.needs_risk_confirmation)
    }

    /// The owner's confirmation. A quote works once, before it expires, and only while
    /// the limits in Settings are those it was made with.
    pub fn confirm(&self, id: Uuid, limits: &Limits, now: u64) -> Result<Quote> {
        let mut quotes = self.quotes.lock().unwrap_or_else(|e| e.into_inner());
        let quote = quotes
            .remove(&id)
            .ok_or_else(|| refused("ask for the price first, then confirm it"))?;
        if now > quote.expires_at {
            return Err(refused("this price has expired: ask for it again"));
        }
        if quote.limits != *limits {
            return Err(refused(
                "the settings have changed: ask for the price again",
            ));
        }
        Ok(quote)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    pub job: Uuid,
    /// Worst case, held until the machine is confirmed destroyed.
    pub reserved: f64,
    /// Computed here from the price and the time: still an estimate.
    pub spent: Option<f64>,
    pub instance: Option<u64>,
    /// What was shown before renting.
    #[serde(default)]
    pub estimate: f64,
    /// What Vast.ai says it billed.
    #[serde(default)]
    pub billed: Option<f64>,
    #[serde(default)]
    pub started: u64,
    #[serde(default)]
    pub title: String,
    /// The machine ended before its results were downloaded, and the owner has not
    /// dismissed the message yet.
    #[serde(default)]
    pub lost: bool,
    /// The provider of the machine; Vast.ai for rentals made before 0.4.0.
    #[serde(default)]
    pub provider: ProviderKind,
}

impl Entry {
    pub fn new(job: Uuid, reserved: f64) -> Self {
        Entry {
            job,
            reserved,
            spent: None,
            instance: None,
            estimate: 0.0,
            billed: None,
            started: 0,
            title: String::new(),
            lost: false,
            provider: ProviderKind::Vast,
        }
    }
}

/// The record of what rentals cost, in `ledger.json`.
pub struct Ledger {
    path: PathBuf,
    lock: Mutex<()>,
}

impl Ledger {
    pub fn new(path: PathBuf) -> Self {
        Ledger {
            path,
            lock: Mutex::new(()),
        }
    }

    pub fn entries(&self) -> Result<Vec<Entry>> {
        read_json_or_default(&self.path)
    }

    fn change<T>(&self, change: impl FnOnce(&mut Vec<Entry>) -> Result<T>) -> Result<T> {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut entries = self.entries()?;
        let out = change(&mut entries)?;
        write_json(&self.path, &entries)?;
        Ok(out)
    }

    /// Holds the worst-case cost of a new rental, refusing it over the limit.
    pub fn reserve(&self, new: Entry, limit: f64) -> Result<()> {
        self.change(|entries| {
            let open: f64 = entries
                .iter()
                .filter(|e| e.spent.is_none())
                .map(|e| e.reserved)
                .sum();
            if open + new.reserved > limit + 1e-9 {
                return Err(refused(format!(
                    "the spending limit of {limit:.2} USD would be exceeded: {open:.2} USD is held \
                     by machines not yet confirmed destroyed"
                )));
            }
            entries.push(new);
            Ok(())
        })
    }

    /// Stores what the provider billed, summed per instance.
    pub fn set_billed(&self, charges: &[Charge]) -> Result<()> {
        let mut sums: HashMap<u64, f64> = HashMap::new();
        for charge in charges {
            *sums.entry(charge.instance).or_default() += charge.usd;
        }
        self.change(|entries| {
            for entry in entries.iter_mut() {
                if let Some(sum) = entry.instance.and_then(|i| sums.get(&i)) {
                    entry.billed = Some(*sum);
                }
            }
            Ok(())
        })
    }

    pub fn attach(&self, job: Uuid, instance: u64) -> Result<()> {
        self.change(|entries| {
            if let Some(entry) = entries.iter_mut().find(|e| e.job == job) {
                entry.instance = Some(instance);
            }
            Ok(())
        })
    }

    /// Notes that the results of a rental were lost with its machine, or that the
    /// owner has seen it.
    pub fn set_lost(&self, job: Uuid, lost: bool) -> Result<()> {
        self.change(|entries| {
            for entry in entries.iter_mut().filter(|e| e.job == job) {
                entry.lost = lost;
            }
            Ok(())
        })
    }

    /// Replaces the reservation with the real cost.
    pub fn settle(&self, job: Uuid, spent: f64) -> Result<()> {
        self.change(|entries| {
            for entry in entries
                .iter_mut()
                .filter(|e| e.job == job && e.spent.is_none())
            {
                entry.spent = Some(spent);
            }
            Ok(())
        })
    }

    /// A machine left over from an earlier run was destroyed: its real cost is unknown,
    /// so the worst case is recorded.
    pub fn settle_instance(&self, instance: u64) -> Result<()> {
        self.change(|entries| {
            for entry in entries
                .iter_mut()
                .filter(|e| e.instance == Some(instance) && e.spent.is_none())
            {
                entry.spent = Some(entry.reserved);
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::offer;

    // covers: REQ-131
    #[test]
    fn forecast_has_parts_and_range() {
        let job = Work {
            setup: 0.25,
            work: 1.0,
            download: 0.1,
            upload_bytes: 9_000_000_000,
            basis: Basis::Assumed,
        };
        let cheap = offer(1, 0.5);
        let f = forecast(job, &cheap, 80, 10.0);
        // 9 GB at 2.5 MB/s is one hour.
        assert!((f.parts.upload - 1.0).abs() < 1e-9);
        assert!((f.hours - 2.35).abs() < 1e-9);
        assert_eq!(
            f.hours,
            f.parts.setup + f.parts.upload + f.parts.work + f.parts.download
        );
        assert!((f.low_hours - 2.35 * RANGE_LOW).abs() < 1e-9);
        assert!((f.high_hours - 2.35 * RANGE_HIGH).abs() < 1e-9);
        assert!(f.cost_low < f.cost && f.cost < f.cost_high);
        assert_eq!(f.cost, estimate_total(&cheap, f.hours, 80, 10.0));
        // A dearer machine costs more for the same time; the time does not change.
        let dear = forecast(job, &offer(2, 1.0), 80, 10.0);
        assert!(dear.cost > f.cost);
        assert_eq!(dear.hours, f.hours);
        // Nothing to upload: no upload time.
        let none = forecast(
            Work {
                upload_bytes: 0,
                ..job
            },
            &cheap,
            80,
            10.0,
        );
        assert_eq!(none.parts.upload, 0.0);
    }

    const NEEDS: Needs = Needs {
        gpu_ram_gb: 24,
        min_gpu_ram_gb: 16,
        disk_gb: 80,
        min_disk_gb: 40,
    };

    fn request(price: f64, limits: Limits) -> QuoteRequest {
        QuoteRequest {
            purpose: Purpose::Render {
                episode: Uuid::new_v4(),
            },
            offer: offer(1, price),
            rental: RentalInput::default().resolve(NEEDS, &limits).unwrap(),
            estimated_hours: 2.0,
            model_gb: 10.0,
            limits,
            model_size: ModelSize::Large,
            training: None,
            notices: vec![],
        }
    }

    // covers: REQ-011
    #[test]
    fn default_limits_and_validation() {
        let d = Limits::default();
        assert_eq!(
            (d.max_price_per_hour, d.max_hours, d.spending_limit),
            (0.60, 6.0, 6.0)
        );
        d.validate().unwrap();
        for bad in [
            Limits {
                max_price_per_hour: 0.0,
                ..d
            },
            Limits {
                max_hours: f64::NAN,
                ..d
            },
            Limits {
                spending_limit: 1e9,
                ..d
            },
        ] {
            assert!(bad.validate().is_err());
        }
    }

    // covers: REQ-095
    #[test]
    fn every_choice_about_the_machine_has_a_default_and_bounds() {
        let limits = Limits::default();
        let default = RentalInput::default().resolve(NEEDS, &limits).unwrap();
        assert_eq!((default.min_gpu_ram_gb, default.disk_gb), (24, 80));
        assert_eq!((default.max_price_per_hour, default.max_hours), (0.60, 6.0));
        let chosen = RentalInput {
            wait_hours: None,
            gpu_name: Some(" RTX 4090 ".into()),
            min_gpu_ram_gb: Some(48),
            disk_gb: Some(120),
            max_price_per_hour: Some(1.5),
            max_hours: Some(2.0),
            offer_id: Some(7),
            provider: None,
        }
        .resolve(NEEDS, &limits)
        .unwrap();
        assert_eq!(chosen.gpu_name.as_deref(), Some("RTX 4090"));
        assert_eq!(
            (chosen.filter().min_gpu_ram_gb, chosen.filter().disk_gb),
            (48, 120)
        );
        assert_eq!((chosen.max_price_per_hour, chosen.offer_id), (1.5, Some(7)));
        let empty = RentalInput {
            gpu_name: Some("  ".into()),
            ..Default::default()
        };
        assert!(empty.resolve(NEEDS, &limits).unwrap().gpu_name.is_none());
        for bad in [
            RentalInput {
                gpu_name: Some("$(x)".into()),
                ..Default::default()
            },
            RentalInput {
                min_gpu_ram_gb: Some(8),
                ..Default::default()
            },
            RentalInput {
                disk_gb: Some(10),
                ..Default::default()
            },
            RentalInput {
                max_hours: Some(-1.0),
                ..Default::default()
            },
        ] {
            assert!(bad.resolve(NEEDS, &limits).is_err());
        }
    }

    // covers: REQ-091, REQ-094
    #[test]
    fn the_estimate_includes_time_disk_and_download() {
        let offer = offer(1, 0.5);
        let total = estimate_total(&offer, 73.0, 100, 10.0);
        // 73 h at 0.5, a tenth of a month of 100 GB at 0.15, 10 GB at 0.002.
        assert!((total - (36.5 + 1.5 + 0.02)).abs() < 1e-9, "{total}");
    }

    // covers: REQ-010, REQ-011
    #[test]
    fn a_quote_shows_costs_and_respects_the_limits() {
        let book = QuoteBook::default();
        let limits = Limits::default();
        let quote = book.issue(request(0.5, limits), 100).unwrap();
        assert!((quote.estimated_cost - estimate_total(&quote.offer, 2.0, 80, 10.0)).abs() < 1e-9);
        assert!((quote.worst_case_cost - estimate_total(&quote.offer, 9.0, 80, 10.0)).abs() < 1e-9);
        assert_eq!(quote.expires_at, 700);
        assert!(book.issue(request(0.61, limits), 100).is_err());
        let tight = Limits {
            spending_limit: 1.0,
            ..limits
        };
        assert!(
            book.issue(request(0.5, tight), 100)
                .unwrap_err()
                .to_string()
                .contains("spending limit")
        );
    }

    // covers: REQ-010, REQ-090
    #[test]
    fn a_quote_is_confirmed_once_in_time_with_unchanged_settings() {
        let book = QuoteBook::default();
        let limits = Limits::default();
        assert!(book.confirm(Uuid::new_v4(), &limits, 0).is_err());
        let quote = book.issue(request(0.5, limits), 100).unwrap();
        book.confirm(quote.id, &limits, 700).unwrap();
        assert!(book.confirm(quote.id, &limits, 700).is_err());
        let late = book.issue(request(0.5, limits), 100).unwrap();
        assert!(
            book.confirm(late.id, &limits, 701)
                .unwrap_err()
                .to_string()
                .contains("expired")
        );
        let changed = book.issue(request(0.5, limits), 100).unwrap();
        let other = Limits {
            max_hours: 5.0,
            ..limits
        };
        assert!(book.confirm(changed.id, &other, 101).is_err());
    }

    // covers: REQ-011, REQ-094
    #[test]
    fn the_ledger_blocks_new_rentals_over_the_limit_and_keeps_what_was_billed() {
        let tmp = tempfile::tempdir().unwrap();
        let ledger = Ledger::new(tmp.path().join("ledger.json"));
        let (a, b, c) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        ledger.reserve(Entry::new(a, 3.0), 5.0).unwrap();
        ledger.attach(a, 42).unwrap();
        // The first machine is still open: 3 + 3 > 5.
        assert!(ledger.reserve(Entry::new(b, 3.0), 5.0).is_err());
        ledger.settle(a, 1.2).unwrap();
        ledger.reserve(Entry::new(b, 3.0), 5.0).unwrap();
        ledger.attach(b, 43).unwrap();
        ledger.settle_instance(43).unwrap();
        ledger.reserve(Entry::new(c, 5.0), 5.0).unwrap();
        let spent: Vec<Option<f64>> = ledger.entries().unwrap().iter().map(|e| e.spent).collect();
        assert_eq!(spent, vec![Some(1.2), Some(3.0), None]);
        // The billed amount is only there once the provider has said it.
        assert!(ledger.entries().unwrap().iter().all(|e| e.billed.is_none()));
        let charge = |usd| Charge { instance: 42, usd };
        ledger.set_billed(&[charge(1.0), charge(0.5)]).unwrap();
        let billed: Vec<Option<f64>> = ledger.entries().unwrap().iter().map(|e| e.billed).collect();
        assert_eq!(billed, vec![Some(1.5), None, None]);
        // A ledger written by version 0.1 is still read.
        std::fs::write(
            tmp.path().join("ledger.json"),
            format!(r#"[{{"job":"{a}","reserved":1.0,"spent":0.5,"instance":1}}]"#),
        )
        .unwrap();
        assert_eq!(ledger.entries().unwrap()[0].estimate, 0.0);
    }

    // covers: REQ-011, REQ-106, REQ-104
    #[test]
    fn window_reserved_in_ledger() {
        let quotes = QuoteBook::default();
        let limits = Limits::default();
        let quote = quotes.issue(request(0.4, limits), 0).unwrap();
        assert_eq!(quote.waiting_hours, DEFAULT_WAIT_HOURS);
        assert!((quote.waiting_cost - 1.2).abs() < 1e-9);
        // What is held covers the whole run and the whole wait.
        let whole = estimate_total(&quote.offer, 9.0, quote.disk_gb, 6.0);
        assert!(
            (quote.worst_case_cost - whole).abs() < 0.2,
            "{} {whole}",
            quote.worst_case_cost
        );
        assert!(quote.worst_case_cost >= 9.0 * 0.4);
        // With the defaults even the dearest offer allowed fits the spending limit.
        assert_eq!(limits.spending_limit, 6.0);
        quotes
            .issue(request(limits.max_price_per_hour, limits), 0)
            .unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let ledger = Ledger::new(tmp.path().join("ledger.json"));
        let entry = || Entry::new(Uuid::new_v4(), quote.worst_case_cost);
        ledger.reserve(entry(), limits.spending_limit).unwrap();
        assert!(ledger.reserve(entry(), limits.spending_limit).is_err());
        // A long wait on a dear machine goes over the spending limit by itself.
        let mut long = request(0.4, limits);
        long.rental.wait_hours = 24.0;
        let error = quotes.issue(long, 0).unwrap_err().to_string();
        assert!(error.contains("wait for the download"), "{error}");
        // The wait is from 1 to 24 hours.
        for bad in [0.0, 0.5, 25.0, f64::NAN] {
            let input = RentalInput {
                wait_hours: Some(bad),
                ..Default::default()
            };
            assert!(input.resolve(NEEDS, &limits).is_err(), "{bad}");
        }
    }
}
