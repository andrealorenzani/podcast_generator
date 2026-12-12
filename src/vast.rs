// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The part of the Vast.ai REST API the app uses.
//!
//! Not yet confirmed against the live service: the units of the offer fields (assumed
//! MB for memory, GB for disk, USD per GB and month for storage, USD per GB for the
//! download) and the billing address [`CHARGES_PATH`] with the shape of its answer.
//! Everything is converted here, once.

use std::time::Duration;

use reqwest::Method;
use reqwest::blocking::Client as Http;
use serde::Serialize;
use serde_json::{Value, json};

use crate::error::{Error, Result};
use crate::providers::ProviderKind;
use crate::providers::http::{MAX_RETRY_AFTER, rate_limited, retry_after};
use crate::secrets::Secret;

pub const BASE_URL: &str = "https://console.vast.ai";
const ATTEMPTS: u32 = 3;
/// The lists are paged; this bounds the loops.
const MAX_PAGES: usize = 40;
/// What Vast.ai has billed, per instance (to be confirmed against the live service).
pub const CHARGES_PATH: &str = "/api/v0/charges/";
const MB_PER_GB: f64 = 1024.0;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Offer {
    /// Which provider offers it. The id is only meaningful for that provider.
    pub provider: ProviderKind,
    pub id: u64,
    pub gpu_name: String,
    pub gpu_ram_gb: f64,
    /// System memory of the machine.
    pub cpu_ram_gb: f64,
    /// Disk the host can give.
    pub disk_gb: f64,
    /// From 0 to 1, as measured by Vast.ai.
    pub reliability: f64,
    pub location: String,
    pub price_per_hour: f64,
    /// USD per GB of disk per month.
    pub storage_per_gb_month: f64,
    /// USD per GB downloaded by the machine.
    pub download_per_gb: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Instance {
    pub id: u64,
    pub label: String,
    pub status: String,
    pub ssh_host: Option<String>,
    pub ssh_port: Option<u16>,
    pub price_per_hour: f64,
    /// When it was rented, in seconds since the Unix epoch.
    pub started: Option<u64>,
}

/// An amount billed by Vast.ai for an instance.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Charge {
    pub instance: u64,
    pub usd: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OfferFilter {
    pub min_gpu_ram_gb: u32,
    pub max_price_per_hour: f64,
    pub disk_gb: u32,
    /// Only this GPU model, e.g. `RTX 3090`.
    pub gpu_name: Option<String>,
}

#[derive(Debug, Clone)]
pub struct CreateSpec {
    pub image: String,
    pub disk_gb: u32,
    pub onstart: String,
    pub label: String,
    /// The one-off public key that gives access to the machine.
    pub public_key: String,
    /// The run-time limit, and how long a finished machine waits for the download, in
    /// seconds. Providers with their own deadline are given these.
    pub max_seconds: u64,
    pub wait_seconds: u64,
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
    /// What was billed for instances since a time (seconds since the Unix epoch).
    fn charges(&self, since: u64) -> Result<Vec<Charge>>;
    /// Prepaid credit in US dollars.
    fn credit(&self) -> Result<f64>;
    /// The private key file the owner registered once with the provider, for providers
    /// that do not accept a key made for one rental.
    fn standing_key(&self) -> Option<std::path::PathBuf> {
        None
    }
    /// Removes what the provider keeps on the account for the rental of this label
    /// (GPU.ai: the one-off public key). Nothing to do for most providers.
    fn forget(&self, _label: &str) -> Result<()> {
        Ok(())
    }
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
        let mut asked = Duration::ZERO;
        for attempt in 0..attempts {
            if attempt > 0 {
                std::thread::sleep((self.backoff * attempt).max(asked));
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
                429 => {
                    let seconds = retry_after(&response);
                    if seconds > MAX_RETRY_AFTER {
                        return Err(rate_limited("Vast.ai", seconds));
                    }
                    asked = Duration::from_secs(seconds);
                    last = rate_limited("Vast.ai", seconds);
                }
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
                    if status < 500 {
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
    let number = |name: &str| value[name].as_f64().filter(|n| n.is_finite() && *n >= 0.0);
    Some(Offer {
        provider: ProviderKind::Vast,
        id: value["id"].as_u64()?,
        gpu_name: value["gpu_name"].as_str().unwrap_or("GPU").to_string(),
        gpu_ram_gb: number("gpu_ram")? / MB_PER_GB,
        cpu_ram_gb: number("cpu_ram").unwrap_or(0.0) / MB_PER_GB,
        disk_gb: number("disk_space").unwrap_or(0.0),
        reliability: number("reliability2")
            .or_else(|| number("reliability"))
            .unwrap_or(0.0),
        location: value["geolocation"].as_str().unwrap_or("").to_string(),
        price_per_hour: number("dph_total").filter(|p| *p > 0.0)?,
        storage_per_gb_month: number("storage_cost").unwrap_or(0.0),
        download_per_gb: number("inet_down_cost").unwrap_or(0.0),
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
        started: value["start_date"]
            .as_f64()
            .filter(|t| t.is_finite() && *t > 0.0)
            .map(|t| t as u64),
    })
}

/// The instance is given as `instance_id`, or as a `source` like `instance-123`.
fn parse_charge(value: &Value) -> Option<Charge> {
    let instance = value["instance_id"].as_u64().or_else(|| {
        value["source"]
            .as_str()
            .and_then(|s| s.strip_prefix("instance-"))
            .and_then(|s| s.parse().ok())
    })?;
    Some(Charge {
        instance,
        usd: value["amount"]
            .as_f64()
            .filter(|a| a.is_finite() && *a >= 0.0)?,
    })
}

/// The token of the next page, if it is safe to put in an address.
fn next_token(answer: &Value) -> Option<String> {
    answer["next_token"]
        .as_str()
        .filter(|t| {
            !t.is_empty()
                && t.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_=".contains(c))
        })
        .map(str::to_string)
}

/// GPU names are short words such as `RTX 4090` or `A100 SXM4`.
pub fn valid_gpu_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 40
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || " _-".contains(c))
}

impl CloudApi for VastClient {
    fn search_offers(&self, filter: &OfferFilter) -> Result<Vec<Offer>> {
        // A "24 GB" card reports slightly less than 24 GiB.
        let min_ram_mb = filter.min_gpu_ram_gb * 1000;
        let mut query = json!({
            "verified": {"eq": true},
            "datacenter": {"eq": true},
            "rentable": {"eq": true},
            "num_gpus": {"eq": 1},
            "gpu_ram": {"gte": min_ram_mb},
            "disk_space": {"gte": filter.disk_gb},
            "dph_total": {"lte": filter.max_price_per_hour},
            "order": [["dph_total", "asc"]],
            "type": "on-demand",
            "limit": 40,
        });
        if let Some(name) = &filter.gpu_name {
            query["gpu_name"] = json!({"eq": name});
        }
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
                    && o.gpu_ram_gb * MB_PER_GB >= f64::from(min_ram_mb)
                    && filter
                        .gpu_name
                        .as_ref()
                        .is_none_or(|n| o.gpu_name.eq_ignore_ascii_case(n))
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
            token = next_token(&answer);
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

    fn charges(&self, since: u64) -> Result<Vec<Charge>> {
        let first = format!("{CHARGES_PATH}?charge_type=instance&start_date={since}&limit=100");
        let mut path = first.clone();
        let mut out = Vec::new();
        for _ in 0..MAX_PAGES {
            let answer = self.expect(Method::GET, &path, None, true)?;
            let page = answer["results"]
                .as_array()
                .ok_or_else(|| cloud("Vast.ai sent no list of charges"))?;
            out.extend(page.iter().filter_map(parse_charge));
            match next_token(&answer) {
                Some(token) => path = format!("{first}&next_token={token}"),
                None => return Ok(out),
            }
        }
        Err(cloud("the list of charges of Vast.ai does not end"))
    }

    fn credit(&self) -> Result<f64> {
        self.expect(Method::GET, "/api/v0/users/current/", None, true)?["credit"]
            .as_f64()
            .ok_or_else(|| cloud("Vast.ai did not tell the credit"))
    }
}

#[cfg(test)]
mod tests;
