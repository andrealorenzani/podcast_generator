# Vast.ai API notes (AI-only detail, owner: architect)

Sources: https://docs.vast.ai/api-reference (read 2026-12-11); CLI reference `docs.vast.ai/cli/reference/search-offers.md` and `show-invoices-v1.md` (read 2026-12-11). Live behaviour unverified; no live calls in tests; no rental in development (D21).

## Endpoints used
- Base host `https://console.vast.ai`; auth `Authorization: Bearer <key>`.
- Offers: `POST /api/v0/bundles/` with a JSON filter (`rentable`, `verified`, GPU name, `gpu_ram`, `disk_space`, `reliability`, `dph`, `geolocation`, `datacenter`), sort by `dph`. CLI names of the same fields are the query fields of `vastai search offers`.
- Create: `PUT /api/v0/asks/{offer_id}/` with `image`, `disk` (GB), `onstart`, `label` (job UUID). Response `new_contract`, `instance_api_key`.
- Show instance: `GET /api/v0/instances/{id}/`; fields `ssh_host`, `ssh_port` (documented); other fields [verify].
- List instances: `GET /api/v1/instances/` (paginated 25, `after_token`); used for catch-up (label match, state) and destroy confirmation.
- Destroy: `DELETE /api/v0/instances/{id}/`. Stop (not used): `PUT` with `{"state":"stopped"}`, still bills disk.
- Charges (billed cost, 0.2.0): CLI `vastai show invoices-v1 --charges` with `--charge-type instance`, `--start-date`, `--end-date`, `--limit` (max 100), `--next-token`, `--latest-first`. REST path and response fields: not on the pages read [verify live]. Until confirmed the app labels costs "estimate".
- Instance API key: restricted to its instance; injected as `CONTAINER_API_KEY`; used by the on-instance timer (REQ-013): `DELETE /api/v0/instances/{id}/` at the run-time limit [verify live].
- SSH key attach: no endpoint; one-off public key written by `onstart`.
- Credit and auto top-up: not on the pages read [verify in the account UI].

## Offer fields (query names, from the CLI reference)
`gpu_name`, `num_gpus`, `gpu_ram`, `gpu_total_ram`, `cpu_ram`, `cpu_cores`, `disk_space`, `disk_bw`, `dph` (USD per hour rental), `storage_cost`, `inet_down`, `inet_down_cost`, `inet_up_cost`, `reliability`, `verified`, `datacenter`, `geolocation`, `rentable`, `rented`, `dlperf`, `dlperf_usd`, `cuda_vers`, `driver_version`, `duration`, `min_bid`, `id`, `machine_id`. Units of `gpu_ram`, `cpu_ram`, `disk_space`, `storage_cost` and `inet_down_cost` [verify live]; the client converts once to GB and USD.

## Estimate formulas (0.2.0, labelled estimate)
- total = `dph` x hours + `storage_cost` x disk GB x (hours / 730) [unit verify] + `inet_down_cost` x model GB (download) [verify].
- hours = 0.25 (setup, estimate) + epochs x audio_hours x k (k not measured; replaced by the trial run) + download time.

## Client design
- `vast::Client { base: Url, key: Secret<String> }`; methods `search_offers`, `create_instance`, `list_instances`, `show_instance`, `destroy_instance`, `charges`. `base` configurable; tests use an axum fake on `127.0.0.1` with a random port.
- HTTP 401/403 → "key refused"; 429 → retry with backoff; 5xx → retry then fail; never retry a create: check the list for the label first.
- Errors are filtered for `Authorization` values before they are shown or logged.

## Labels and catch-up
- Instance label = job UUID. Catch-up: list instances, match labels to `jobs/<id>.json`; no match = orphan (flag as idle; destroy only after the owner's confirmation).
