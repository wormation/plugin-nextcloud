# Changelog

- **3.0.0** — Breaking: choose the resource and operation, migrate `{{field}}`
  to `{{ $json.field }}` and reconfirm destructive actions. All 77 API actions,
  direct results and offline snapshot comparisons remain available. Add
  Nextcloud Read for bulk DAV metadata, exact Talk and Deck searches and paged
  provisioning. Nextcloud Download streams files into run-local binary storage
  with a separate grant. Add ordered item errors and input lineage. Requires
  Wormation 0.71.0+ (SDK 0.10.0, protocol 0.3.0). Basic now tests WebDAV
  and supports Deck pickers. Bearer adds Talk, directory and notification
  pickers. Includes field help, actionable errors and a Deck example.
  See the [upgrade steps](README.md#upgrading-from-2x).

- **2.0.0** — Breaking: `nextcloud.api` returns direct records and splits lists.
  Use `{{ $json.base64 }}` for downloads. Enable **Keep input and snapshot**
  for 1.x mappings and polling with `nextcloud.changes`, including empty lists.
  API output is limited to 100,000 items and 16 MiB per execution. OCS replies
  missing `data` fail validation. Upgrade to SDK 0.3.0 with WIT 0.2.0.

- **1.0.1** — Move Nextcloud and Nextcloud Changes to the Integrations palette.

- **1.0.0** — First stable bundle. Two node kinds, 77 API operations,
  configuration validation, offline component and package tests, SHA-256.
- **0.6.0** — Webhook Listeners subscriptions and snapshot change detection.
- **0.5.0** — Deck boards, stacks and cards.
- **0.4.0** — CalDAV calendar events, tasks and CardDAV contacts.
- **0.3.0** — Provisioning API for users, groups and memberships.
- **0.2.0** — Talk, notifications and custom JSON requests.
- **0.1.0** — Nextcloud accounts, WebDAV, sharing, server status and CI.
