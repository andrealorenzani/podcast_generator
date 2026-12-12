// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The adapters against fake servers on this machine (REQ-115): nothing is rented, no
//! provider is reached and no money is spent.

use std::time::Duration;

use uuid::Uuid;

use super::gpuai::{self, GpuAiClient};
use super::packetai::PacketAiClient;
use super::runpod::RunPodClient;
use super::{Access, Deadline, ProviderKind};
use crate::cost::{Ledger, Limits, Needs, Purpose, Quote, QuoteBook, QuoteRequest, RentalInput};
use crate::error::Error;
use crate::jobs::Monitor;
use crate::rental::{Rental, Task, Timing, destroy_and_confirm, onstart};
use crate::secrets::Secret;
use crate::settings::ModelSize;
use crate::testkit::servers::{self, FakeServer, SharedShop};
use crate::testkit::{FakeShells, FakeSystem, TestMonitor};
use crate::vast::{CloudApi, CreateSpec, OfferFilter};

fn key() -> Secret {
    Secret::new("good-key")
}

fn filter() -> OfferFilter {
    OfferFilter {
        min_gpu_ram_gb: 20,
        max_price_per_hour: 2.0,
        disk_gb: 40,
        gpu_name: None,
    }
}

fn spec(label: &str) -> CreateSpec {
    CreateSpec {
        image: crate::rental::IMAGE.into(),
        disk_gb: 80,
        onstart: "echo hello".into(),
        label: label.into(),
        public_key: "ssh-ed25519 AAAAC3Nza+/x= voice-podcast".into(),
        max_seconds: 6 * 3600,
        wait_seconds: 3 * 3600 + 1,
    }
}

fn timing() -> Timing {
    Timing {
        poll: Duration::ZERO,
        destroy_attempts: 3,
    }
}

fn gpu_ai() -> (FakeServer, SharedShop, GpuAiClient) {
    let (server, shop) = servers::gpuai();
    let client = GpuAiClient::new(&server.url, key(), Duration::ZERO).unwrap();
    (server, shop, client)
}

fn run_pod() -> (FakeServer, SharedShop, RunPodClient) {
    let (server, shop) = servers::runpod();
    let client = RunPodClient::new(&server.url, key(), Duration::ZERO).unwrap();
    (server, shop, client)
}

fn packet_ai(key_file: std::path::PathBuf) -> (FakeServer, SharedShop, PacketAiClient) {
    let (server, shop) = servers::packetai();
    let client = PacketAiClient::new(&server.url, key(), Duration::ZERO, key_file).unwrap();
    (server, shop, client)
}

fn quote_for(offer: crate::vast::Offer, limits: Limits) -> Quote {
    let needs = Needs {
        gpu_ram_gb: 12,
        min_gpu_ram_gb: 12,
        disk_gb: 40,
        min_disk_gb: 30,
    };
    QuoteBook::default()
        .issue(
            QuoteRequest {
                purpose: Purpose::Render {
                    episode: Uuid::new_v4(),
                },
                offer,
                rental: RentalInput::default().resolve(needs, &limits).unwrap(),
                estimated_hours: 1.0,
                model_gb: 6.0,
                limits,
                model_size: ModelSize::Large,
                training: None,
                notices: vec![],
            },
            0,
        )
        .unwrap()
}

/// Runs a whole rental (rent, wait, work, destroy) with `api`, on the fake machines.
fn rented_run(api: &dyn CloudApi, offer: crate::vast::Offer) -> (Uuid, TestMonitor) {
    let tmp = tempfile::tempdir().unwrap();
    let ledger = Ledger::new(tmp.path().join("ledger.json"));
    let shells = FakeShells::new(&tmp.path().join("remote"));
    let system = FakeSystem::default();
    let monitor = TestMonitor::default();
    let job = Uuid::new_v4();
    let limits = Limits {
        max_price_per_hour: 2.0,
        spending_limit: 30.0,
        ..Limits::default()
    };
    let quote = quote_for(offer, limits);
    Rental {
        api,
        shells: &shells,
        ledger: &ledger,
        system: &system,
        timing: timing(),
    }
    .run(
        &quote,
        job,
        &tmp.path().join("job"),
        Task::Render {
            episode: Uuid::new_v4(),
            title: "Show".into(),
        },
        &monitor,
        |_| Ok(()),
    )
    .unwrap();
    (job, monitor)
}

