# Offers in the background: design (0.6.0, planned)

The offers of the providers are searched in the background, so the training and encoding popups never wait for a provider. Business rules: REQ-138 to REQ-140 and R29 (docs/business-cloud.md). Decisions D79 to D81.

## When a search runs

- **Train a voice model** click: a search starts with every provider that has a key set. The popup opens at once; the search creates nothing (REQ-010).
- **Send to a provider** click (training popup and encoding popup): the search is renewed with the current form values, whatever the age of the last list.
- The provider dropdowns are filled when the results arrive. The last list stays visible, marked **updating**, while a renewal runs, and the owner can choose from it.
- Only providers with a coded integration and a key are searched: Vast.ai, GPU.ai, Packet.ai and RunPod (REQ-108, REQ-140).

## How it is built

- The state lives in `app` (`src/app/offers.rs`): one slot per provider with its state (idle, searching, ready with offers and time, failed with a message), an *updating* flag and a generation number. It is not saved to disk.
- Each search runs on its own thread (the providers use blocking HTTP, as before). The UI thread only reads the slots.
- One search per provider at a time. A click during a search does not start a second thread: it records the newest filter, and that search starts when the running one ends.
- A result is stored only if its generation is still the current one; an older result is dropped. An HTTP call cannot be cancelled, so its thread ends at the 30-second timeout.
- The thread asks egui for a repaint when its slot changes. Nothing polls.

## Limits and errors

- At least 5 seconds between two search starts of one provider [estimate].
- HTTP 429 (rate limit): the `Retry-After` value is honoured up to 30 seconds; then the slot shows "rate limited by <provider>, try again in N s".
- Any other failure shows that provider's own message, without its key. The other providers' offers stay listed.
- Reads are retried as before (at most 3 attempts); creation is never retried by a search.

## Consequences

- Send uses the offer the owner sees. Renewal does not change a quote already issued; a quote is still bound to its price and limits (ADR-018). If the chosen offer has gone, the owner is told to look at the offers again.
- Searches are read-only calls. Tests use the fake servers of each provider (REQ-115); no test reaches a real service. A live search on a provider other than Vast.ai needs the owner's approval (D81).
- The encoding popup button keeps the label "Send to Vast.ai" in 0.6.0 (D80); the rename is planned.
