// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! GPU.ai (`https://api.gpu.ai/v1`), from its public OpenAPI description; not checked
//! against the live service (REQ-115). API version: one constant.
//!
//! What matters for the owner's money: GPU.ai ends a machine at one deadline fixed when
//! it is created (`auto_terminate_hours`, whole hours); the app asks for
//! `ceil(run-time limit + download window)` and the quote shows it. The access key of
//! the rental is a one-off public key put on the owner's account under the label of the
//! rental, attached to the instance, and removed when the machine is destroyed.

use std::time::Duration;

use reqwest::Method;
use serde_json::{Value, json};

use super::http::{ApiClient, MAX_ROWS, amount, as_text, numeric_id, rfc3339, rows};
use crate::error::{Error, Result};
use crate::secrets::Secret;
use crate::vast::{Charge, CloudApi, CreateSpec, Instance, Offer, OfferFilter};

pub const BASE_URL: &str = "https://api.gpu.ai/v1";
const NAME: &str = "GPU.ai";
/// GPU.ai accepts 1 to 720 hours.
pub const MAX_DEADLINE_HOURS: u64 = 720;
const DISK_RANGE: std::ops::RangeInclusive<u32> = 10..=1000;
const HOURS_PER_MONTH: f64 = 730.0;
const KEY_PREFIX: &str = "voice-podcast-";

pub struct GpuAiClient {
    api: ApiClient,
}

fn cloud(message: impl Into<String>) -> Error {
    Error::Cloud(message.into())
}

/// The deadline asked at creation: the run-time limit plus the download window, rounded
/// up to whole hours.
pub fn deadline_hours(max_seconds: u64, wait_seconds: u64) -> u64 {
    (max_seconds + wait_seconds)
        .div_ceil(3600)
        .clamp(1, MAX_DEADLINE_HOURS)
}

impl GpuAiClient {
    pub fn new(base: &str, key: Secret, backoff: Duration) -> Result<Self> {
        Ok(GpuAiClient {
            api: ApiClient::new(NAME, base, key, backoff)?,
        })
    }

    /// The one offering of the list with this local identifier, as GPU.ai describes it.
    fn offering(&self, offer: u64) -> Result<Value> {
        let answer = self.api.expect(Method::GET, "/pricing", None, true, &[])?;
        rows(&answer, &["offerings", "data", "items", "results"])
            .iter()
            .find(|o| as_text(&o["offering_id"]).is_some_and(|id| numeric_id(&id) == offer))
            .cloned()
            .ok_or_else(|| cloud("that offer is gone: look at the offers again"))
    }

    fn memory_by_type(&self) -> Result<std::collections::HashMap<String, f64>> {
        let answer = self
            .api
            .expect(Method::GET, "/gpu-types", None, true, &[])?;
        Ok(rows(&answer, &["gpu_types", "data", "items"])
            .iter()
            .filter_map(|t| Some((t["gpu_type"].as_str()?.to_string(), amount(&t["vram_gb"])?)))
            .collect())
    }

    fn ssh_keys(&self) -> Result<Vec<Value>> {
        let answer = self.api.expect(Method::GET, "/ssh-keys", None, true, &[])?;
        Ok(rows(&answer, &["ssh_keys", "keys", "data", "items"]).to_vec())
    }

    fn delete_keys_named(&self, label: &str) -> Result<()> {
        for key in self.ssh_keys()? {
            if key["name"].as_str() == Some(label)
                && let Some(id) = as_text(&key["id"])
            {
                self.api
                    .send(Method::DELETE, &format!("/ssh-keys/{id}"), None, true, &[])?;
            }
        }
        Ok(())
    }

    fn real_instances(&self) -> Result<Vec<Value>> {
        let answer = self
            .api
            .expect(Method::GET, "/instances", None, true, &[])?;
        let list = rows(&answer, &["instances", "data", "items", "results"]);
        if list.len() > MAX_ROWS {
            return Err(cloud("the instance list of GPU.ai does not end"));
        }
        Ok(list.to_vec())
    }
}

fn parse_offer(row: &Value, memory: &std::collections::HashMap<String, f64>) -> Option<Offer> {
    let id = as_text(&row["offering_id"])?;
    let gpu = row["gpu_type"].as_str()?.to_string();
    let price = amount(&row["price_per_hour"]).filter(|p| *p > 0.0)?;
    Some(Offer {
        provider: super::ProviderKind::GpuAi,
        id: numeric_id(&id),
        gpu_ram_gb: memory
            .get(&gpu)
            .copied()
            .or_else(|| amount(&row["vram_gb"]))?,
        gpu_name: gpu,
        cpu_ram_gb: amount(&row["ram_gb"]).unwrap_or(0.0),
        disk_gb: f64::from(*DISK_RANGE.end()),
        reliability: 0.0,
        location: row["region"].as_str().unwrap_or_default().to_string(),
        price_per_hour: price,
        storage_per_gb_month: amount(&row["disk_price_per_gb_hour"]).unwrap_or(0.0)
            * HOURS_PER_MONTH,
        download_per_gb: 0.0,
    })
}

