# Nextcloud for Wormation

Install the `.wormation-plugin` from GitHub Releases. Approve the Nextcloud
account type and activate the package. Select a saved account in `nextcloud.api`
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
