# Cloud use and cost safety

Renting a GPU on Vast.ai costs money. The owner's rule: nothing is rented without his click, nothing is left running, and the total is capped. This applies to training (see [business-voices.md](business-voices.md)) and to cloud rendering of episodes.

## Rules

- Vast.ai is prepaid: the owner adds a small credit and keeps auto top-up off.
- Limits are set in Settings and checked before each rental. Defaults are an assumption until the owner changes them: 0.60 USD per hour, 6 hours of run time, 5 USD per job.
- A rented machine is always **destroyed**, never only stopped: a stopped instance still pays for its disk.
- A machine that is left behind (laptop off, crash, network loss) is found at the next start and offered for destruction.
- The Vast.ai API key never reaches the rented machine.
- Cloud rendering is an explicit choice per episode. Local rendering is the default.

## Requirements

- REQ-010 (implemented): Before any rental the app shows the offer, its price per hour and the estimated total cost, and creates nothing until the owner clicks to confirm.
- REQ-011 (implemented): Cost limits: maximum price per hour, maximum run time and spending limit. Offers above the price limit are not shown; a run stops at the time limit; the spending limit blocks new rentals. Defaults (assumption): 0.60 USD per hour, 6 hours, 5 USD per job; all editable in Settings.
- REQ-012 (implemented): Every rented instance is destroyed on success, error or cancel, and the app confirms through the Vast.ai API that it is gone.
- REQ-013 (implemented): A timer on the rented instance destroys it at its maximum run time even if the laptop sleeps or loses network; if Vast.ai cannot provide this, the app says so in the rental screen.
- REQ-014 (implemented): On start-up the app lists leftover instances from earlier runs and offers to destroy them.
- REQ-015 (implemented): Before the first rental the app tells the owner that recordings, and for cloud rendering the voice model, are copied to a third-party machine that is removed when destroyed, and that the host may keep a copy.
- REQ-016 (implemented): The Settings popup shows the Vast.ai credit and reminds the owner to keep auto top-up off.
- REQ-080 (implemented): Cloud rendering is chosen per episode in the encoding popup; local is always the default and the app never switches by itself.
- REQ-081 (implemented): Cloud rendering uploads the saved voices and the text, renders, downloads the audio and destroys the instance. It never trains a voice; REQ-010 to REQ-015 apply.
- REQ-082 (implemented): An interrupted local job can be finished in the cloud: only the missing lines are rendered.
- REQ-083 (implemented): When an episode would mix local and cloud lines, the app warns the owner, because the two may sound slightly different.
- REQ-084 (implemented): Cloud rendering shows the estimated time and cost before the rental and uses the cheapest offer that fits the chosen model.

## Known limits

- The timer on the instance (REQ-013) depends on what Vast.ai provides; to be confirmed against the live service.
- Automated tests use a fake Vast.ai server. A real rental is tested only with the owner's approval.