// covers: REQ-108
#[test]
fn every_provider_is_named_coded_and_found_again() {
    for kind in ProviderKind::ALL {
        assert_eq!(ProviderKind::from_code(kind.code()), Some(kind));
        assert!(!kind.name().is_empty());
    }
    assert!(ProviderKind::from_code("nope").is_none());
    assert_eq!(
        serde_json::to_string(&ProviderKind::GpuAi).unwrap(),
        "\"gpuai\""
    );
    assert_eq!(ProviderKind::default(), ProviderKind::Vast);
}

// covers: REQ-112, REQ-111
#[test]
fn the_capability_table_says_how_each_machine_ends() {
    use Deadline::*;
    let table: Vec<_> = ProviderKind::ALL
        .into_iter()
        .map(|k| {
            let c = k.capabilities();
            (k, c.deadline, c.billing, c.access)
        })
        .collect();
    assert_eq!(
        table,
        vec![
            (ProviderKind::Vast, InstanceKey, true, Access::OneOff),
            (
                ProviderKind::GpuAi,
                Server { shared: true },
                true,
                Access::OneOff
            ),
            (ProviderKind::PacketAi, Nothing, false, Access::Standing),
            (ProviderKind::RunPod, ScriptExit, true, Access::OneOff),
        ]
    );
    // Vast.ai keeps its 0.3.0 behaviour: no extra confirmation; the others need one.
    assert!(!ProviderKind::Vast.needs_risk_confirmation());
    assert!(ProviderKind::Vast.risks(None, 1.0, 3.0).is_empty());
    for kind in [
        ProviderKind::GpuAi,
        ProviderKind::PacketAi,
        ProviderKind::RunPod,
    ] {
        assert!(kind.needs_risk_confirmation(), "{kind:?}");
        assert!(!kind.risks(Some(9), 4.5, 3.0).is_empty());
        assert!(kind.note().is_some());
    }
}

// covers: REQ-011, REQ-013
#[test]
fn gpuai_deadline_is_run_limit_plus_window_rounded_up() {
    assert_eq!(gpuai::deadline_hours(6 * 3600, 3 * 3600), 9);
    assert_eq!(gpuai::deadline_hours(6 * 3600, 3 * 3600 + 1), 10);
    assert_eq!(gpuai::deadline_hours(1, 1), 1);
    assert_eq!(
        gpuai::deadline_hours(u64::MAX / 4, 0),
        gpuai::MAX_DEADLINE_HOURS
    );
    let (server, _shop, client) = gpu_ai();
    let offer = client.search_offers(&filter()).unwrap().remove(0);
    client
        .create_instance(offer.id, &spec("voice-podcast-aaa"))
        .unwrap();
    let body = server.last("POST", "/instances").unwrap().body;
    assert_eq!(body["auto_terminate_hours"], 10);
}

// covers: REQ-109
#[test]
fn gpuai_offers_show_price_gpu_memory_and_region_of_available_machines() {
    let (_server, _shop, client) = gpu_ai();
    let offers = client.search_offers(&filter()).unwrap();
    // The unavailable one, the small card, the dear one and the 8-GPU one are not shown.
    let names: Vec<(&str, &str, f64)> = offers
        .iter()
        .map(|o| (o.gpu_name.as_str(), o.location.as_str(), o.price_per_hour))
        .collect();
    assert_eq!(names, vec![("RTX 4090", "eu-1", 0.5)]);
    assert_eq!(offers[0].gpu_ram_gb, 24.0);
    assert_eq!(offers[0].provider, ProviderKind::GpuAi);
    let named = client
        .search_offers(&OfferFilter {
            gpu_name: Some("h100".into()),
            max_price_per_hour: 5.0,
            ..filter()
        })
        .unwrap();
    assert_eq!(named.len(), 1);
}

