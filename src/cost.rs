// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Money: the owner's limits, price quotes he must confirm, and the spending record.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{Result, invalid, refused};
use crate::settings::ModelSize;
use crate::store::{read_json_or_default, write_json};
use crate::vast::Offer;

/// How long a quote can be confirmed.
pub const QUOTE_SECONDS: u64 = 600;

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
            spending_limit: 5.0,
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
    pub estimated_hours: f64,
    pub estimated_cost: f64,
    /// Price per hour times the time limit.
    pub worst_case_cost: f64,
    pub expires_at: u64,
    /// Warnings the owner must see before confirming.
    pub notices: Vec<String>,
    #[serde(skip)]
    pub limits: Limits,
    #[serde(skip)]
    pub model_size: ModelSize,
}

/// Quotes waiting for confirmation.
#[derive(Default)]
pub struct QuoteBook {
    quotes: Mutex<HashMap<Uuid, Quote>>,
}

pub struct QuoteRequest {
    pub purpose: Purpose,
    pub offer: Offer,
    pub estimated_hours: f64,
    pub limits: Limits,
    pub model_size: ModelSize,
    pub notices: Vec<String>,
}

impl QuoteBook {
    pub fn issue(&self, request: QuoteRequest, now: u64) -> Result<Quote> {
        let QuoteRequest {
            purpose,
            offer,
            estimated_hours,
            limits,
            model_size,
            notices,
        } = request;
        if offer.price_per_hour > limits.max_price_per_hour {
            return Err(refused("this offer costs more than your price limit"));
        }
        let worst_case_cost = offer.price_per_hour * limits.max_hours;
        if worst_case_cost > limits.spending_limit {
            return Err(refused(format!(
                "this rental could cost {worst_case_cost:.2} USD, more than your spending limit of \
                 {:.2} USD: lower the maximum run time or raise the limit in Settings",
                limits.spending_limit
            )));
        }
        let quote = Quote {
            id: Uuid::new_v4(),
            purpose,
            estimated_cost: offer.price_per_hour * estimated_hours.min(limits.max_hours),
            offer,
            max_hours: limits.max_hours,
            estimated_hours,
            worst_case_cost,
            expires_at: now + QUOTE_SECONDS,
            notices,
            limits,
            model_size,
        };
        let mut quotes = self.quotes.lock().unwrap_or_else(|e| e.into_inner());
        quotes.retain(|_, q| q.expires_at >= now);
        quotes.insert(quote.id, quote.clone());
        Ok(quote)
    }

    /// The owner's confirmation. A quote works once, before it expires, and only while
    /// the settings it was made with are unchanged.
    pub fn confirm(
        &self,
        id: Uuid,
        limits: &Limits,
        model_size: ModelSize,
        now: u64,
    ) -> Result<Quote> {
        let mut quotes = self.quotes.lock().unwrap_or_else(|e| e.into_inner());
        let quote = quotes
            .remove(&id)
            .ok_or_else(|| refused("ask for the price first, then confirm it"))?;
        if now > quote.expires_at {
            return Err(refused("this price has expired: ask for it again"));
        }
        if quote.limits != *limits || quote.model_size != model_size {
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
    pub spent: Option<f64>,
    pub instance: Option<u64>,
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
    pub fn reserve(&self, job: Uuid, amount: f64, limit: f64) -> Result<()> {
        self.change(|entries| {
            let open: f64 = entries
                .iter()
                .filter(|e| e.spent.is_none())
                .map(|e| e.reserved)
                .sum();
            if open + amount > limit + 1e-9 {
                return Err(refused(format!(
                    "the spending limit of {limit:.2} USD would be exceeded: {open:.2} USD is held \
                     by machines not yet confirmed destroyed"
                )));
            }
            entries.push(Entry {
                job,
                reserved: amount,
                spent: None,
                instance: None,
            });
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

    fn request(price: f64, limits: Limits) -> QuoteRequest {
        QuoteRequest {
            purpose: Purpose::Render {
                episode: Uuid::new_v4(),
            },
            offer: offer(1, price),
            estimated_hours: 2.0,
            limits,
            model_size: ModelSize::Large,
            notices: vec![],
        }
    }

    // covers: REQ-011
    #[test]
    fn default_limits_and_validation() {
        let d = Limits::default();
        assert_eq!(
            (d.max_price_per_hour, d.max_hours, d.spending_limit),
            (0.60, 6.0, 5.0)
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

    // covers: REQ-010, REQ-011
    #[test]
    fn a_quote_shows_costs_and_respects_the_limits() {
        let book = QuoteBook::default();
        let limits = Limits::default();
        let quote = book.issue(request(0.5, limits), 100).unwrap();
        assert!((quote.estimated_cost - 1.0).abs() < 1e-9);
        assert!((quote.worst_case_cost - 3.0).abs() < 1e-9);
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

    // covers: REQ-010
    #[test]
    fn a_quote_is_confirmed_once_in_time_with_unchanged_settings() {
        let book = QuoteBook::default();
        let limits = Limits::default();
        let confirm = |id, limits: &Limits, size, now| book.confirm(id, limits, size, now);
        assert!(confirm(Uuid::new_v4(), &limits, ModelSize::Large, 0).is_err());
        let quote = book.issue(request(0.5, limits), 100).unwrap();
        confirm(quote.id, &limits, ModelSize::Large, 700).unwrap();
        assert!(confirm(quote.id, &limits, ModelSize::Large, 700).is_err());
        let late = book.issue(request(0.5, limits), 100).unwrap();
        assert!(
            confirm(late.id, &limits, ModelSize::Large, 701)
                .unwrap_err()
                .to_string()
                .contains("expired")
        );
        let changed = book.issue(request(0.5, limits), 100).unwrap();
        let other = Limits {
            max_hours: 5.0,
            ..limits
        };
        assert!(confirm(changed.id, &other, ModelSize::Large, 101).is_err());
        let model = book.issue(request(0.5, limits), 100).unwrap();
        assert!(confirm(model.id, &limits, ModelSize::Small, 101).is_err());
    }

    // covers: REQ-011
    #[test]
    fn the_ledger_blocks_new_rentals_over_the_spending_limit() {
        let tmp = tempfile::tempdir().unwrap();
        let ledger = Ledger::new(tmp.path().join("ledger.json"));
        let (a, b, c) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        ledger.reserve(a, 3.0, 5.0).unwrap();
        ledger.attach(a, 42).unwrap();
        // The first machine is still open: 3 + 3 > 5.
        assert!(ledger.reserve(b, 3.0, 5.0).is_err());
        ledger.settle(a, 1.2).unwrap();
        ledger.reserve(b, 3.0, 5.0).unwrap();
        ledger.attach(b, 43).unwrap();
        ledger.settle_instance(43).unwrap();
        ledger.reserve(c, 5.0, 5.0).unwrap();
        let spent: Vec<Option<f64>> = ledger.entries().unwrap().iter().map(|e| e.spent).collect();
        assert_eq!(spent, vec![Some(1.2), Some(3.0), None]);
    }
}
