// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The GPU providers: Vast.ai (built in 0.1.0), GPU.ai, Packet.ai and RunPod.
//!
//! Every provider is reached through the same trait, [`crate::vast::CloudApi`]: the
//! adapters of the three newer ones are in the submodules and translate to it. What
//! differs between providers (how a machine is ended when this laptop is off, how its
//! cost is read, how the owner reaches it) is a table of [`Capabilities`]; from it comes
//! the warning the owner must confirm before each rental ([`ProviderKind::risks`]).
//!
//! Provider facts here come from the public documentation, not from the live services:
//! nothing was rented to write them (REQ-115).

pub mod gpuai;
pub mod http;
pub mod packetai;
pub mod runpod;

use serde::{Deserialize, Serialize};

/// The four providers.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum ProviderKind {
    #[default]
    Vast,
    GpuAi,
    PacketAi,
    RunPod,
}

/// How a rented machine is ended when this laptop is off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deadline {
    /// A timer on the machine with the instance's own key (Vast.ai).
    InstanceKey,
    /// One deadline fixed at creation by the provider. `shared`: the same deadline
    /// serves the run-time limit and the download window (GPU.ai).
    Server { shared: bool },
    /// The script on the machine exits and the exit removes the machine (RunPod).
    ScriptExit,
    /// Nothing: only this laptop ends the machine (Packet.ai).
    Nothing,
}

/// How the owner reaches the machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// A key made for this rental only.
    OneOff,
    /// The key the owner registered once with the provider.
    Standing,
}

#[derive(Debug, Clone, Copy)]
pub struct Capabilities {
    pub deadline: Deadline,
    /// The provider documents a way to read what was billed.
    pub billing: bool,
    /// Its end-of-job behaviour was checked against the live service.
    pub verified_live: bool,
    pub access: Access,
}

impl ProviderKind {
    pub const ALL: [ProviderKind; 4] = [
        ProviderKind::Vast,
        ProviderKind::GpuAi,
        ProviderKind::PacketAi,
        ProviderKind::RunPod,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ProviderKind::Vast => "Vast.ai",
            ProviderKind::GpuAi => "GPU.ai",
            ProviderKind::PacketAi => "Packet.ai",
            ProviderKind::RunPod => "RunPod",
        }
    }

    /// Used in saved files and as the name of the key.
    pub fn code(self) -> &'static str {
        match self {
            ProviderKind::Vast => "vast",
            ProviderKind::GpuAi => "gpuai",
            ProviderKind::PacketAi => "packetai",
            ProviderKind::RunPod => "runpod",
        }
    }

    pub fn from_code(code: &str) -> Option<ProviderKind> {
        Self::ALL.into_iter().find(|k| k.code() == code)
    }

    /// What is not known about the provider, shown under its key in Settings.
    pub fn note(self) -> Option<&'static str> {
        match self {
            ProviderKind::Vast => None,
            ProviderKind::GpuAi => Some(
                "Not yet checked on the live service. One deadline ends the machine; a key made for each rental is put on your account and removed.",
            ),
            ProviderKind::PacketAi => Some(
                "Not yet checked on the live service. No timer and no bill reading: the machine bills until it is destroyed. Register your SSH key once in the Packet.ai console.",
            ),
            ProviderKind::RunPod => Some(
                "Not yet checked on the live service: how the machine ends and the SSH access are as documented, not as tried.",
            ),
        }
    }

    pub fn capabilities(self) -> Capabilities {
        match self {
            ProviderKind::Vast => Capabilities {
                deadline: Deadline::InstanceKey,
                billing: true,
                verified_live: true,
                access: Access::OneOff,
            },
            ProviderKind::GpuAi => Capabilities {
                deadline: Deadline::Server { shared: true },
                billing: true,
                verified_live: false,
                access: Access::OneOff,
            },
            ProviderKind::PacketAi => Capabilities {
                deadline: Deadline::Nothing,
                billing: false,
                verified_live: false,
                access: Access::Standing,
            },
            ProviderKind::RunPod => Capabilities {
                deadline: Deadline::ScriptExit,
                billing: true,
                verified_live: false,
                access: Access::OneOff,
            },
        }
    }

    /// Whether a rental on this provider needs the owner's confirmation of a risk each
    /// time: no timer of its own, one deadline for two purposes, or not yet checked live.
    /// Vast.ai keeps the behaviour of 0.3.0 (no extra confirmation).
    pub fn needs_risk_confirmation(self) -> bool {
        if self == ProviderKind::Vast {
            return false;
        }
        let c = self.capabilities();
        matches!(
            c.deadline,
            Deadline::Nothing | Deadline::Server { shared: true }
        ) || !c.verified_live
    }

    /// The warnings of a rental, in the owner's words. `deadline_hours` is the deadline
    /// of a shared server deadline and `worst_case` the price of all of it.
    pub fn risks(
        self,
        deadline_hours: Option<u64>,
        worst_case: f64,
        window_hours: f64,
    ) -> Vec<String> {
        match self {
            ProviderKind::Vast => Vec::new(),
            ProviderKind::GpuAi => vec![format!(
                "GPU.ai ends a machine at one deadline fixed when it is rented: {} hours here (the maximum run \
                 time plus the {window_hours} hours of waiting for the download, rounded up to whole hours). A job \
                 that fails or does not finish keeps billing until that deadline if this laptop is off, at most \
                 {worst_case:.2} USD. A finished machine waits at least the waiting time, never less. The access \
                 key for this rental is put on your GPU.ai account and removed when the machine is destroyed. \
                 This has not been checked on the live service.",
                deadline_hours.unwrap_or_default()
            )],
            ProviderKind::PacketAi => vec![
                "Packet.ai has no timer that destroys a machine and no way to read what was billed. If this laptop \
                 is off or the app is closed, the machine bills until you destroy it yourself, and no upper bound \
                 is known: the amount shown is only an estimate. The access to the machine is the SSH key you \
                 registered once with Packet.ai, not a key made for this rental. This has not been checked on the \
                 live service."
                    .to_string(),
            ],
            ProviderKind::RunPod => vec![
                "RunPod removes a machine when the program on it ends; that, and the SSH access with a key made \
                 for this rental, have not been checked on the live service. If it does not work as documented, a \
                 machine may keep billing until you destroy it; the list of rented machines at start-up shows it."
                    .to_string(),
            ],
        }
    }
}

#[cfg(test)]
mod tests;