fn parse_instance(row: &Value) -> Option<Instance> {
    let status = row["status"].as_str().unwrap_or_default().to_lowercase();
    // A terminated machine is gone for the app, whatever GPU.ai still lists.
    if status.starts_with("terminat") {
        return None;
    }
    let connection = &row["connection"];
    let host = ["ssh_host", "host", "ip"]
        .iter()
        .find_map(|k| connection[*k].as_str())
        .map(str::to_string);
    let port = ["ssh_port", "port"]
        .iter()
        .find_map(|k| connection[*k].as_u64())
        .and_then(|p| u16::try_from(p).ok());
    Some(Instance {
        id: numeric_id(&as_text(&row["id"])?),
        label: row["name"].as_str().unwrap_or_default().to_string(),
        status,
        ssh_host: host,
        ssh_port: port,
        price_per_hour: amount(&row["price_per_hour"]).unwrap_or(0.0),
        started: None,
    })
}

impl CloudApi for GpuAiClient {
    fn search_offers(&self, filter: &OfferFilter) -> Result<Vec<Offer>> {
        let memory = self.memory_by_type()?;
        let answer = self.api.expect(Method::GET, "/pricing", None, true, &[])?;
        let mut offers: Vec<Offer> = rows(&answer, &["offerings", "data", "items", "results"])
            .iter()
            .filter(|o| o["tier"].as_str().is_none_or(|t| t == "on_demand"))
            .filter(|o| o["gpu_count"].as_u64().is_none_or(|n| n == 1))
            .filter(|o| o["available"].as_bool().unwrap_or(true))
            .filter_map(|o| parse_offer(o, &memory))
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
        let row = self.offering(offer)?;
        let price = amount(&row["price_per_hour"])
            .ok_or_else(|| cloud("GPU.ai gave no price for this offer"))?;
        let key_name = &spec.label;
        let key = self.api.expect(
            Method::POST,
            "/ssh-keys",
            Some(&json!({"name": key_name, "public_key": spec.public_key})),
            false,
            &[("Idempotency-Key", &format!("{key_name}-key"))],
        )?;
        let key_id =
            as_text(&key["id"]).ok_or_else(|| cloud("GPU.ai did not store the access key"))?;
        let body = json!({
            "gpu_type": row["gpu_type"],
            "gpu_count": 1,
            "region": row["region"],
            "tier": "on_demand",
            "offering_id": row["offering_id"],
            // The price quoted to the owner: GPU.ai refuses to rent above it.
            "max_price_per_hour": price,
            "auto_terminate_hours": deadline_hours(spec.max_seconds, spec.wait_seconds),
            "name": spec.label,
            "image": spec.image,
            "disk_gb": spec.disk_gb.clamp(*DISK_RANGE.start(), *DISK_RANGE.end()),
            "ssh_key_ids": [key_id],
            "entrypoint": ["bash", "-c"],
            "cmd": [spec.onstart],
        });
        let created = self.api.expect(
            Method::POST,
            "/instances",
            Some(&body),
            false,
            &[("Idempotency-Key", &spec.label)],
        );
        match created {
            Ok(answer) => as_text(&answer["id"])
                .or_else(|| as_text(&answer["instance_id"]))
                .map(|id| numeric_id(&id))
                .ok_or_else(|| cloud("GPU.ai did not say which instance it created")),
            Err(error) => {
                // Nothing was rented: the key is not left on the account.
                let _ = self.delete_keys_named(&spec.label);
                Err(error)
            }
        }
    }

    fn list_instances(&self) -> Result<Vec<Instance>> {
        Ok(self
            .real_instances()?
            .iter()
            .filter_map(parse_instance)
            .collect())
    }

    fn destroy_instance(&self, id: u64) -> Result<()> {
        let found = self
            .real_instances()?
            .into_iter()
            .find(|r| as_text(&r["id"]).is_some_and(|real| numeric_id(&real) == id));
        let Some(row) = found else {
            return Ok(());
        };
        let real = as_text(&row["id"]).unwrap_or_default();
        self.api.send(
            Method::DELETE,
            &format!("/instances/{real}"),
            None,
            true,
            &[],
        )?;
        if let Some(label) = row["name"].as_str().filter(|n| n.starts_with(KEY_PREFIX)) {
            // Removed once the destroy was accepted; a failure here must not hide it.
            if let Err(error) = self.delete_keys_named(label) {
                tracing::warn!(
                    "the access key of a rental is still on the GPU.ai account: {error}"
                );
            }
        }
        Ok(())
    }

    fn charges(&self, since: u64) -> Result<Vec<Charge>> {
        let path = format!("/usage?start={}&group_by=instance", rfc3339(since));
        let answer = self.api.expect(Method::GET, &path, None, true, &[])?;
        // GPU.ai reports `cost_cents`: converted here, once, assuming US dollars (the
        // currency is not stated in its documentation).
        Ok(rows(&answer, &["buckets", "usage", "data", "items"])
            .iter()
            .filter_map(|b| {
                Some(Charge {
                    instance: numeric_id(&as_text(&b["instance_id"])?),
                    usd: amount(&b["cost_cents"])? / 100.0,
                })
            })
            .collect())
    }

    fn credit(&self) -> Result<f64> {
        Err(cloud(
            "GPU.ai does not tell the credit through this app: look at your GPU.ai account",
        ))
    }

    fn forget(&self, label: &str) -> Result<()> {
        if label.starts_with(KEY_PREFIX) {
            self.delete_keys_named(label)?;
        }
        Ok(())
    }
}