// covers: REQ-010
#[test]
fn gpuai_create_sends_max_price_and_offering() {
    let (server, _shop, client) = gpu_ai();
    let offer = client.search_offers(&filter()).unwrap().remove(0);
    let id = client
        .create_instance(offer.id, &spec("voice-podcast-bbb"))
        .unwrap();
    let body = server.last("POST", "/instances").unwrap();
    assert_eq!(body.body["offering_id"], "off-1");
    assert_eq!(body.body["max_price_per_hour"], 0.5);
    assert_eq!(body.body["tier"], "on_demand");
    assert_eq!(body.body["name"], "voice-podcast-bbb");
    assert_eq!(body.header("idempotency-key"), Some("voice-podcast-bbb"));
    assert_eq!(client.list_instances().unwrap()[0].id, id);
    // An offer that is gone is refused before anything is created.
    let before = server.count("POST", "/instances");
    let error = client
        .create_instance(42, &spec("voice-podcast-ccc"))
        .unwrap_err();
    assert!(error.to_string().contains("gone"), "{error}");
    assert_eq!(server.count("POST", "/instances"), before);
}

// covers: REQ-011, REQ-106
#[test]
fn gpuai_reserve_is_price_times_whole_hours() {
    let (_server, _shop, client) = gpu_ai();
    let offer = client.search_offers(&filter()).unwrap().remove(0);
    let quote = quote_for(offer.clone(), Limits::default());
    // Default 6 h run time + 3 h window = 9 whole hours.
    assert_eq!(quote.deadline_hours, Some(9));
    let expected = crate::cost::estimate_total(&offer, 9.0, quote.disk_gb, 6.0);
    assert!(
        (quote.worst_case_cost - expected).abs() < 1e-9,
        "{}",
        quote.worst_case_cost
    );
    // A 6.5 h limit and a 3 h window round up to 10 whole hours.
    let limits = Limits {
        max_hours: 6.5,
        ..Limits::default()
    };
    let rounded = quote_for(offer.clone(), limits);
    assert_eq!(rounded.deadline_hours, Some(10));
    let expected = crate::cost::estimate_total(&offer, 10.0, rounded.disk_gb, 6.0);
    assert!((rounded.worst_case_cost - expected).abs() < 1e-9);
    // Other providers reserve the plain sum, with no deadline of the server.
    let vast = quote_for(crate::testkit::offer(1, 0.5), Limits::default());
    assert_eq!(vast.deadline_hours, None);
    assert!(!vast.needs_risk_confirmation && vast.risks.is_empty());
}

// covers: REQ-105, REQ-114
#[test]
fn gpuai_key_registered_then_removed_after_destroy() {
    let (server, shop, client) = gpu_ai();
    let offer = client.search_offers(&filter()).unwrap().remove(0);
    let id = client
        .create_instance(offer.id, &spec("voice-podcast-ddd"))
        .unwrap();
    {
        let shop = shop.lock().unwrap();
        assert_eq!(shop.keys.len(), 1);
        assert_eq!(shop.keys[0].1, "voice-podcast-ddd");
    }
    let created = server.last("POST", "/instances").unwrap().body;
    assert_eq!(created["ssh_key_ids"][0], "key-1");
    // Only the public key was sent; the provider key is only in the header.
    for request in server.requests() {
        assert!(!request.body.to_string().contains("good-key"));
        assert!(!request.path.contains("good-key"));
    }
    let sent = server.last("POST", "/ssh-keys").unwrap().body;
    assert!(
        sent["public_key"]
            .as_str()
            .unwrap()
            .starts_with("ssh-ed25519")
    );
    client.destroy_instance(id).unwrap();
    assert!(shop.lock().unwrap().keys.is_empty());
    // Destroying again is not an error.
    client.destroy_instance(id).unwrap();
    // A create that fails leaves no key on the account.
    shop.lock().unwrap().fail_create = Some(400);
    client
        .create_instance(offer.id, &spec("voice-podcast-eee"))
        .unwrap_err();
    assert!(shop.lock().unwrap().keys.is_empty());
    // A key left by a machine that no longer exists is removed by name.
    shop.lock()
        .unwrap()
        .keys
        .push(("key-9".into(), "voice-podcast-fff".into()));
    client.forget("voice-podcast-fff").unwrap();
    client.forget("somebody-else").unwrap();
    assert!(shop.lock().unwrap().keys.is_empty());
}

// covers: REQ-112
#[test]
fn gpuai_quote_warns_of_billing_to_deadline() {
    let (_server, _shop, client) = gpu_ai();
    let offer = client.search_offers(&filter()).unwrap().remove(0);
    let quote = quote_for(offer, Limits::default());
    assert!(quote.needs_risk_confirmation);
    let text = quote.risks.join(" ");
    for needle in [
        "9 hours",
        "keeps billing until that deadline",
        "account",
        "live service",
    ] {
        assert!(text.contains(needle), "{needle}: {text}");
    }
}

