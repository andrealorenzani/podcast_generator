// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Packet.ai (`https://dash.packet.ai/api/v2`), from its public API page; not checked
//! against the live service (REQ-115), so each rental needs the owner's confirmation.
//!
//! What Packet.ai does not have, as documented: a way to give a start script or a key
//! when a machine is created, a timer that destroys it, and a reading of the bill. So:
//! the job is copied over SSH with the SSH key the owner registered once with Packet.ai
//! (the app writes no key anywhere), the machine is destroyed only by this laptop, and
//! the cost is an estimate.

use std::path::PathBuf;
use std::time::Duration;

use reqwest::Method;
use serde_json::{Value, json};

use super::http::{ApiClient, MAX_ROWS, amount, as_text, numeric_id, rows};
use crate::error::{Error, Result};
use crate::secrets::Secret;
use crate::vast::{Charge, CloudApi, CreateSpec, Instance, Offer, OfferFilter};

pub const BASE_URL: &str = "https://dash.packet.ai/api/v2";
const NAME: &str = "Packet.ai";

pub struct PacketAiClient {
    api: ApiClient,
    key_file: PathBuf,
}

fn cloud(message: impl Into<String>) -> Error {
    Error::Cloud(message.into())
}

/// Where the owner's standing SSH key is looked for.
pub fn default_key_file() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_default()
        .join(".ssh")
        .join("id_ed25519")
}

impl PacketAiClient {
    pub fn new(base: &str, key: Secret, backoff: Duration, key_file: PathBuf) -> Result<Self> {
        Ok(PacketAiClient {
            api: ApiClient::new(NAME, base, key, backoff)?,
            key_file,
        })
    }

    /// The products with their regions, as `(product, region, row)`.
    fn products(&self) -> Result<Vec<(String, String, Value)>> {
        let answer = self
            .api
            .expect(Method::GET, "/instances/launch-options", None, true, &[])?;
        let mut out = Vec::new();
        for p in rows(&answer, &["products", "data", "items"]) {
            let Some(product) = as_text(&p["product_id"]).or_else(|| as_text(&p["id"])) else {
                continue;
            };
            let regions: Vec<String> = p["regions"]
                .as_array()
                .map(|list| {
                    list.iter()
                        .filter_map(|r| as_text(r).or_else(|| as_text(&r["id"])))
                        .collect()
                })
                .unwrap_or_default();
            let regions = if regions.is_empty() {
                // Regions listed apart from the products.
                rows(&answer, &["regions"])
                    .iter()
                    .filter_map(|r| as_text(&r["id"]))
                    .collect()
            } else {
                regions
            };
            for region in regions {
                out.push((product.clone(), region, p.clone()));
            }
        }
        Ok(out)
    }

    fn real_instances(&self) -> Result<Vec<Value>> {
        let answer = self
            .api
            .expect(Method::GET, "/instances", None, true, &[])?;
        let list = rows(&answer, &["instances", "data", "items", "results"]);
        if list.len() > MAX_ROWS {
            return Err(cloud("the instance list of Packet.ai does not end"));
        }
        Ok(list.to_vec())
    }
}

fn offer_key(product: &str, region: &str) -> u64 {
    numeric_id(&format!("{product}:{region}"))
}

fn parse_offer(product: &str, region: &str, row: &Value) -> Option<Offer> {
    // Without a price in the API there is nothing to quote.
    let price = ["price_per_hour", "price", "hourly_price"]
        .iter()
        .find_map(|k| amount(&row[*k]))
        .filter(|p| *p > 0.0)?;
    Some(Offer {
        provider: super::ProviderKind::PacketAi,
        id: offer_key(product, region),
        gpu_name: as_text(&row["gpu"])
            .or_else(|| as_text(&row["name"]))
            .unwrap_or_else(|| product.to_string()),
        gpu_ram_gb: ["gpu_memory_gb", "vram_gb", "memory_gb"]
            .iter()
            .find_map(|k| amount(&row[*k]))
            .unwrap_or(0.0),
        cpu_ram_gb: amount(&row["ram_gb"]).unwrap_or(0.0),
        disk_gb: amount(&row["disk_gb"]).unwrap_or(0.0),
        reliability: 0.0,
        location: format!("region {region}"),
        price_per_hour: price,
        storage_per_gb_month: 0.0,
        download_per_gb: 0.0,
    })
}

