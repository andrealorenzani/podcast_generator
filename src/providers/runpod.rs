// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! RunPod (`https://api.runpod.io/v2`), from its public OpenAPI description; not checked
//! against the live service (REQ-115), so each rental needs the owner's confirmation.
//!
//! A pod is created with `restarts: {policy: NEVER, terminateOnExit: true}`: when the
//! program the app starts in it ends (at the end of the download window, see
//! [`crate::rental::onstart`]) the pod is removed, with no key of the owner on it.
//! `stopAt` is never used: it stops a pod but leaves it billing for its disk. The access
//! key is a one-off public key given in the pod's environment (`PUBLIC_KEY`).

use std::time::Duration;

use reqwest::Method;
use serde_json::{Value, json};

use super::http::{ApiClient, MAX_ROWS, amount, as_text, numeric_id, rfc3339, rows};
use crate::error::{Error, Result};
use crate::secrets::Secret;
use crate::vast::{Charge, CloudApi, CreateSpec, Instance, Offer, OfferFilter};

pub const BASE_URL: &str = "https://api.runpod.io/v2";
const NAME: &str = "RunPod";

pub struct RunPodClient {
    api: ApiClient,
}

fn cloud(message: impl Into<String>) -> Error {
    Error::Cloud(message.into())
}

impl RunPodClient {
    pub fn new(base: &str, key: Secret, backoff: Duration) -> Result<Self> {
        Ok(RunPodClient {
            api: ApiClient::new(NAME, base, key, backoff)?,
        })
    }

    fn catalog(&self) -> Result<Vec<Value>> {
        let answer = self.api.expect(
            Method::GET,
            "/catalog/gpus?include=AVAILABILITY",
            None,
            true,
            &[],
        )?;
        Ok(rows(&answer, &["gpus", "data", "items", "results"]).to_vec())
    }

    fn pods(&self) -> Result<Vec<Value>> {
        let answer = self.api.expect(Method::GET, "/pods", None, true, &[])?;
        let list = rows(&answer, &["pods", "data", "items", "results"]);
        if list.len() > MAX_ROWS {
            return Err(cloud("the pod list of RunPod does not end"));
        }
        Ok(list.to_vec())
    }
}

/// The hourly price, whether RunPod gives one number or one per cloud.
fn price(row: &Value) -> Option<f64> {
    let p = &row["price"];
    amount(p)
        .or_else(|| amount(&p["secure"]))
        .or_else(|| amount(&p["securePrice"]))
        .filter(|p| *p > 0.0)
}

fn data_centres(row: &Value) -> Vec<String> {
    row["dataCenters"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|d| as_text(d).or_else(|| as_text(&d["id"])))
                .collect()
        })
        .unwrap_or_default()
}

fn parse_offer(row: &Value) -> Option<Offer> {
    let id = as_text(&row["id"])?;
    // Only the secure cloud is offered: the community cloud is peer to peer.
    if row["secure"].as_bool() == Some(false) {
        return None;
    }
    if row["availability"].as_bool() == Some(false)
        || row["availability"]
            .as_str()
            .is_some_and(|a| a.eq_ignore_ascii_case("unavailable"))
    {
        return None;
    }
    Some(Offer {
        provider: super::ProviderKind::RunPod,
        id: numeric_id(&id),
        gpu_name: as_text(&row["name"]).unwrap_or_else(|| id.clone()),
        gpu_ram_gb: amount(&row["memory"])?,
        cpu_ram_gb: amount(&row["minRam"]).unwrap_or(0.0),
        disk_gb: 1000.0,
        reliability: 0.0,
        location: data_centres(row).join(", "),
        price_per_hour: price(row)?,
        storage_per_gb_month: 0.0,
        download_per_gb: 0.0,
    })
}

