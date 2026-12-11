# GPU providers: design (0.4.0)

Back to the [architecture overview](architecture.md). Requirements: REQ-108 to REQ-116 in [business-cloud.md](business-cloud.md). The comparison of the providers (prices, models, APIs, sources, dates) is kept in a git-ignored file, `docs/provider-comparison.md`, which the project does not publish.

## Design

- One module, `providers`, with a trait `GpuProvider` that every provider implements: list offers, create an instance with a maximum price and its deadline, read one instance, list the instances the app labelled, destroy, confirm that it is gone, read the billed amount, and give the access details of the machine.
- Each provider declares what it can do (capability table):
  - **deadline**: one server-side deadline set at creation (GPU.ai); the container exit of a script that ends the machine (RunPod); the instance key that destroys the machine (Vast.ai); or none (Packet.ai);
  - **cost reading**: a documented billing endpoint, or none.
- The rental screen lists the offers of every provider whose key is set, with the provider's name. The owner confirms the risk before each rental on a provider whose deadline is shared or missing, or whose end-of-machine or access path is not checked live (REQ-112). Vast.ai keeps its 0.3.0 behaviour.
- Keys: one keyring entry per provider; a provider is used only when its key is set; no provider key reaches a rented machine (REQ-114).
- Rental rules are the same for every provider: quote first, spending limit, download window, destroy after verified download, destroy at the end of an unfinished job's run time (where the provider can), destroy on error or cancel, confirm gone, catch-up at start-up.

## Status in 0.4.0

| Provider | Status | Deadline (who ends the machine when the laptop is off) | Confirmation before each rental |
|---|---|---|---|
| Vast.ai | Built (0.1.0 to 0.3.0), behind the trait | instance key, at the window end or the run-time limit | no |
| GPU.ai | Offered (owner's answer Q1) | one server deadline = run-time limit + download window, rounded up to whole hours | yes |
| RunPod | Offered, flagged (owner's answer Q3) | container exit by `terminateOnExit`, when the script ends | yes, until the owner approves the live check |
| Packet.ai | Offered (owner's answer Q2) | none: the laptop only; the machine bills until destroyed | yes |

The worst-case cost is shown in the quote for every provider: price per hour times the deadline the provider gives, or "no upper bound known" for Packet.ai. The reservation in the spending ledger uses the same formula for all providers; for Packet.ai it is not a bound.

## Access to the rented machine

- Vast.ai: one-off public key in the start script (as built).
- RunPod: one-off public key in the pod environment (`PUBLIC_KEY`); no account key is written.
- GPU.ai: the one-off public key is registered on the owner's account for that rental and attached to the instance; it is removed from the account after the destroy is confirmed (or at catch-up). The private key stays on the laptop.
- Packet.ai: the owner's standing account key, set up once by the owner in the Packet.ai console. The app writes nothing to the account, because the documented API has no key field.

## Why the deadline matters

The download window (see [download window](architecture-cloud-storage.md)) needs two ends for one machine: the run-time limit for an unfinished job and the window end for a finished result. A provider with one server-side deadline gives both by one time: GPU.ai's deadline is the run-time limit plus the window, so an unfinished job that is not stopped by the laptop bills up to that time (the owner accepted this), and a finished result always keeps at least the window. A provider with no deadline leaves the machine to the laptop alone. The app shows the difference in the rental screen and in the quote.

## Consequences

- Live checks (create, destroy, deadline, cost reading, access) are not in the test suite; they are a manual procedure approved by the owner (REQ-115). Tests use one fake server per provider.
- The start script template is shared; the deadline arguments differ per provider; RunPod's script keeps its container alive after an error until the window end, so that a crash does not end the machine before the download.
- A new provider is one adapter and one capability row, with its own fake server test.
