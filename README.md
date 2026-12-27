# Nextcloud for Wormation

**3.0.0** adds binary downloads, bulk reads and connection-backed pickers. Find bundles on
[GitHub Releases](https://github.com/wormation/plugin-nextcloud/releases)
and verify the downloaded bundle with `shasum -a 256 -c SHA256SUMS`.

Use **Wormation 0.71.0+** for the packer, verifier, server, editor and all
workers. Check support for protocol `0.3.0` and the requirements in
[`manifest.toml`](manifest.toml) before installing the bundle. Approve the
account types you need and activate the package. Grant **binary-download**
only if you use Nextcloud Download.

| Integrations node | When to use it |
| --- | --- |
| **Nextcloud** (`nextcloud.api`) | Run any of the [77 actions](src/catalog.rs), including writes and polling. |
| **Nextcloud Read** (`nextcloud.read`) | List files without folders, check paths, find destinations or page through users and groups. |
| **Nextcloud Download** (`nextcloud.download`) | Pass a binary file to another node in the same run. |
| **Nextcloud Changes** (`nextcloud.changes`) | Compare two snapshots offline. No connection required. |

## Connect to Nextcloud

Select **Connection** first. Save the HTTPS service URL including any subpath
(e.g. `https://cloud.example.org/nc`), the Nextcloud user ID and an app password
from **Personal settings → Security**. Use a dedicated account with the least
access needed. Only the selected connection's host is permitted. Private
networks need a separate tenant allowlist. Keep secrets out of workflow fields,
including JSON options. Use **Test connection**, then run **User → Current**
with `[{}]`. Confirm that `{{ $json.id }}` matches the user ID in the connection.
**System → Status** is public and cannot verify sign-in.

| Connection | Test connection | Optional pickers |
|---|---|---|
| Nextcloud Basic | Authenticated WebDAV root | Deck boards, stacks and cards |
| Nextcloud Bearer | OCS current user | Talk rooms and attendees, notifications, users, groups, recipients and Deck assignees |

Both use an app password. Wormation adds the authentication header. Bearer
authenticates the token owner; the user ID sets the DAV path. Use Basic if
your server or proxy does not support bearer tokens. You can run actions
with either connection and enter or map IDs, even without picker grants.

### Choose values

Under **Manage capabilities**, approve only the lookups needed for the node
and account. Each **Look up** button requests one read-only GET. Deck's API
accepts Basic for these GETs. Nextcloud's OCS routes require Bearer for a
lookup because the worker cannot add the `OCS-APIRequest` header. Workflow
actions send that header themselves.

Select a literal board before its stack, a stack before a card, or a Talk
room before its attendee. Check IDs when names repeat. **Nextcloud** stores
the selected ID or room token. **Nextcloud Read** stores a title for exact
searches. The directory pickers search up to 100 matches and require permission
to list users or groups. Other pickers filter the returned list locally.
For larger directories use [bulk reads](#bulk-reads).

DAV collections and filenames need XML discovery via PROPFIND or REPORT.
Map the decoded last segment of `href` from the corresponding list. Supply
existing share and webhook IDs from a trusted source: those lists can contain
public links or sensitive callback settings and are excluded from editor
lookups. New IDs and email addresses are free text.

## Upgrading from 2.x

1. Keep the 2.x digest, credentials and grants active for pinned and queued
   work. Install 3.0.0 separately. In a draft with downstream writes disabled,
   create a 3.0.0 connection. The Basic test endpoint has changed.
2. Select the existing node in the plugin upgrade review. In **Target
   configuration (JSON)** set `credential` to the new connection ID and add
   the matching `resource` prefix, e.g. `"resource":"user"` for
   `"operation":"user.current"`. Keeping the old configuration unchanged
   can block the review. Choose **Review selection** and **Apply to draft**
   after checking the changes below. Both selectors are searchable. Changing resource clears
   incompatible operations. Read requires an explicit selection.
3. Replace `{{field}}` with `{{ $json.field }}`. Review literal braces.
   Active text inputs support templates like `/Invoices/{{ $json.order.id }}.pdf`.
   JSON options accept objects or expressions: `{"replyTo":"{{ $json.id }}"}`
   preserves a numeric ID. GET uses query parameters; writes use JSON.
   Values render once per input. Selectors, method and switches are literal.
4. Save, reopen and compare direct output, complete snapshots and empty lists.
   Review every delete, membership removal and user disable before confirming
   it for **all** inputs (`confirm: true`; custom DELETE uses `confirmDelete: true`).
   Overwrite defaults to off. Publish only after review. To roll back, restore
   the previous revision without replaying writes. There is no automatic migration.

### API results and 1.x compatibility

As in 2.x, `nextcloud.api` returns the parsed result directly.
The default drops input fields. Objects keep all their properties, including
nested lists. A top-level list emits one item per entry in order, preserving
duplicates. `[]` emits no items and skips downstream work. Scalars and
non-object list entries use `{"value":…}`. A top-level JSON `null` gives
`{}`. Empty HTTP replies still produce the operation's receipt with `status`
and `etag`. Only the final result of a multi-request operation is emitted.

| Operation | 1.x expression | 2.0 direct expression |
| --- | --- | --- |
| `share.get` | `{{ $json.nextcloud.id }}` | `{{ $json.id }}` |
| `file.download` | `{{ $json.nextcloud.base64 }}` | `{{ $json.base64 }}` |
| `file.list` | `{{ $json.nextcloud[0].href }}` | `{{ $json.href }}` on **each** row |

Enable **Keep input and snapshot** (`keepInputAndSnapshot: true`) to keep
the 1.x shape. Each input produces one item with the result under `nextcloud`,
replacing any previous value of that field. Even `[]` stays on the item.
The checkbox is static; only JSON booleans are valid. Omission and `false`
both select direct output.

## Workflow examples

### Review a Deck work queue

[`examples/deck-review.json`](examples/deck-review.json) lists the two steps
after Start in execution order. Use it as a configuration recipe. The example
uses the sample board and To Do stack on a fresh Deck installation.

1. Connect **Start → Nextcloud → Edit Fields**. Choose a Basic connection,
   **Deck → Cards**, then **Look up Board ID** and **Look up Stack ID**.
   Replace the sample IDs `1` and `2` with your own. Choose a nonempty stack.
2. In **Edit Fields** keep only the assigned fields: `Card` = `{{ $json.title }}`,
   `ID` = `{{ $json.id }}`, `Position` = `{{ $json.order }}`.
3. Execute with `[{}]`. Expect one row per card. An empty stack skips Edit Fields.

### Email each invoice

1. Start with `[{}]`. Select **Nextcloud Read → File → List files only**
   (`file.list`) and set **Path** to `/Invoices`. This lists immediate files
   and skips folders. Each item has a decoded `path`, `filename`, `etag`,
   `contentType` and `size` in bytes. Missing metadata is `null`. Filter by
   `.pdf` first if the folder contains other files.
2. Connect **Nextcloud Download**. Keep **File path** at `{{ $json.path }}`.
   For a revision check set **ETag** to `{{ $json.etag }}`. On HTTP 412,
   refresh the listing before retrying. Route missing files (404) to the
   error output if other files should continue.
3. In **Send Email** v2, configure SMTP, sender, recipient, subject and
   message. Set **Attachments** to `{{ $json }}` in expression mode. One
   item makes one message. Download returns `path`, `filename`, `etag`,
   `contentType` and `binary: {id, size}`. The binary ID works only in the
   current run. An HTTP Request node can also use **Binary reference** with
   `{{ $json.binary.id }}`.

Use a bounded loop for more than 16 files or 64 MiB total per Download
execution. Check downstream limits too (10 MiB of attachments per email).
Partial transfers are rejected. An empty folder produces no messages.

### Find a Talk room and send a message

On **Nextcloud Read**, choose **Talk → Find room by name** (`talk.findRoom`)
and enter `Invoice notices`. On **Nextcloud**, choose **Talk → Send**
(`talk.send`), set **Room token** to `{{ $json.token }}` and **message** to
`Hello {{ $json.displayName }}`. The lookup requires one exact, case-sensitive
match visible to the account. If several rooms match, use a verified token
directly. With a Bearer connection you can also look up the token in Send.

For Deck, `deck.findBoard` returns `{title, id}`. Pass `{{ $json.id }}` as
the board ID to `deck.findStack` with the exact stack title. It returns
`{title, id, board}`. Missing and duplicate titles fail the input.

### Compare complete snapshots

Schedule → load `[{"previous":[{"id":"a"},{"id":"gone"}]}]` → **Nextcloud**
(`share.list`, **Keep input and snapshot** on) → **Nextcloud Changes**
(identity `id`, emit `all`). For a current list `[{"id":"a"},{"id":"b"}]`
the changes are `created` for `b` and `deleted` for `gone`. Persist the
complete `nextcloud` array from the list step on a separate branch after
successful processing. See [polling safety](#event-workflows) below.

## Bulk reads

Read processes up to 1,024 inputs in host windows of up to 15 with a shared
deadline and output budget. Use `file.info` for metadata plus `directory`,
or `file.exists` for `{path, exists}`. Only HTTP 404 means absent. Supply
decoded paths, including spaces, Unicode and literal `%`, once.

`user.list` and `group.list` on Read emit `{userid}` and `{groupid}` for
records visible to the current account. Optional fields: `search`, `offset`
(default 0), `limit` (default 50, range 1–100). The default fetches one page.
**All pages** starts at the given offset and stops at a short or empty page.
It reserves ten requests per input (maximum 102 inputs). Repeated IDs or a
full tenth page fail that input without emitting partial results. The error
reports the next offset for a full tenth page. To retrieve the entire set,
page manually from the original offset. API list operations retain their
original single-response shapes.

## Operations

Use `/` for the file root. API `file.list` includes the collection. API `file.download`
returns `base64` and `etag`; for upload set `base64` to decode `content`.
The tested host requires authenticated response bodies to be valid UTF-8
for secret redaction, so arbitrary binary downloads can fail before encoding.
Overwrite is off by default. `share.public` options example:
`{"permissions":1,"label":"Report","expireDate":"2027-01-31"}`.
Use permissions 4 for file drop on a folder. Workflow fields are visible:
keep secrets out of saved configuration.

Talk uses chat v1 and room v4. For `talk.file`, `shareWith` is a room token.
For `talk.remove`, look up the attendee ID with `talk.participants`.
`system.request` takes a decoded path relative to the connection, e.g.
`ocs/v2.php/cloud/users`, and JSON options. Use `notification.list` and
`notification.dismiss` for the Notifications app.

Provisioning uses `user.*` and `group.*`. Use `user.current` to verify access.
For `user.create` provide a user ID and options like `{"email":"ada@example.org"}`.
Use `user.update` for a single key/value change. Group membership requires
`userid` and `groupid`. Provisioning requires appropriate admin rights.

Use `calendar.list`, `task.lists` or `addressbook.list` to find the decoded
collection slug (e.g. `personal`). Supply `filename` including `.ics` or
`.vcf`. Create/update accepts full iCalendar or vCard text; GET returns
`content` and `etag`. Updates replace the entire resource; supply its ETag
for concurrent edits. `task.complete` performs a conditional read/modify/write
for one VTODO. `event.list` accepts a UTC range such as `20270101T000000Z`
to `20270201T000000Z`. `contact.search` matches names or email addresses.

Deck v1.0: use `deck.boards`, `deck.stacks`, `deck.cards` to discover IDs.
Create defaults to type `plain` and order 0. For `deck.update`, supply the
full updated card fields in options. For moves, `stack` is the current stack,
`stackId` is the destination and `order` is the desired position.

## Event workflows

- Connect a Wormation Webhook trigger. With Nextcloud Webhook Listeners
  enabled, call `webhook.create` once with its HTTPS URI and an event class
  supported by your server (e.g. `OCP\Files\Events\Node\NodeCreatedEvent`).
  POST is the default. Use `webhook.list`, `.update` and `.delete` to manage
  subscriptions. Registration requires Nextcloud administration rights.
- For polling, use Schedule → load last snapshot as `previous` → Nextcloud
  list with **Keep input and snapshot** enabled → branch to persist
  `{{ $json.nextcloud }}` and compare via `nextcloud.changes`.
  State belongs to the workflow; initialize `previous`
  with `[]` to emit all existing records or seed it to skip the first run.
  Use the default `href` for files, events and tasks; use `id` for shares
  and Talk messages. Filter `created` for new messages in a rolling window.
  **Deletion checks require complete snapshots** with unique keys. A complete
  empty snapshot emits a deletion for every previous record. A single page,
  rolling window or Talk 304 (`[]`) cannot establish deletions. Output has
  one `change` and `nextcloud` record per difference. The comparison node
  needs no account.

## Compatibility and limits

Tested with Wormation 0.71.0, Rust SDK 0.10.0 (`guest-v3`), Nextcloud 32.0.15
(admin), Talk 22.0.20 and Deck 1.16.9. Private networks require a separate
installation allowlist for the tenant. Use the actual Nextcloud user ID.
Install the corresponding Nextcloud apps for optional APIs. Check a new
connection with `user.current`, then try `file.list` with `/`.

API checks all inputs and the 16-call budget before sending requests. Folder
creation and task completion use extra calls. Ordinary HTTP bodies are limited
to 2 MiB. Upload uses WebDAV PUT with text or Base64 input.
`nextcloud.api` fails if the combined output exceeds 100,000 items or 16 MiB
of serialized JSON. Lower host limits still apply. By default the first error
stops the node. Enable the error output to collect independent item failures
in order. Invalid configuration, denied access, exhausted host budgets and
staging failures stop execution. No node retries automatically. A lost write
reply leaves the result unknown: check Nextcloud before retrying. Earlier
writes are not rolled back.

## Troubleshooting

| Symptom | What to check |
|---|---|
| HTTP 401 or sign-in fails | Verify the installation URL, user ID and app password. Generate a fresh app password if revoked. Check that the proxy forwards Authorization. |
| HTTP 403 on provisioning | Check admin permissions. A server may require interactive password confirmation even for admins. Create the user in Nextcloud in that case. |
| HTTP 404 | Check the path, ID, access and enabled apps. Use a decoded path, including the folder. |
| HTTP 412 on upload or update | Check for an existing file before allowing overwrite. For a conditional operation, reload the ETag and review changes first. |
| Lookup unavailable | Check the grant, connection type in the table above and literal parent IDs. Enter the ID directly for a mapped parent. A Basic-only OCS lookup can return 412. |
| HTTP 429 | Wait for the rate limit to reset, reduce concurrency and space out scheduled runs. |
| HTTP 5xx or transport failure | Check service health, TLS, proxy and network rules. Check for persisted writes before retrying. Use Nextcloud Download for PNGs, PDFs and files over 2 MiB. |
| No match or several matches | Check the exact name and access, or pass a verified ID directly to the action. |

## Build and release

Install Rust with `wasm32-unknown-unknown`, `wasm-tools`, Python 3 and
`wormation-server` (or set `WORMATION_SERVER` to its path).

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
sh build.sh
python3 check.py
wasm-tools component wit plugin.wasm
"${WORMATION_SERVER:-wormation-server}" plugin pack --manifest manifest.toml \
  --component plugin.wasm --output nextcloud-3.0.0.wormation-plugin
```

`check.py` tests the WASM component and a temporary tenant bundle without
network or credentials. Rust tests use mock HTTP. For a saved-draft migration
check, use Docker and a sibling Wormation checkout with its debug server,
`buf` and `crates/plugin-host/fixtures/mock_worker.py` build. Supply the
verified [2.0.0 release](https://github.com/wormation/plugin-nextcloud/releases/tag/v2.0.0)
and the freshly packed candidate. The fixture uses disposable Postgres and
synthetic accounts. The test worker redirects requests, including writes, to
loopback. `--mappings` requires the local `v2.0.0` tag.

```sh
python3 -B draft.py nextcloud-2.0.0.wormation-plugin nextcloud-3.0.0.wormation-plugin --mappings
```

For a release, update
Cargo.toml, Cargo.lock and manifest.toml together and push the matching
`vX.Y.Z` tag. The pinned Wormation workflow builds, packages, independently
verifies and publishes the bundle. SHA256SUMS checks file integrity; this
distribution is unsigned. For signature-enforcing installations, package
with your trusted operator key using `wormation-server plugin pack` and
`--signing-key` in a protected environment.
