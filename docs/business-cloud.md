# Cloud use and cost safety

Renting a GPU on Vast.ai costs money. The owner's rule: nothing is rented without his click, nothing is left running, and the total is capped. This applies to training (see [business-voices.md](business-voices.md)) and to cloud rendering of episodes.

## Rules

- Vast.ai is prepaid: the owner adds a small credit and keeps auto top-up off.
- Limits are set in Settings and checked before each rental. Defaults are an assumption until the owner changes them: 0.60 USD per hour, 6 hours of run time, 6 USD per job.
- A rented machine is always **destroyed**, never only stopped: a stopped instance still pays for its disk. The only exception is a machine that holds results still to download (REQ-012), which keeps billing until the owner downloads them or its waiting time ends. A finished machine always waits its full waiting time, even past the maximum run time; the maximum run time bounds only an unfinished job.
- A machine that is left behind (laptop off, crash, network loss) is found at the next start and offered for destruction.
- The Vast.ai API key never reaches the rented machine.
- Cloud rendering is an explicit choice per episode. Local rendering is the default.
- The Vast.ai key stays on the owner's laptop only, outside any project folder, and is never committed, released or archived with the sources.
- Every choice of a rental (GPU, memory, disk, price and time limits) is selectable before the rental, and the cost is read from Vast.ai: the estimate before, the billed amount after. The model size is chosen only at training; cloud rendering uses the voice's own size.
- 0.3.0: there is no long-living storage (no Vast.ai volume, no bucket). A trained model or a rendered episode stays on its rented machine until the owner's laptop has downloaded it and verified its checksum; the machine is then destroyed at once. Each rental asks, before it starts, how long the machine may wait for the download (preset 3 hours); after that time the machine destroys itself (REQ-102 to REQ-106).

## Requirements

- REQ-010 (implemented): Before any rental the app shows the offer, its price per hour and the estimated total cost, and creates nothing until the owner clicks to confirm.
- REQ-011 (implemented): Cost limits: maximum price per hour, maximum run time, waiting time (REQ-104) and spending limit. Offers above the price limit are not shown; an unfinished job stops at the maximum run time; a finished machine waits its full waiting time even past the maximum run time (REQ-013). Before each rental the spending limit is checked against the reserved amount, price per hour times (maximum run time plus waiting time); a rental that would exceed it is blocked. Defaults (assumption): 0.60 USD per hour, 6 hours, 6 USD per job; all editable in Settings.
- REQ-012 (implemented): Every rented instance is destroyed on success, error or cancel, and the app confirms through the Vast.ai API that it is gone. Exception (still billing): a machine that holds results not yet downloaded (REQ-102) is kept until the owner downloads them or its waiting time (REQ-104) ends, even past the maximum run time (REQ-011, REQ-013); the app warns before that the results will be lost.
- REQ-013 (implemented): A timer on the rented instance destroys an unfinished job at its maximum run time, even if the laptop sleeps or loses network; a finished machine is destroyed by the same timer at the end of its waiting time (REQ-104) instead. If Vast.ai cannot provide this, the app says so in the rental screen.
- REQ-014 (implemented): On start-up the app lists leftover instances from earlier runs with their state (running a job or idle) and cost so far, flags idle ones, and offers to destroy each of them.
- REQ-015 (implemented): Before the first rental the app tells the owner that recordings, and for cloud rendering and training the voice model, are copied to a third-party machine that is removed when destroyed, and that the host may keep a copy; training results and rendered episodes stay on that machine until the owner downloads them (REQ-102).
- REQ-016 (implemented): The Settings popup shows the Vast.ai credit and reminds the owner to keep auto top-up off.
- REQ-080 (implemented): Cloud rendering is chosen per episode in the encoding popup; local is always the default and the app never switches by itself.
- REQ-081 (implemented): Cloud rendering uploads the saved voices and the text, renders, keeps the audio on the rented machine until the owner downloads it (REQ-102, REQ-104), then destroys the machine at once (REQ-103). It never trains a voice; REQ-010 to REQ-015 apply.
- REQ-082 (implemented): An interrupted local job can be finished in the cloud: only the missing lines are rendered.
- REQ-083 (implemented): When an episode would mix local and cloud lines, the app warns the owner, because the two may sound slightly different.
- REQ-084 (implemented): Cloud rendering shows the estimated time and cost before the rental; the owner chooses the offer (REQ-095), and the cheapest offer that fits the voice's model is preselected.
- REQ-093 (implemented): The Vast.ai key is kept only in the system keyring or in the owner-only file of the app's data folder (REQ-002), outside any project folder; the app refuses a data folder inside a git project; the repository, release snapshots, source archives and logs never contain it.
- REQ-094 (implemented): The cost is read from the Vast.ai API or CLI: price per hour, cost so far of each instance and total spent. Settings, training and encoding popups show it; after a run the billed amount is shown next to the estimate.
- REQ-095 (implemented): Cloud rendering (encoding popup) and training let the owner choose the GPU model and memory, disk size, maximum price per hour and maximum run time, from the offers shown with GPU, memory, disk, reliability, location, price per hour and estimated total cost. The model size is chosen only at training; cloud rendering uses the voice's own model size and cannot change it.
- REQ-102 (implemented): No long-living storage: training results (the checkpoints to compare) and cloud-rendered episodes stay on the rented machine until the owner's laptop has downloaded them, with checksums verified. No Vast.ai volume, bucket or other storage account is used, so the owner needs no storage account or key.
- REQ-103 (implemented): The rented machine is destroyed at once after the laptop download passes its checksum, and the app confirms that it is gone (REQ-012). If the download fails, the machine is kept under REQ-012 until the owner retries or the waiting time ends.
- REQ-104 (implemented): Each rental (training and cloud rendering) asks in the app, with its other choices and before it starts, how long the machine may wait for the download once its job has finished; the preset is 3 hours and the owner can change it for each job. The app downloads the results as soon as the job is finished and the laptop is running; if the laptop is off or the app closed, the machine waits and the download happens at the next start (REQ-092). When the waiting time ends without a download, the machine destroys itself and its results are lost; the app warns the owner before that moment, and at each start-up lists the results still waiting with their time left and cost so far.
- REQ-105 (implemented): The rented machine never receives the owner's Vast.ai key or any storage key; the download uses only the one-off access created for that job, which ends when the machine is destroyed.
- REQ-106 (implemented): Before a rental the app estimates the cost of the waiting time (price per hour times the waiting time) together with the rental estimate (REQ-010); the billed amount is read after it (REQ-094). Both are paid from the Vast.ai credit and count toward the spending limit (REQ-011).

## Known limits

- The timer on the instance (REQ-013) depends on what Vast.ai provides; to be confirmed against the live service.
- Keeping results on the rented machine until the download (REQ-102 to REQ-104) relies on Vast.ai billing and on a timer that destroys the machine at the end of the waiting time (assumption, not yet confirmed against the live service; as REQ-013).
- The owner accepts that a machine waiting for its download keeps billing, and that results are lost if the waiting time ends first.
- Automated tests use a fake Vast.ai server. A real rental is tested only with the owner's approval.
