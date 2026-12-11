# Vast.ai API notes (AI-only detail, owner: architect)

Source: https://docs.vast.ai/api-reference (read 2026-12-11). Live behaviour unverified; no live calls in tests.

- Base host: `https://console.vast.ai` (the plan's `cloud.vast.ai` is not on the page; use console only).
- Auth: `Authorization: Bearer <api key>`, key from the Keys page. Account keys can be scoped (docs only link to the permissions page; scope details unknown [verify]).
- Search offers: `POST /api/v0/bundles/` with a JSON filter (GPU model, `rentable`, `verified`, sort, `limit`). NOT GET as the plan said.
- Create instance from offer: `PUT /api/v0/asks/{offer_id}/` with `image`, `disk` (GB), optional `onstart` (start script). Response: `new_contract` (instance id), `instance_api_key`.
- Instance api key: restricted, injected into the container as `CONTAINER_API_KEY`; can start, stop or destroy that instance only. Use it for the on-instance timer (REQ-013): the timer calls `DELETE /api/v0/instances/{id}/` with it at the time limit [verify live].
- List instances: `GET /api/v1/instances/` (v1, paginated 25 per page, `next_token` passed as `after_token`). Used for leftover scan (REQ-014) and destroy confirmation (REQ-012). Field names for SSH host and port: not on the page [verify].
- Destroy: `DELETE /api/v0/instances/{id}/`.
- Stop (not used): `PUT /api/v0/instances/{id}/` body `{"state":"stopped"}`; stopped instances still bill disk.
- SSH key attach: no endpoint on the page. Design: one-off public key written to `authorized_keys` by the start script (`onstart`), so no attach call is needed.
- Prepaid credit and auto top-up: not on this page [verify in account UI]; the app reminds the owner (REQ-016).

Client design: `vast::Client { base: Url, key: Secret<String> }`, methods `search_offers`, `create_instance`, `list_instances`, `destroy_instance`; `base` configurable so tests use an axum fake on `127.0.0.1` with random port. Map HTTP 401/403 to "key refused", 429 to retry with backoff, 5xx to retry then fail; never retry a create (idempotency unknown): check the list for a matching label first.

Instance label: the job UUID, so leftovers can be matched to jobs (REQ-014).