impl CloudApi for PacketAiClient {
    fn search_offers(&self, filter: &OfferFilter) -> Result<Vec<Offer>> {
        let mut offers: Vec<Offer> = self
            .products()?
            .iter()
            .filter_map(|(p, r, row)| parse_offer(p, r, row))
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
        // Nothing is rented if the owner's key is not there to reach the machine.
        if !self.key_file.is_file() {
            return Err(cloud(format!(
                "Packet.ai is reached with your own SSH key, registered once in the Packet.ai \
                 console: {} was not found",
                self.key_file.display()
            )));
        }
        let (product, region, _) = self
            .products()?
            .into_iter()
            .find(|(p, r, _)| offer_key(p, r) == offer)
            .ok_or_else(|| cloud("that offer is gone: look at the offers again"))?;
        let region_id = region.parse::<u64>().map_or(json!(region), |n| json!(n));
        let body = json!({"product_id": product, "region_id": region_id, "name": spec.label});
        let answer = self.api.expect(
            Method::POST,
            "/instances",
            Some(&body),
            false,
            &[("Idempotency-Key", &spec.label)],
        )?;
        as_text(&answer["id"])
            .map(|id| numeric_id(&id))
            .ok_or_else(|| cloud("Packet.ai did not say which instance it created"))
    }

    fn list_instances(&self) -> Result<Vec<Instance>> {
        let mut out = Vec::new();
        for row in self.real_instances()? {
            let Some(real) = as_text(&row["id"]) else {
                continue;
            };
            let status = row["status"].as_str().unwrap_or("running").to_lowercase();
            if status.starts_with("terminat") || status == "deleted" {
                continue;
            }
            // Where to connect is asked for each machine.
            let connection = self
                .api
                .send(
                    Method::GET,
                    &format!("/instances/{real}/connection"),
                    None,
                    true,
                    &[],
                )?
                .unwrap_or(Value::Null);
            let host = ["host", "ssh_host", "ip", "hostname"]
                .iter()
                .find_map(|k| connection[*k].as_str())
                .map(str::to_string);
            let port = ["port", "ssh_port"]
                .iter()
                .find_map(|k| connection[*k].as_u64())
                .and_then(|p| u16::try_from(p).ok());
            out.push(Instance {
                id: numeric_id(&real),
                label: row["name"].as_str().unwrap_or_default().to_string(),
                status: if host.is_some() {
                    "running".into()
                } else {
                    status
                },
                ssh_host: host,
                ssh_port: port,
                price_per_hour: ["price_per_hour", "price"]
                    .iter()
                    .find_map(|k| amount(&row[*k]))
                    .unwrap_or(0.0),
                started: None,
            });
        }
        Ok(out)
    }

    fn destroy_instance(&self, id: u64) -> Result<()> {
        let found = self
            .real_instances()?
            .into_iter()
            .find(|r| as_text(&r["id"]).is_some_and(|real| numeric_id(&real) == id));
        let Some(real) = found.and_then(|r| as_text(&r["id"])) else {
            return Ok(());
        };
        self.api.send(
            Method::DELETE,
            &format!("/instances/{real}"),
            None,
            true,
            &[],
        )?;
        Ok(())
    }

    /// Packet.ai documents no way to read what was billed: the cost stays an estimate.
    fn charges(&self, _since: u64) -> Result<Vec<Charge>> {
        Ok(Vec::new())
    }

    fn credit(&self) -> Result<f64> {
        Err(cloud(
            "Packet.ai does not tell the credit through this app: look at your Packet.ai account",
        ))
    }

    fn standing_key(&self) -> Option<PathBuf> {
        self.key_file.is_file().then(|| self.key_file.clone())
    }
}
