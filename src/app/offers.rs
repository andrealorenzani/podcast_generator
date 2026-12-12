// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The offer board: what each provider offered the last time it was asked, kept in
//! memory while the app runs (ADR-077). Searches run on their own threads, one at a
//! time per provider; a newer request makes an older answer stale, and the answer of a
//! stale search is dropped (ADR-078, ADR-079). A search only reads offers: it creates,
//! reserves and quotes nothing (REQ-010, REQ-138).

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::providers::ProviderKind;
use crate::vast::{Offer, OfferFilter};

/// What is known about one provider.
#[derive(Debug, Clone)]
enum State {
    /// Never asked.
    Idle,
    /// The first search is running: there is no list yet.
    Searching,
    Ready {
        offers: Vec<Offer>,
        /// The choices the list was searched with.
        filter: OfferFilter,
        at: u64,
    },
    Failed {
        message: String,
    },
}

#[derive(Debug, Clone)]
struct Slot {
    state: State,
    /// A new search runs while the last list is still shown.
    updating: bool,
    /// Counts the requests; an answer is kept only if it is for the newest.
    generation: u64,
    /// The newest request that waits for the search that is running.
    pending: Option<OfferFilter>,
    last_start: Option<Instant>,
    running: bool,
}

impl Default for Slot {
    fn default() -> Self {
        Slot {
            state: State::Idle,
            updating: false,
            generation: 0,
            pending: None,
            last_start: None,
            running: false,
        }
    }
}

/// A search to run now, after `wait`.
#[derive(Debug, Clone)]
pub struct Run {
    pub generation: u64,
    pub filter: OfferFilter,
    /// The spacing between two searches of one provider.
    pub wait: Duration,
}

/// One provider as the form shows it.
#[derive(Debug, Clone, Serialize)]
pub struct ProviderLine {
    pub code: &'static str,
    pub name: &'static str,
    /// `idle`, `searching`, `ready` or `failed`.
    pub state: &'static str,
    /// The list shown is being renewed.
    pub updating: bool,
    /// Why the search failed, for `failed`.
    pub message: String,
    pub offers: usize,
    /// When the list shown was received (seconds since the Unix epoch); 0 without a list.
    pub at: u64,
}

pub struct Board {
    slots: Mutex<HashMap<ProviderKind, Slot>>,
    version: AtomicU64,
    spacing: Duration,
}

