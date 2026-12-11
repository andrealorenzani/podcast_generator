# Results on the rented machine: download window (0.3.0)

Back to the [architecture overview](architecture.md). Requirements in [business-cloud.md](business-cloud.md) (REQ-102 to REQ-106 and the rental rules).

## Decision

No long-living storage is used: no Vast.ai volume, no owner's bucket, no sync service. A training result (the checkpoints to compare) or a cloud-rendered episode stays on the rented machine until the owner has downloaded it to the laptop and the app has checked it with SHA-256. Then the app destroys the machine at once.

The owner accepted the cost of this choice ("better to keep the machine alive, even with the risk of losing a bit of money", answer of 2026-12-11). The cost is bounded by a download window.

## Download window

- Asked per rented job, in the rental popup, with the preset **3 hours**. The window starts when the result is ready on the machine (training finished, or render finished).
- The owner may choose another length; the app accepts 1 to 24 hours [TECHNICAL: the range is the architect's choice, to bound the cost].
- The window is part of the quote. The worst-case cost of a job is the price per hour times (maximum run time + window), reserved in the spending ledger (REQ-011); for GPU.ai the time is rounded up to whole hours, and for Packet.ai the figure is not a bound.
- A finished machine always waits the full window, even past the maximum run time; when the window ends it destroys itself with the instance key. An unfinished job is destroyed at the maximum run time (the timer of the start script), whether the laptop is on or off. A download still running at that moment stops; the page says so.
- If the laptop is off or the app closed at the end of the window, the result is lost with the machine. At the next start the app lists it as expired, with its cost. The app also warns the owner, with a desktop notification, 30 minutes before the window ends while it is running [TECHNICAL].
- The machine is destroyed as soon as the download is complete and every file passes its SHA-256 check against the remote `sha256sum`. A failed check is retried (three attempts); if all fail, the machine is kept only until the window ends.

## Why this shape

- Vast.ai's own storage was checked on 2026-12-11 against the official documentation: a volume survives the instance but stays on the physical host where it was created, cannot be downloaded directly to the laptop, and keeps billing after the instance is destroyed. Retrieval would need a rental on that host. Rejected.
- An owner's bucket needs a second account and a storage key, and a credential on the rented machine. Not wanted by the owner. Rejected.
- Keeping the machine without a limit would make the cost unbounded. The window makes it bounded and visible.

## Consequences for the rest of the design

- Training and cloud rendering share the rule (`rental` component); cloud rendering does not copy the audio anywhere else.
- Catch-up at start-up (REQ-092) reconnects a running job, offers the download of a finished one while its window is open, and lists expired ones.
- The rented machine gets no storage credential; it has only its instance key (as before).
- The on-instance timer must be confirmed on the live service by the owner (see the open points in [architecture.md](architecture.md)); tests use a fake server.
- 0.4.0: the same rule holds for every provider, and how the deadlines are set differs (see [providers](architecture-providers.md)): Vast.ai by the instance key, RunPod by the container exit (`terminateOnExit`), GPU.ai by one server deadline set to the run-time limit plus the window, rounded up to whole hours (a finished result then waits at least the window; an unfinished job bills to that deadline if the laptop is off; owner's answer Q1). Packet.ai has no deadline: the laptop alone destroys the machine, so the window is kept by the laptop only and the cost has no upper bound if it is off (owner's answer Q2, with the risk confirmation before each rental).
