// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The choices of a rental form (REQ-095, REQ-130): every option is a dropdown. Provider
//! fields are filled only with what the offers of the providers give; the app's own
//! fields use its own fixed lists. The default is the best choice for the job.

use serde::Serialize;

use crate::cost::RentalOptions;
use crate::providers::ProviderKind;
use crate::settings::LastRental;
use crate::vast::Offer;

/// Who fills the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// The offers of the providers.
    Provider,
    /// The app's own list.
    App,
}

/// One dropdown: its options, the default and where the list comes from.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Choice<T> {
    pub options: Vec<T>,
    pub default: Option<T>,
    pub source: Source,
    /// A provider field that offers no choice (zero or one value): shown read-only as
    /// "provider decides: <value or not stated>".
    pub read_only: Option<String>,
}

impl<T: Clone + PartialOrd + ToString> Choice<T> {
    fn app(options: Vec<T>, default: T) -> Self {
        let mut options = options;
        if !options.contains(&default) {
            options.push(default.clone());
        }
        options.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        Choice {
            options,
            default: Some(default),
            source: Source::App,
            read_only: None,
        }
    }

    fn provider(options: Vec<T>, default: Option<T>) -> Self {
        let read_only = (options.len() <= 1).then(|| {
            let value = options.first().map(ToString::to_string);
            format!("provider decides: {}", value.unwrap_or("not stated".into()))
        });
        Choice {
            options,
            default,
            source: Source::Provider,
            read_only,
        }
    }
}

/// Every dropdown of the form of a rented machine.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Choices {
    pub provider: Choice<String>,
    pub gpu_name: Choice<String>,
    pub min_gpu_ram_gb: Choice<u32>,
    pub disk_gb: Choice<u32>,
    pub max_price_per_hour: Choice<f64>,
    pub max_hours: Choice<f64>,
    pub wait_hours: Choice<f64>,
}

/// The index of the offer to start from: the one of the owner's last rental when the same
/// provider offers the same GPU model again; otherwise the cheapest, with equal prices
/// decided by reliability.
pub fn best_offer(offers: &[Offer], last: Option<&LastRental>) -> Option<usize> {
    let cheapest = |only: &dyn Fn(&Offer) -> bool| {
        offers
            .iter()
            .enumerate()
            .filter(|(_, o)| only(o))
            .min_by(|(_, a), (_, b)| {
                a.price_per_hour
                    .total_cmp(&b.price_per_hour)
                    .then(b.reliability.total_cmp(&a.reliability))
            })
            .map(|(i, _)| i)
    };
    last.and_then(|l| {
        cheapest(&|o| o.provider == l.provider && o.gpu_name.eq_ignore_ascii_case(&l.gpu_name))
    })
    .or_else(|| cheapest(&|_| true))
}

fn distinct<T: PartialEq + Clone>(
    values: impl Iterator<Item = T>,
    order: impl Fn(&T, &T) -> std::cmp::Ordering,
) -> Vec<T> {
    let mut out: Vec<T> = Vec::new();
    for v in values {
        if !out.contains(&v) {
            out.push(v);
        }
    }
    out.sort_by(order);
    out
}

