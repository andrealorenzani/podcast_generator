# Vast.ai storage verification (architect, 2026-12-11) and decision Q-S (closed)

Sources (official docs.vast.ai, read 2026-12-11):
- https://docs.vast.ai/guides/instances/storage/types.md
- https://docs.vast.ai/guides/instances/storage/volumes.md
- https://docs.vast.ai/guides/instances/storage/cloud-sync.md
- https://docs.vast.ai/api-reference/volumes/delete-volume.md (DELETE /api/v0/volumes, body `id`)
- https://docs.vast.ai/api-reference/volumes (GET /api/v0/volumes, listVolumes; no REST create, search or copy shown)

## Facts
- Container storage (default disk): deleted with the instance; all data lost on destroy.
- Volume: survives instance deletion; tied to the physical machine where created; mountable only on instances of the same machine; billed while it exists, also after the instance is destroyed; deleted only when no instance uses it; deletion permanent.
- "Copying directly between a volume and your local machine is not supported"; access via an instance on the same machine or `vastai copy` to a cloud connection.
- Offline machine: no charge while offline; for extended offline periods the docs say to contact support.
- Cloud Sync: Google Drive, Amazon S3, Backblaze, Dropbox, Hugging Face with the owner's own accounts; "credentials are temporarily copied onto your instance's host machine"; behaviour after destroy not documented.
- REST: `DELETE /api/v0/volumes` and `GET /api/v0/volumes` documented; create and copy only in the CLI guide.

## Decision (owner answer Q-S, 2026-12-11)
Owner chose: no long-living storage at all (no volume, no bucket, no sync). The rented machine stays alive until the result is downloaded and checked; the money risk is accepted. If the laptop is off, a per-job download window (preset 3 h) then destroys the machine: ADR-047, docs/architecture-cloud-storage.md. Vast storage is not used, so the facts above are kept only as the reason for rejecting volumes.
Not verified live (no rental in development, D21).
