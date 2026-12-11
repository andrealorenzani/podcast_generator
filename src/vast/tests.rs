// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

use std::time::Duration;

use super::*;
use crate::testkit::FakeVastServer;

fn client(server: &FakeVastServer, key: &str) -> VastClient {
    VastClient::new(&server.url, Secret::new(key), Duration::from_millis(1)).unwrap()
}

fn filter() -> OfferFilter {
    OfferFilter {
        min_gpu_ram_gb: 24,
        max_price_per_hour: 0.6,
        disk_gb: 60,
        gpu_name: None,
    }
}

fn spec() -> CreateSpec {
    CreateSpec {
        public_key: String::new(),
        max_seconds: 3600,
        wait_seconds: 3600,
        image: "image".into(),
        disk_gb: 60,
        onstart: "echo".into(),
        label: "voice-podcast-x".into(),
    }
}

// covers: REQ-011, REQ-027, REQ-084
#[test]
fn offers_over_the_price_or_too_small_are_not_listed() {
    let server = FakeVastServer::start();
    let offers = client(&server, "good-key")
        .search_offers(&filter())
        .unwrap();
    // 0.9 USD is over the price limit, the 12 GB card is too small, one is unverified.
    let ids: Vec<u64> = offers.iter().map(|o| o.id).collect();
    assert_eq!(ids, vec![11, 10]);
    let query = server.last_body("/api/v0/bundles/");
    assert_eq!(query["datacenter"]["eq"], true);
    assert_eq!(query["verified"]["eq"], true);
    assert_eq!(query["dph_total"]["lte"], 0.6);
}

// covers: REQ-091, REQ-095
#[test]
fn offers_carry_everything_the_owner_compares() {
    let server = FakeVastServer::start();
    let client = client(&server, "good-key");
    let offer = client.search_offers(&filter()).unwrap().remove(0);
    assert_eq!(offer.gpu_name, "RTX 3090");
    assert!((offer.gpu_ram_gb - 24_564.0 / 1024.0).abs() < 1e-9);
    assert_eq!((offer.cpu_ram_gb, offer.disk_gb), (64.0, 500.0));
    assert_eq!((offer.reliability, offer.location.as_str()), (0.995, "IT"));
    assert_eq!(
        (offer.storage_per_gb_month, offer.download_per_gb),
        (0.15, 0.002)
    );
    // The GPU model can be chosen.
    let only = OfferFilter {
        gpu_name: Some("RTX 4090".into()),
        ..filter()
    };
    assert!(client.search_offers(&only).unwrap().is_empty());
    assert_eq!(
        server.last_body("/api/v0/bundles/")["gpu_name"]["eq"],
        "RTX 4090"
    );
    assert!(valid_gpu_name("A100 SXM4"));
    assert!(!valid_gpu_name("x\"; drop") && !valid_gpu_name(""));
}

// covers: REQ-094
#[test]
fn what_vast_billed_is_read_page_by_page() {
    let server = FakeVastServer::start();
    let client = client(&server, "good-key");
    server.add_charge(7, 0.25);
    server.add_charge(8, 1.5);
    server.add_charge(7, 0.10);
    let charges = client.charges(1_800_000_000).unwrap();
    assert_eq!(charges.len(), 3);
    assert_eq!((charges[1].instance, charges[1].usd), (8, 1.5));
    // The fake server sends one charge per page.
    assert_eq!(server.requests(CHARGES_PATH), 3);
}

// covers: REQ-012, REQ-014
#[test]
fn create_list_and_destroy() {
    let server = FakeVastServer::start();
    let client = client(&server, "good-key");
    let first = client.create_instance(10, &spec()).unwrap();
    let second = client.create_instance(11, &spec()).unwrap();
    // The fake server sends one instance per page.
    let listed = client.list_instances().unwrap();
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[0].label, "voice-podcast-x");
    assert_eq!(listed[0].ssh_port, Some(2222));
    assert_eq!(listed[0].started, Some(1_800_000_000));
    client.destroy_instance(first).unwrap();
    client.destroy_instance(second).unwrap();
    client.destroy_instance(second).unwrap();
    assert!(client.list_instances().unwrap().is_empty());
}

// covers: REQ-012
#[test]
fn destroy_is_retried_but_create_is_sent_once() {
    let server = FakeVastServer::start();
    let client = client(&server, "good-key");
    let id = client.create_instance(10, &spec()).unwrap();
    server.fail_next(2, 500);
    client.destroy_instance(id).unwrap();
    server.fail_next(1, 429);
    client.list_instances().unwrap();
    server.fail_next(1, 500);
    let before = server.requests("/api/v0/asks/");
    assert!(client.create_instance(10, &spec()).is_err());
    assert_eq!(server.requests("/api/v0/asks/"), before + 1);
    server.fail_next(3, 503);
    assert!(
        client
            .list_instances()
            .unwrap_err()
            .to_string()
            .contains("503")
    );
    server.fail_next(1, 400);
    assert!(client.credit().is_err());
}

// covers: REQ-002, REQ-016
#[test]
fn a_refused_key_is_reported_without_showing_it() {
    let server = FakeVastServer::start();
    assert_eq!(client(&server, "good-key").credit().unwrap(), 12.5);
    let wrong = client(&server, "wrong-key-987");
    let error = wrong.create_instance(10, &spec()).unwrap_err().to_string();
    assert!(error.contains("refused the API key") && !error.contains("987"));
    assert!(server.instances().is_empty());
    // An error body that echoes the key is filtered.
    server.fail_next(1, 400);
    let echo = client(&server, "good-key")
        .credit()
        .unwrap_err()
        .to_string();
    assert!(!echo.contains("good-key"), "{echo}");
}

#[test]
fn only_https_or_this_machine() {
    for bad in [
        "http://console.vast.ai",
        "ftp://x",
        "http://127.0.0.1.evil.org",
    ] {
        assert!(VastClient::new(bad, Secret::new("k"), Duration::ZERO).is_err());
    }
    let closed = VastClient::new("http://127.0.0.1:1", Secret::new("k"), Duration::ZERO).unwrap();
    assert!(
        closed
            .credit()
            .unwrap_err()
            .to_string()
            .contains("cannot reach")
    );
}