fn parse_pod(row: &Value) -> Option<Instance> {
    let status = row["status"].as_str().unwrap_or_default().to_uppercase();
    if status == "TERMINATED" {
        return None;
    }
    let direct = &row["ssh"]["direct"];
    Some(Instance {
        id: numeric_id(&as_text(&row["id"])?),
        label: row["name"].as_str().unwrap_or_default().to_string(),
        // Only a pod that runs can be reached.
        status: if status == "RUNNING" {
            "running".into()
        } else {
            status.to_lowercase()
        },
        ssh_host: direct["host"].as_str().map(str::to_string),
        ssh_port: direct["port"].as_u64().and_then(|p| u16::try_from(p).ok()),
        price_per_hour: amount(&row["cost"]).unwrap_or(0.0),
        started: None,
    })
}

impl CloudApi for RunPodClient {
    fn search_offers(&self, filter: &OfferFilter) -> Result<Vec<Offer>> {
        let mut offers: Vec<Offer> = self
            .catalog()?
            .iter()
            .filter_map(parse_offer)
            .filter(|o| {
                o.price_per_hour <= filter.max_price_per_hour
                    && o.gpu_ram_gb >= f64::from(filter.min_gpu_ram_gb)
                    && filter
                        .gpu_name
                        .as_ref()
                        .is_none_or(|n| o.gpu_name.eq_ignore_ascii_case(n))
            })
            .collect();
        offers.sort_by(|a, b| a.price_per_hour.total_cmp(&b.price_per_hour));
        offers.truncate(40);
        Ok(offers)
    }

    fn create_instance(&self, offer: u64, spec: &CreateSpec) -> Result<u64> {
        let row = self
            .catalog()?
            .into_iter()
            .find(|r| as_text(&r["id"]).is_some_and(|id| numeric_id(&id) == offer))
            .ok_or_else(|| cloud("that offer is gone: look at the offers again"))?;
        let body = json!({
            "name": spec.label,
            "image": spec.image,
            "gpu": {"id": row["id"], "count": 1},
            "cloud": "SECURE",
            "dataCenterIds": data_centres(&row),
            "ports": ["22/tcp"],
            "disk": spec.disk_gb,
            // The one-off public key; the pod's sshd reads it.
            "env": {"PUBLIC_KEY": spec.public_key},
            // The pod is removed when the program below ends: no key on the machine.
            "restarts": {"policy": "NEVER", "terminateOnExit": true},
            "entrypoint": ["bash", "-c"],
            "cmd": [spec.onstart],
        });
        let answer = self
            .api
            .expect(Method::POST, "/pods", Some(&body), false, &[])?;
        as_text(&answer["id"])
            .map(|id| numeric_id(&id))
            .ok_or_else(|| cloud("RunPod did not say which pod it created"))
    }

    fn list_instances(&self) -> Result<Vec<Instance>> {
        Ok(self.pods()?.iter().filter_map(parse_pod).collect())
    }

    fn destroy_instance(&self, id: u64) -> Result<()> {
        let found = self
            .pods()?
            .into_iter()
            .find(|r| as_text(&r["id"]).is_some_and(|real| numeric_id(&real) == id));
        let Some(real) = found.and_then(|r| as_text(&r["id"])) else {
            return Ok(());
        };
        // A 404 means it is already gone.
        self.api
            .send(Method::DELETE, &format!("/pods/{real}"), None, true, &[])?;
        Ok(())
    }

    fn charges(&self, since: u64) -> Result<Vec<Charge>> {
        let path = format!("/billing/pods?startTime={}", rfc3339(since));
        let answer = self.api.expect(Method::GET, &path, None, true, &[])?;
        Ok(rows(&answer, &["records", "data", "items", "results"])
            .iter()
            .filter_map(|b| {
                Some(Charge {
                    instance: numeric_id(&as_text(&b["podId"])?),
                    usd: amount(&b["totalAmount"])?,
                })
            })
            .collect())
    }

    fn credit(&self) -> Result<f64> {
        Err(cloud(
            "RunPod does not tell the credit through this app: look at your RunPod account",
        ))
    }
}