// covers: REQ-111
#[test]
fn gpuai_destroy_confirmed_gone() {
    let (server, shop, client) = gpu_ai();
    let offer = client.search_offers(&filter()).unwrap().remove(0);
    let id = client
        .create_instance(offer.id, &spec("voice-podcast-ggg"))
        .unwrap();
    destroy_and_confirm(&client, id, timing()).unwrap();
    assert!(client.list_instances().unwrap().is_empty());
    assert_eq!(server.count("DELETE", "/instances/inst-2"), 1);
    assert_eq!(shop.lock().unwrap().machines[0].2, "terminated");
}

// covers: REQ-094
#[test]
fn gpuai_usage_read_with_unit_shown() {
    let (server, _shop, client) = gpu_ai();
    let charges = client.charges(1_800_000_000).unwrap();
    // 150 + 100 cents are 1.50 + 1.00 USD (the currency is assumed, see the module).
    let total: f64 = charges.iter().map(|c| c.usd).sum();
    assert!((total - 2.5).abs() < 1e-9);
    assert_eq!(charges[0].instance, super::http::numeric_id("inst-1"));
    let request = server.last("GET", "/usage").unwrap();
    assert!(
        request.path.contains("start=2027-01-15T08:00:00Z"),
        "{}",
        request.path
    );
    assert!(client.credit().is_err());
}

// covers: REQ-010, REQ-111, REQ-114
#[test]
fn gpuai_runs_a_whole_rental_and_leaves_nothing_behind() {
    let (server, shop, client) = gpu_ai();
    let offer = client.search_offers(&filter()).unwrap().remove(0);
    let (_job, monitor) = rented_run(&client, offer);
    assert!(client.list_instances().unwrap().is_empty());
    assert!(shop.lock().unwrap().keys.is_empty());
    assert!(monitor.logs().iter().any(|l| l.contains("confirmed gone")));
    assert!(monitor.logs().iter().any(|l| l.contains("GPU.ai")));
    // The start script waits for the deadline of the server; it holds no key of the owner.
    let script = server.last("POST", "/instances").unwrap().body["cmd"][0]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        script.contains("sshd") && script.contains("sleep 3600") && !script.contains("good-key")
    );
}

// covers: REQ-111, REQ-114
#[test]
fn runpod_create_sends_terminate_on_exit_and_no_key() {
    let (server, _shop, client) = run_pod();
    let offer = client.search_offers(&filter()).unwrap().remove(0);
    client
        .create_instance(offer.id, &spec("voice-podcast-hhh"))
        .unwrap();
    let body = server.last("POST", "/pods").unwrap().body;
    assert_eq!(body["restarts"]["policy"], "NEVER");
    assert_eq!(body["restarts"]["terminateOnExit"], true);
    assert_eq!(body["cloud"], "SECURE");
    assert_eq!(body["ports"][0], "22/tcp");
    assert_eq!(body["gpu"]["id"], "NVIDIA GeForce RTX 4090");
    for request in server.requests() {
        assert!(!request.body.to_string().contains("good-key"));
    }
}

// covers: REQ-105
#[test]
fn runpod_public_key_is_one_off_and_env_only() {
    let (server, _shop, client) = run_pod();
    let offer = client.search_offers(&filter()).unwrap().remove(0);
    client
        .create_instance(offer.id, &spec("voice-podcast-iii"))
        .unwrap();
    let body = server.last("POST", "/pods").unwrap().body;
    assert_eq!(
        body["env"]["PUBLIC_KEY"],
        "ssh-ed25519 AAAAC3Nza+/x= voice-podcast"
    );
    assert_eq!(body["env"].as_object().unwrap().len(), 1);
    // Nothing is written to the account of the owner.
    assert_eq!(
        server
            .requests()
            .iter()
            .filter(|r| r.method != "GET" && r.path != "/pods")
            .count(),
        0
    );
}

// covers: REQ-109
#[test]
fn runpod_offers_show_price_and_datacentres() {
    let (_server, _shop, client) = run_pod();
    let offers = client.search_offers(&filter()).unwrap();
    // The community-cloud one and the unavailable one are not offered.
    assert_eq!(offers.len(), 1);
    assert_eq!(offers[0].gpu_name, "RTX 4090");
    assert_eq!(offers[0].price_per_hour, 0.69);
    assert_eq!(offers[0].location, "EU-RO-1, US-GA-1");
    assert_eq!(offers[0].provider, ProviderKind::RunPod);
}

