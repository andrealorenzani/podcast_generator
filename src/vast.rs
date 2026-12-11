// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The part of the Vast.ai REST API the app uses.

use std::time::Duration;

use reqwest::Method;
use reqwest::blocking::Client as Http;
use serde::Serialize;
use serde_json::{Value, json};

use crate::error::{Error, Result};
use crate::secrets::Secret;

pub const BASE_URL: &str = "https://console.vast.ai";
const ATTEMPTS: u32 = 3;
/// The instance list is paged; this bounds the loop.
const MAX_PAGES: usize = 40;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Offer {
    pub id: u64,
    pub gpu_name: String,
    pub gpu_ram_gb: f64,
    pub price_per_hour: f64,
    pub location: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Instance {
    pub id: u64,
    pub label: String,
    pub status: String,
    pub ssh_host: Option<String>,
    pub ssh_port: Option<u16>,
    pub price_per_hour: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct OfferFilter {
    pub min_gpu_ram_gb: u32,
    pub max_price_per_hour: f64,
    pub disk_gb: u32,
}

#[derive(Debug, Clone)]
pub struct CreateSpec {
    pub image: String,
    pub disk_gb: u32,
    pub onstart: String,
    pub label: String,
}

/// What the app asks of the cloud provider.
pub trait CloudApi: Send + Sync {
    /// Offers on verified datacentre hosts matching the filter, cheapest first.
    fn search_offers(&self, filter: &OfferFilter) -> Result<Vec<Offer>>;
    /// Rents an offer; returns the instance id.
    fn create_instance(&self, offer: u64, spec: &CreateSpec) -> Result<u64>;
    fn list_instances(&self) -> Result<Vec<Instance>>;
    /// Destroying an instance that is already gone is not an error.
    fn destroy_instance(&self, id: u64) -> Result<()>;
    /// Prepaid credit in US dollars.
    fn credit(&self) -> Result<f64>;
}

pub struct VastClient {
    base: String,
    key: Secret,
    http: Http,
    backoff: Duration,
}

fn cloud(message: impl Into<String>) -> Error {
    Error::Cloud(message.into())
}

impl VastClient {
    /// `base` must use HTTPS; plain HTTP is accepted only for this machine (tests).
    pub fn new(base: &str, key: Secret, backoff: Duration) -> Result<Self> {
        if !base.starts_with("https://") && !base.starts_with("http://127.0.0.1:") {
            return Err(cloud("the Vast.ai address must use HTTPS"));
        }
        let http = Http::builder()
            .timeout(Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| cloud(format!("cannot prepare the connection: {e}")))?;
        Ok(VastClient {
            base: base.trim_end_matches('/').to_string(),
            key,
            http,
            backoff,
        })
    }

    /// Sends a request. `retry` is false for the call that creates a rental, which must
    /// never be sent twice. A 404 gives `None`.
    fn send(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
        retry: bool,
    ) -> Result<Option<Value>> {
        let attempts = if retry { ATTEMPTS } else { 1 };
        let mut last = cloud("Vast.ai did not answer");
        for attempt in 0..attempts {
            if attempt > 0 {
                std::thread::sleep(self.backoff * attempt);
            }
            let mut request = self
                .http
                .request(method.clone(), format!("{}{path}", self.base))
                .bearer_auth(self.key.expose());
            if let Some(body) = body {
                request = request.json(body);
            }
            let response = match request.send() {
                Ok(response) => response,
                Err(e) => {
                    last = cloud(self.key.redact(&format!("cannot reach Vast.ai: {e}")));
                    continue;
                }
            };
            let status = response.status().as_u16();
            match status {
                200..=299 => {
                    let value = response
                        .json::<Value>()
                        .map_err(|_| cloud("Vast.ai sent an unreadable answer"))?;
                    return Ok(Some(value));
                }
                401 | 403 => {
                    return Err(cloud(
                        "Vast.ai refused the API key: check it in Settings and its permissions",
                    ));
                }
                404 => return Ok(None),
                _ => {
                    let detail: String = response
                        .text()
                        .unwrap_or_default()
                        .chars()
                        .take(200)
                        .collect();
                    last = cloud(
                        self.key
                            .redact(&format!("Vast.ai answered {status}: {detail}")),
                    );
                    if status != 429 && status < 500 {
                        break;
                    }
                }
            }
        }
        Err(last)
    }

    fn expect(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
        retry: bool,
    ) -> Result<Value> {
        self.send(method, path, body, retry)?
            .ok_or_else(|| cloud("Vast.ai does not know this address (404)"))
    }
}

fn parse_offer(value: &Value) -> Option<Offer> {
    Some(Offer {
        id: value["id"].as_u64()?,
        gpu_name: value["gpu_name"].as_str().unwrap_or("GPU").to_string(),
        gpu_ram_gb: value["gpu_ram"].as_f64()? / 1024.0,
        price_per_hour: value["dph_total"].as_f64().filter(|p| *p > 0.0)?,
        location: value["geolocation"].as_str().unwrap_or("").to_string(),
    })
}

fn parse_instance(value: &Value) -> Option<Instance> {
    Some(Instance {
        id: value["id"].as_u64()?,
        label: value["label"].as_str().unwrap_or("").to_string(),
        status: value["actual_status"].as_str().unwrap_or("").to_string(),
        ssh_host: value["ssh_host"].as_str().map(str::to_string),
        ssh_port: value["ssh_port"]
            .as_u64()
            .and_then(|p| u16::try_from(p).ok()),
        price_per_hour: value["dph_total"].as_f64().unwrap_or(0.0),
    })
}

impl CloudApi for VastClient {
    fn search_offers(&self, filter: &OfferFilter) -> Result<Vec<Offer>> {
        // A "24 GB" card reports slightly less than 24 GiB.
        let min_ram_mb = filter.min_gpu_ram_gb * 1000;
        let query = json!({
            "verified": {"eq": true},
            "datacenter": {"eq": true},
            "rentable": {"eq": true},
            "num_gpus": {"eq": 1},
            "gpu_ram": {"gte": min_ram_mb},
            "disk_space": {"gte": filter.disk_gb},
            "dph_total": {"lte": filter.max_price_per_hour},
            "order": [["dph_total", "asc"]],
            "type": "on-demand",
            "limit": 20,
        });
        let answer = self.expect(Method::POST, "/api/v0/bundles/", Some(&query), true)?;
        let mut offers: Vec<Offer> = answer["offers"]
            .as_array()
            .ok_or_else(|| cloud("Vast.ai sent no offer list"))?
            .iter()
            .filter(|o| o["verification"].as_str() != Some("unverified"))
            .filter_map(parse_offer)
            // The limits are checked here too, whatever the server filtered.
            .filter(|o| {
                o.price_per_hour <= filter.max_price_per_hour
                    && o.gpu_ram_gb * 1024.0 >= f64::from(min_ram_mb)
            })
            .collect();
        offers.sort_by(|a, b| a.price_per_hour.total_cmp(&b.price_per_hour));
        Ok(offers)
    }

    fn create_instance(&self, offer: u64, spec: &CreateSpec) -> Result<u64> {
        let body = json!({
            "image": spec.image,
            "disk": spec.disk_gb,
            "onstart": spec.onstart,
            "label": spec.label,
            "runtype": "ssh",
        });
        let answer = self.expect(
            Method::PUT,
            &format!("/api/v0/asks/{offer}/"),
            Some(&body),
            false,
        )?;
        answer["new_contract"]
            .as_u64()
            .ok_or_else(|| cloud("Vast.ai did not create the instance"))
    }

    fn list_instances(&self) -> Result<Vec<Instance>> {
        let mut out = Vec::new();
        let mut token: Option<String> = None;
        for _ in 0..MAX_PAGES {
            let path = match &token {
                Some(token) => format!("/api/v1/instances/?after_token={token}"),
                None => "/api/v1/instances/".to_string(),
            };
            let answer = self.expect(Method::GET, &path, None, true)?;
            let page = answer["instances"]
                .as_array()
                .ok_or_else(|| cloud("Vast.ai sent no instance list"))?;
            out.extend(page.iter().filter_map(parse_instance));
            token = answer["next_token"]
                .as_str()
                .filter(|t| {
                    t.chars()
                        .all(|c| c.is_ascii_alphanumeric() || "-_=".contains(c))
                })
                .filter(|t| !t.is_empty())
                .map(str::to_string);
            if token.is_none() {
                return Ok(out);
            }
        }
        Err(cloud("the instance list of Vast.ai does not end"))
    }

    fn destroy_instance(&self, id: u64) -> Result<()> {
        self.send(
            Method::DELETE,
            &format!("/api/v0/instances/{id}/"),
            None,
            true,
        )?;
        Ok(())
    }

    fn credit(&self) -> Result<f64> {
        self.expect(Method::GET, "/api/v0/users/current/", None, true)?["credit"]
            .as_f64()
            .ok_or_else(|| cloud("Vast.ai did not tell the credit"))
    }
}

#[cfg(test)]
mod tests;
