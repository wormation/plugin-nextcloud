# Nextcloud for Wormation

[Download v1.0.1](https://github.com/wormation/plugin-nextcloud/releases/tag/v1.0.1)
and verify the downloaded bundle with `shasum -a 256 -c SHA256SUMS`.

Install the `.wormation-plugin` from GitHub Releases. Approve the Nextcloud
account type and activate the package. Find **Nextcloud** and **Nextcloud Changes**
under **Integrations** in the node palette. Select a saved account in `nextcloud.api`
using your public HTTPS base URL, user ID and a Nextcloud app password.
The host applies Basic auth; the guest only sees public connection fields.

Each main item produces one item with the result in `nextcloud`. Start with
`system.status` and `[{}]`. Use `{{field}}` as the entire field value to read
a top-level input property. The operation selector groups actions by prefix.
API options accept a JSON object; GET uses query parameters, writes use JSON.

Use `/` for the file root. `file.list` includes the collection. Download
returns `nextcloud.base64`; for upload set `base64` to decode `content`.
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
  list → branch to persist the new `nextcloud` array and compare via
  `nextcloud.changes`. State belongs to the workflow; initialize `previous`
  with `[]` to emit all existing records or seed it to skip the first run.
  Use the default `href` for files, events and tasks; use `id` for shares
  and Talk messages. Filter `created` for new messages in a rolling window.
  Only compare complete snapshots for deletions. Output has one `change`
  and `nextcloud` record per difference. The comparison node needs no account.

## Compatibility and limits

Tested offline with Wormation v0.26.0, Rust guest SDK 0.1.1 and node WIT
0.2.0. Use a public HTTPS connection; private networks are blocked by the
tenant runtime. Use the actual Nextcloud user ID, not an email alias.
Install the corresponding Nextcloud apps for optional APIs. Check a new
connection with `user.current`, then try `file.list` with `/`.
The built-in connection test uses `/ocs/v2.php/cloud/user`; if the server
requires an OCS header, use `user.current` in a workflow.

Host limits include 16 HTTP calls per execution and 2 MiB per HTTP body.
Folder creation and task completion use extra calls. Each list operation
returns a single response, so page large results with API options when
available. Existing server changes are not rolled back if a later call
fails. Keep the prior package version active while saved flows reference it.

## Build and release

Install Rust with `wasm32-unknown-unknown`, `wasm-tools`, Python 3 and
`wormation-server` (or set `WORMATION_SERVER` to its path).

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
sh build.sh
python3 check.py
cargo clean
```

`check.py` tests the WASM component and a temporary tenant bundle without
network or credentials. Rust tests use mock HTTP. For a release, update
Cargo.toml, Cargo.lock and manifest.toml together and push the matching
`vX.Y.Z` tag. The pinned Wormation workflow builds, packages, independently
verifies and publishes the bundle. SHA256SUMS checks file integrity; this
distribution is unsigned. For signature-enforcing installations, package
with your trusted operator key using `wormation-server plugin pack` and
`--signing-key` in a protected environment.