// covers: REQ-110
#[test]
fn runpod_billing_read_in_usd_per_bucket() {
    let (server, _shop, client) = run_pod();
    let charges = client.charges(0).unwrap();
    let total: f64 = charges.iter().map(|c| c.usd).sum();
    assert!((total - 1.0).abs() < 1e-9);
    assert!(
        server
            .last("GET", "/billing/pods")
            .unwrap()
            .path
            .contains("startTime=1970-01-01T00:00:00Z")
    );
    assert!(client.credit().is_err());
}

// covers: REQ-111
#[test]
fn runpod_destroy_confirmed_gone() {
    let (server, shop, client) = run_pod();
    let offer = client.search_offers(&filter()).unwrap().remove(0);
    let id = client
        .create_instance(offer.id, &spec("voice-podcast-jjj"))
        .unwrap();
    let listed = client.list_instances().unwrap();
    assert_eq!(
        (listed[0].status.as_str(), listed[0].ssh_port),
        ("running", Some(22001))
    );
    destroy_and_confirm(&client, id, timing()).unwrap();
    assert!(shop.lock().unwrap().machines.is_empty());
    assert_eq!(server.count("DELETE", "/pods/pod1"), 1);
    client.destroy_instance(id).unwrap();
}

// covers: REQ-013
#[test]
fn runpod_stop_at_is_never_used() {
    let (server, _shop, client) = run_pod();
    let offer = client.search_offers(&filter()).unwrap().remove(0);
    client
        .create_instance(offer.id, &spec("voice-podcast-kkk"))
        .unwrap();
    let body = server.last("POST", "/pods").unwrap().body.to_string();
    assert!(!body.contains("stopAt") && !body.contains("startSsh"));
    assert!(
        !include_str!("runpod.rs")
            .replace("`stopAt`", "")
            .contains("\"stopAt\"")
    );
}

// covers: REQ-104, REQ-013
#[test]
fn runpod_script_exit_ends_window() {
    let script = onstart(ProviderKind::RunPod, "ssh-ed25519 AAAA x", 3600, 7200).unwrap();
    assert!(script.contains("ready + 7200") && script.contains("+ 3600"));
    assert!(script.trim_end().ends_with("exit 0"));
    // No key of the owner and no call to the provider in the script.
    assert!(
        !script.contains("CONTAINER_API_KEY")
            && !script.contains("curl")
            && !script.contains("urllib")
    );
}

// covers: REQ-104
#[test]
fn runpod_error_keeps_container_until_window_end() {
    // The wait loop does not end at an error of the job: only the window ends it.
    let script = onstart(ProviderKind::RunPod, "ssh-ed25519 AAAA x", 100, 200).unwrap();
    let lines: Vec<&str> = script.lines().collect();
    let exit = lines.iter().position(|l| l.trim() == "exit 0").unwrap();
    let wait = lines.iter().position(|l| l.contains("sleep 30")).unwrap();
    assert!(wait < exit);
    assert!(script.contains("[ \"$(date +%s)\" -lt \"$end\" ] || break"));
}

// covers: REQ-111, REQ-114
#[test]
fn runpod_runs_a_whole_rental_and_destroys_the_pod() {
    let (_server, shop, client) = run_pod();
    let offer = client.search_offers(&filter()).unwrap().remove(0);
    let (_job, monitor) = rented_run(&client, offer);
    assert!(shop.lock().unwrap().machines.is_empty());
    assert!(monitor.logs().iter().any(|l| l.contains("RunPod")));
}

// covers: REQ-112
#[test]
fn packetai_rental_needs_confirmation_each_time() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("id_ed25519");
    std::fs::write(&file, "key").unwrap();
    let (_server, _shop, client) = packet_ai(file);
    let offer = client.search_offers(&filter()).unwrap().remove(0);
    let quote = quote_for(offer, Limits::default());
    assert!(quote.needs_risk_confirmation);
    assert_eq!(quote.deadline_hours, None);
}

