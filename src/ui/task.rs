// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Slow work (the network, big files) runs on a worker thread; its result comes back to
//! the window as a closure applied to the window's own state, so no state is shared.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use super::Studio;
use crate::app::App;
use crate::error::Result;

pub type Apply = Box<dyn FnOnce(&mut Studio) + Send>;

pub enum Done {
    Apply(Apply),
    Failed(String),
}

pub struct Tasks {
    tx: Sender<Done>,
    rx: Mutex<Receiver<Done>>,
    pending: Arc<AtomicUsize>,
    ctx: egui::Context,
}

impl Tasks {
    pub fn new(ctx: egui::Context) -> Self {
        let (tx, rx) = channel();
        Tasks {
            tx,
            rx: Mutex::new(rx),
            pending: Arc::default(),
            ctx,
        }
    }

    /// Runs `work` on a thread. What it returns is applied to the window; an error is
    /// shown to the owner.
    pub fn spawn(
        &self,
        app: &Arc<App>,
        work: impl FnOnce(&Arc<App>) -> Result<Apply> + Send + 'static,
    ) {
        self.pending.fetch_add(1, Ordering::SeqCst);
        let (app, tx, ctx, pending) = (
            app.clone(),
            self.tx.clone(),
            self.ctx.clone(),
            self.pending.clone(),
        );
        std::thread::spawn(move || {
            let done = match catch_unwind(AssertUnwindSafe(|| work(&app))) {
                Ok(Ok(apply)) => Done::Apply(apply),
                Ok(Err(error)) => Done::Failed(error.to_string()),
                Err(_) => Done::Failed("something went wrong inside the program".into()),
            };
            let _ = tx.send(done);
            pending.fetch_sub(1, Ordering::SeqCst);
            ctx.request_repaint();
        });
    }

    /// Waits until every task has come back (tests).
    #[cfg(test)]
    pub fn wait(&self) {
        while self.pending.load(Ordering::SeqCst) > 0 {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    /// What has come back so far.
    pub fn drain(&self) -> Vec<Done> {
        let rx = self.rx.lock().unwrap_or_else(|e| e.into_inner());
        rx.try_iter().collect()
    }
}
