# Changelog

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