// covers: REQ-112
#[test]
fn packetai_quote_says_no_upper_bound() {
    let tmp = tempfile::tempdir().unwrap();
    let (_server, _shop, client) = packet_ai(tmp.path().join("none"));
    let offer = client.search_offers(&filter()).unwrap().remove(0);
    let text = quote_for(offer, Limits::default()).risks.join(" ");
    for needle in [
        "no timer",
        "no upper bound",
        "estimate",
        "SSH key you registered",
    ] {
        assert!(text.contains(needle), "{needle}: {text}");
    }
}

// covers: REQ-111
#[test]
fn packetai_destroy_by_laptop_only() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("id_ed25519");
    std::fs::write(&file, "key").unwrap();
    let (server, shop, client) = packet_ai(file);
    // No deadline: the start script is empty and the only end is the call of the laptop.
    assert_eq!(
        onstart(ProviderKind::PacketAi, "ssh-ed25519 AAAA x", 1, 1).unwrap(),
        ""
    );
    let offer = client.search_offers(&filter()).unwrap().remove(0);
    let id = client
        .create_instance(offer.id, &spec("voice-podcast-lll"))
        .unwrap();
    assert_eq!(shop.lock().unwrap().machines.len(), 1);
    let listed = client.list_instances().unwrap();
    assert_eq!(
        (listed[0].ssh_host.as_deref(), listed[0].ssh_port),
        (Some("packet.example"), Some(2222))
    );
    destroy_and_confirm(&client, id, timing()).unwrap();
    assert!(shop.lock().unwrap().machines.is_empty());
    assert_eq!(server.count("DELETE", "/instances/101"), 1);
}

// covers: REQ-114
#[test]
fn packetai_no_key_written_to_account() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("id_ed25519");
    std::fs::write(&file, "key").unwrap();
    let (server, _shop, client) = packet_ai(file.clone());
    let offer = client.search_offers(&filter()).unwrap().remove(0);
    client
        .create_instance(offer.id, &spec("voice-podcast-mmm"))
        .unwrap();
    let body = server.last("POST", "/instances").unwrap();
    assert_eq!(
        body.body
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect::<std::collections::BTreeSet<_>>(),
        ["name", "product_id", "region_id"].map(String::from).into()
    );
    assert_eq!(body.header("idempotency-key"), Some("voice-podcast-mmm"));
    // Only reads and the one create and nothing about keys.
    assert!(
        server
            .requests()
            .iter()
            .all(|r| !r.path.contains("ssh") || r.method == "GET")
    );
    assert_eq!(client.standing_key(), Some(file));
    assert!(
        !server
            .requests()
            .iter()
            .any(|r| r.body.to_string().contains("good-key"))
    );
    // Without the owner's key there is nothing to reach the machine with: nothing is rented.
    let tmp2 = tempfile::tempdir().unwrap();
    let (server2, shop2, without) = packet_ai(tmp2.path().join("missing"));
    let offer = without.search_offers(&filter()).unwrap().remove(0);
    let error = without
        .create_instance(offer.id, &spec("voice-podcast-nnn"))
        .unwrap_err();
    assert!(error.to_string().contains("SSH key"), "{error}");
    assert!(shop2.lock().unwrap().machines.is_empty());
    assert_eq!(server2.count("POST", "/instances"), 0);
    assert!(without.standing_key().is_none());
}

// covers: REQ-094
#[test]
fn packetai_cost_is_estimate_only() {
    let tmp = tempfile::tempdir().unwrap();
    let (_server, _shop, client) = packet_ai(tmp.path().join("k"));
    assert!(client.charges(0).unwrap().is_empty());
    assert!(!ProviderKind::PacketAi.capabilities().billing);
    assert!(client.credit().is_err());
    // An offer with no price in the API cannot be quoted, so it is not shown.
    let names: Vec<String> = client
        .search_offers(&OfferFilter {
            max_price_per_hour: 10.0,
            min_gpu_ram_gb: 12,
            ..filter()
        })
        .unwrap()
        .into_iter()
        .map(|o| o.gpu_name)
        .collect();
    assert_eq!(names, vec!["RTX 4090", "B200"]);
}

// covers: REQ-113
#[test]
fn packetai_catch_up_by_name() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("id_ed25519");
    std::fs::write(&file, "key").unwrap();
    let (_server, _shop, client) = packet_ai(file);
    let offer = client.search_offers(&filter()).unwrap().remove(0);
    client
        .create_instance(offer.id, &spec("voice-podcast-ooo"))
        .unwrap();
    // A later start of the app finds the machine again by its name.
    let again = crate::rental::ours(&client).unwrap();
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].label, "voice-podcast-ooo");
}