/// The dropdowns for the offers found. `keyed` are the providers with a key; `best` is
/// the offer the form starts from; `rental` holds the defaults the job needs.
pub fn build(
    offers: &[Offer],
    keyed: &[ProviderKind],
    rental: &RentalOptions,
    best: Option<&Offer>,
) -> Choices {
    let providers = distinct(
        offers.iter().map(|o| o.provider.code().to_string()),
        |a, b| a.cmp(b),
    );
    let providers = if providers.is_empty() {
        keyed.iter().map(|k| k.code().to_string()).collect()
    } else {
        providers
    };
    let gpus = distinct(
        offers
            .iter()
            .map(|o| o.gpu_name.clone())
            .filter(|n| !n.is_empty()),
        |a, b| a.cmp(b),
    );
    let memory = distinct(offers.iter().map(|o| o.gpu_ram_gb.floor() as u32), u32::cmp);
    let disks = distinct(offers.iter().map(|o| o.disk_gb.floor() as u32), u32::cmp);
    Choices {
        provider: Choice::provider(providers, best.map(|o| o.provider.code().to_string())),
        gpu_name: Choice::provider(gpus, best.map(|o| o.gpu_name.clone())),
        min_gpu_ram_gb: Choice::provider(memory, Some(rental.min_gpu_ram_gb)),
        disk_gb: Choice::provider(disks, Some(rental.disk_gb)),
        max_price_per_hour: Choice::app(
            vec![0.25, 0.5, 1.0, 1.5, 2.0, 3.0],
            rental.max_price_per_hour,
        ),
        max_hours: Choice::app(vec![1.0, 2.0, 4.0, 6.0, 8.0, 12.0, 24.0], rental.max_hours),
        wait_hours: Choice::app(vec![1.0, 2.0, 3.0, 6.0, 12.0, 24.0], rental.wait_hours),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cost::{DEFAULT_WAIT_HOURS, Limits};
    use crate::testkit::offer;

    fn offers() -> Vec<Offer> {
        let mut a = offer(1, 0.40);
        a.gpu_name = "RTX 4090".into();
        a.gpu_ram_gb = 24.0;
        a.disk_gb = 300.0;
        let mut b = offer(2, 0.30);
        b.gpu_name = "RTX 3090".into();
        b.disk_gb = 500.0;
        let mut c = offer(3, 0.30);
        c.gpu_name = "RTX 3090".into();
        c.reliability = 0.90;
        c.provider = ProviderKind::RunPod;
        vec![a, b, c]
    }

    fn last(provider: ProviderKind, gpu: &str) -> LastRental {
        LastRental {
            provider,
            gpu_name: gpu.into(),
            disk_gb: 80,
            max_hours: 6.0,
            wait_hours: 3.0,
        }
    }

    // covers: REQ-130
    #[test]
    fn default_prefers_last_settings_that_fit() {
        let all = offers();
        // Nothing remembered: the cheapest, and among equal prices the more reliable.
        assert_eq!(best_offer(&all, None), Some(1));
        // The last rental still fits: kept, though a cheaper offer of another GPU exists.
        assert_eq!(
            best_offer(&all, Some(&last(ProviderKind::Vast, "rtx 4090"))),
            Some(0)
        );
        // It does not fit any more (the provider no longer offers that GPU): the cheapest.
        assert_eq!(
            best_offer(&all, Some(&last(ProviderKind::GpuAi, "RTX 4090"))),
            Some(1)
        );
        assert_eq!(best_offer(&[], None), None);
    }

    // covers: REQ-130, REQ-095
    #[test]
    fn options_come_from_the_offers() {
        let all = offers();
        let limits = Limits::default();
        let rental = RentalOptions {
            gpu_name: None,
            min_gpu_ram_gb: 16,
            disk_gb: 80,
            max_price_per_hour: limits.max_price_per_hour,
            max_hours: limits.max_hours,
            wait_hours: DEFAULT_WAIT_HOURS,
            offer_id: None,
            provider: None,
        };
        let choices = build(&all, &[ProviderKind::Vast], &rental, Some(&all[1]));
        assert_eq!(choices.gpu_name.options, ["RTX 3090", "RTX 4090"]);
        assert_eq!(choices.gpu_name.default.as_deref(), Some("RTX 3090"));
        assert_eq!(choices.provider.options, ["runpod", "vast"]);
        assert_eq!(choices.disk_gb.options, [300, 500]);
        assert!(choices.gpu_name.read_only.is_none());
        assert_eq!(choices.gpu_name.source, Source::Provider);
        // The app's own fields are its own lists, with the current limit among them.
        assert_eq!(choices.max_hours.source, Source::App);
        assert!(choices.max_hours.options.contains(&limits.max_hours));
        assert!(
            choices
                .max_price_per_hour
                .options
                .contains(&limits.max_price_per_hour)
        );
        assert_eq!(choices.wait_hours.default, Some(DEFAULT_WAIT_HOURS));
        // Only offers of values the provider states are choices.
        let none = build(&[], &[ProviderKind::Vast], &rental, None);
        assert!(none.gpu_name.options.is_empty());
        assert_eq!(none.provider.options, ["vast"]);
    }

    // covers: REQ-130
    #[test]
    fn provider_without_a_field_follows_q1() {
        let rental = RentalOptions {
            gpu_name: None,
            min_gpu_ram_gb: 16,
            disk_gb: 80,
            max_price_per_hour: 0.6,
            max_hours: 6.0,
            wait_hours: 3.0,
            offer_id: None,
            provider: None,
        };
        let mut only = offer(9, 0.5);
        only.gpu_name = String::new();
        let choices = build(&[only.clone()], &[ProviderKind::Vast], &rental, Some(&only));
        // No GPU model stated: read-only, "not stated".
        assert_eq!(
            choices.gpu_name.read_only.as_deref(),
            Some("provider decides: not stated")
        );
        // One single value: read-only with the value.
        assert_eq!(
            choices.provider.read_only.as_deref(),
            Some("provider decides: vast")
        );
        // The fields of the app are never read-only.
        assert!(choices.max_hours.read_only.is_none());
    }
}