impl Board {
    pub fn new(spacing: Duration) -> Self {
        Board {
            slots: Mutex::default(),
            version: AtomicU64::new(0),
            spacing,
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<ProviderKind, Slot>> {
        self.slots.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Changes at every change of any slot: the window reads the board again when it moves.
    pub fn version(&self) -> u64 {
        self.version.load(Ordering::SeqCst)
    }

    fn bump(&self) {
        self.version.fetch_add(1, Ordering::SeqCst);
    }

    /// A request for new offers of a provider. Returns the search to start, or `None`
    /// when one is already running: the request waits, and the newest one wins.
    pub fn request(&self, kind: ProviderKind, filter: OfferFilter, now: Instant) -> Option<Run> {
        let mut slots = self.lock();
        let slot = slots.entry(kind).or_default();
        slot.generation += 1;
        if slot.running {
            slot.pending = Some(filter);
            if matches!(slot.state, State::Ready { .. }) {
                slot.updating = true;
            }
            self.bump();
            return None;
        }
        Some(self.start(slot, filter, now))
    }

    fn start(&self, slot: &mut Slot, filter: OfferFilter, now: Instant) -> Run {
        let wait = slot.last_start.map_or(Duration::ZERO, |t| {
            (t + self.spacing).saturating_duration_since(now)
        });
        slot.last_start = Some(now + wait);
        slot.running = true;
        slot.pending = None;
        if matches!(slot.state, State::Ready { .. }) {
            slot.updating = true;
        } else {
            slot.state = State::Searching;
            slot.updating = false;
        }
        self.bump();
        Run {
            generation: slot.generation,
            filter,
            wait,
        }
    }

    /// The end of a search. The answer is kept only if no newer request was made since;
    /// a request that waited starts now. `at` is the time of the answer.
    pub fn finish(
        &self,
        kind: ProviderKind,
        run: &Run,
        result: Result<Vec<Offer>, String>,
        now: Instant,
        at: u64,
    ) -> Option<Run> {
        let mut slots = self.lock();
        let slot = slots.entry(kind).or_default();
        slot.running = false;
        if run.generation == slot.generation || slot.pending.is_none() {
            slot.state = match result {
                Ok(offers) => State::Ready {
                    offers,
                    filter: run.filter.clone(),
                    at,
                },
                Err(message) => State::Failed { message },
            };
            slot.updating = false;
        }
        self.bump();
        let pending = slot.pending.take()?;
        Some(self.start(slot, pending, now))
    }

    /// Keeps the answer of a search made by the caller (nothing else was running).
    pub fn store(
        &self,
        kind: ProviderKind,
        filter: &OfferFilter,
        result: Result<Vec<Offer>, String>,
        at: u64,
    ) {
        let mut slots = self.lock();
        let slot = slots.entry(kind).or_default();
        if slot.running {
            return;
        }
        slot.state = match result {
            Ok(offers) => State::Ready {
                offers,
                filter: filter.clone(),
                at,
            },
            Err(message) => State::Failed { message },
        };
        slot.updating = false;
        self.bump();
    }

    /// The list of a provider, if it was searched with these choices. It is the list
    /// shown also while a newer one is on its way.
    /// A list received before `oldest` (seconds since the Unix epoch) is too old.
    pub fn cached(
        &self,
        kind: ProviderKind,
        filter: &OfferFilter,
        oldest: u64,
    ) -> Option<Vec<Offer>> {
        match self.lock().get(&kind).map(|s| &s.state) {
            Some(State::Ready {
                offers,
                filter: found,
                at,
            }) if found == filter && *at >= oldest => Some(offers.clone()),
            _ => None,
        }
    }

    /// A search of this provider is running.
    pub fn is_running(&self, kind: ProviderKind) -> bool {
        self.lock().get(&kind).is_some_and(|s| s.running)
    }

    pub fn line(&self, kind: ProviderKind) -> ProviderLine {
        let slots = self.lock();
        let slot = slots.get(&kind).cloned().unwrap_or_default();
        let (state, message, offers, at) = match &slot.state {
            State::Idle => ("idle", String::new(), 0, 0),
            State::Searching => ("searching", String::new(), 0, 0),
            State::Ready { offers, at, .. } => ("ready", String::new(), offers.len(), *at),
            State::Failed { message } => ("failed", message.clone(), 0, 0),
        };
        ProviderLine {
            code: kind.code(),
            name: kind.name(),
            state,
            updating: slot.updating,
            message,
            offers,
            at,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::offer;

    const KIND: ProviderKind = ProviderKind::Vast;

    fn filter(price: f64) -> OfferFilter {
        OfferFilter {
            min_gpu_ram_gb: 20,
            max_price_per_hour: price,
            disk_gb: 40,
            gpu_name: None,
        }
    }

    fn board() -> (Board, Instant) {
        (Board::new(Duration::from_secs(5)), Instant::now())
    }

    // covers: REQ-139
    #[test]
    fn stale_result_dropped() {
        let (board, t0) = board();
        let first = board.request(KIND, filter(1.0), t0).unwrap();
        // A newer request waits; the older answer is not kept.
        assert!(board.request(KIND, filter(2.0), t0).is_none());
        let next = board
            .finish(KIND, &first, Ok(vec![offer(1, 0.5)]), t0, 10)
            .expect("the newest request starts");
        assert_eq!(board.line(KIND).state, "searching");
        assert!(board.cached(KIND, &filter(1.0), 0).is_none());
        assert_eq!(next.filter, filter(2.0));
        assert_eq!(next.generation, 2);
        // The newest answer is kept.
        assert!(
            board
                .finish(KIND, &next, Ok(vec![offer(2, 0.6)]), t0, 20)
                .is_none()
        );
        let kept = board.cached(KIND, &filter(2.0), 0).unwrap();
        assert_eq!(kept[0].id, 2);
    }

    // covers: REQ-139
    #[test]
    fn renewal_keeps_last_list_updating() {
        let (board, t0) = board();
        let first = board.request(KIND, filter(1.0), t0).unwrap();
        board.finish(KIND, &first, Ok(vec![offer(1, 0.5)]), t0, 1);
        let t1 = t0 + Duration::from_secs(60);
        let renewal = board.request(KIND, filter(1.0), t1).unwrap();
        let line = board.line(KIND);
        assert!(line.updating && line.state == "ready" && line.offers == 1);
        assert_eq!(board.cached(KIND, &filter(1.0), 0).unwrap()[0].id, 1);
        board.finish(KIND, &renewal, Ok(vec![offer(2, 0.4)]), t1, 2);
        let line = board.line(KIND);
        assert!(!line.updating);
        assert_eq!(board.cached(KIND, &filter(1.0), 0).unwrap()[0].id, 2);
    }

    // covers: REQ-138
    #[test]
    fn one_search_per_provider_at_a_time() {
        let (board, t0) = board();
        let run = board.request(KIND, filter(1.0), t0).unwrap();
        assert!(board.is_running(KIND));
        for price in [2.0, 3.0, 4.0] {
            assert!(board.request(KIND, filter(price), t0).is_none());
        }
        // Only the newest request is kept, and it starts when the running one ends.
        let next = board.finish(KIND, &run, Err("down".into()), t0, 1).unwrap();
        assert_eq!(next.filter, filter(4.0));
        assert!(board.finish(KIND, &next, Ok(vec![]), t0, 2).is_none());
        assert!(!board.is_running(KIND));
        // Another provider is not held back.
        assert!(
            board
                .request(ProviderKind::RunPod, filter(1.0), t0)
                .is_some()
        );
    }

    // covers: REQ-139
    #[test]
    fn two_searches_of_a_provider_are_spaced() {
        let (board, t0) = board();
        let first = board.request(KIND, filter(1.0), t0).unwrap();
        assert_eq!(first.wait, Duration::ZERO);
        board.finish(KIND, &first, Ok(vec![]), t0 + Duration::from_secs(1), 1);
        let second = board
            .request(KIND, filter(1.0), t0 + Duration::from_secs(2))
            .unwrap();
        assert_eq!(second.wait, Duration::from_secs(3));
        board.finish(KIND, &second, Ok(vec![]), t0 + Duration::from_secs(9), 2);
        let third = board
            .request(KIND, filter(1.0), t0 + Duration::from_secs(20))
            .unwrap();
        assert_eq!(third.wait, Duration::ZERO);
    }

    // covers: REQ-140
    #[test]
    fn a_failed_provider_keeps_its_own_message() {
        let (board, t0) = board();
        let run = board.request(KIND, filter(1.0), t0).unwrap();
        board.finish(
            KIND,
            &run,
            Err("rate limited by Vast.ai, try again in 120 s".into()),
            t0,
            1,
        );
        let line = board.line(KIND);
        assert_eq!(line.state, "failed");
        assert!(line.message.contains("120"));
        assert_eq!(board.line(ProviderKind::GpuAi).state, "idle");
    }
}