// covers: REQ-111, REQ-114
#[test]
fn packetai_runs_a_whole_rental_with_the_standing_key() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("id_ed25519");
    std::fs::write(&file, "key").unwrap();
    let (_server, shop, client) = packet_ai(file);
    let offer = client.search_offers(&filter()).unwrap().remove(0);
    let (_job, monitor) = rented_run(&client, offer);
    assert!(shop.lock().unwrap().machines.is_empty());
    assert!(
        monitor
            .logs()
            .iter()
            .any(|l| l.contains("Packet.ai has not given the bill"))
    );
}

// covers: REQ-115
#[test]
fn tests_reach_only_fake_servers_on_this_machine() {
    // A client talks to https, or to this machine only: a test that named a real address
    // could not rent anything or send a key out.
    for base in [
        "http://api.gpu.ai/v1",
        "http://example.com",
        "ftp://127.0.0.1",
    ] {
        assert!(
            GpuAiClient::new(base, key(), Duration::ZERO).is_err(),
            "{base}"
        );
        assert!(
            RunPodClient::new(base, key(), Duration::ZERO).is_err(),
            "{base}"
        );
        assert!(
            PacketAiClient::new(base, key(), Duration::ZERO, "none".into()).is_err(),
            "{base}"
        );
    }
    // Every fake server listens on the loopback address.
    let (a, _) = servers::gpuai();
    let (b, _) = servers::runpod();
    let (c, _) = servers::packetai();
    for url in [&a.url, &b.url, &c.url] {
        assert!(url.starts_with("http://127.0.0.1:"), "{url}");
    }
    // The real addresses are https.
    for real in [
        gpuai::BASE_URL,
        super::runpod::BASE_URL,
        super::packetai::BASE_URL,
    ] {
        assert!(real.starts_with("https://"));
    }
}

// covers: REQ-114
#[test]
fn a_provider_key_is_refused_and_redacted_in_errors() {
    let (_server, _shop, _) = gpu_ai();
    let bad = GpuAiClient::new(&_server.url, Secret::new("bad-key"), Duration::ZERO).unwrap();
    let error = bad.search_offers(&filter()).unwrap_err();
    assert!(matches!(error, Error::Cloud(_)));
    assert!(
        error.to_string().contains("refused the API key") && !error.to_string().contains("bad-key")
    );
    assert!(GpuAiClient::new("http://example.com", key(), Duration::ZERO).is_err());
    let _ = Monitor::is_cancelled(&TestMonitor::default());
}

// covers: REQ-138
#[test]
fn rate_limit_honours_retry_after_capped() {
    // Asked to wait more than the cap: given up at once, with the seconds asked.
    let server = FakeServer::start(|_| servers::throttled(120));
    let client = GpuAiClient::new(&server.url, key(), Duration::ZERO).unwrap();
    let error = client.search_offers(&filter()).unwrap_err();
    assert!(
        matches!(&error, Error::RateLimited { seconds: 120, .. }),
        "{error}"
    );
    assert!(error.to_string().contains("try again in 120 s"), "{error}");
    assert_eq!(server.requests().len(), 1);
    // Asked to wait a little: the call is tried again, and fails after the attempts.
    let server = FakeServer::start(|_| servers::throttled(0));
    let client = GpuAiClient::new(&server.url, key(), Duration::ZERO).unwrap();
    assert!(matches!(
        client.search_offers(&filter()).unwrap_err(),
        Error::RateLimited { seconds: 0, .. }
    ));
    assert_eq!(server.requests().len(), 3);
}

// covers: REQ-093
#[test]
fn offer_error_never_contains_key() {
    let server = FakeServer::start(|r| {
        // A careless server that repeats the key it was given.
        let key = r.header("authorization").unwrap_or_default().to_string();
        servers::Reply {
            status: 400,
            body: serde_json::json!({ "error": key }),
            retry_after: None,
        }
    });
    let client = GpuAiClient::new(&server.url, key(), Duration::ZERO).unwrap();
    let error = client.search_offers(&filter()).unwrap_err().to_string();
    assert!(!error.contains("good-key"), "{error}");
}
