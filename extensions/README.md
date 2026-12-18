# Extension catalog

`index.json` lists the extensions `tking extension list` and the in-window
manager show. The catalog is read only when the user asks for it.

```json
{
  "schema": 1,
  "extensions": [
    {
      "id": "agent",
      "name": "AI Agent",
      "version": "0.1.1",
      "api": 2,
      "min_tking": "0.11.0",
      "summary": "AI agent in the terminal with tools, permissions and tking pane context",
      "author": "boeing240",
      "homepage": "https://github.com/boeing240/tking-agent",
      "permissions": ["terminal.read", "terminal.input", "workspace", "dialogs", "notify"],
      "url": "https://github.com/boeing240/tking-agent/releases/download/v0.1.1/agent-0.1.1.zip",
      "sha256": "eb05764f337022f5b661071f3a1c86ccd213b3c80b6b69703eb6d5016d8df5db"
    }
  ]
}
```

Each entry describes one zip archive:

- `id` matches `[a-z0-9-]+` and is the folder name under
  `%APPDATA%\tking\extensions`.
- `version` is the extension version; `api` is the extension API version (2).
- `min_tking` is the oldest tking release that can run it.
- `permissions` is a subset of `terminal.read`, `terminal.input`, `workspace`,
  `dialogs` and `notify`; the install dialog asks the user to consent to
  exactly these.
- `url` is the https (or http for a local test fixture) address of the zip.
- `sha256` is the lowercase hex SHA-256 of the zip.

The archive holds `manifest.json` (same id, version and permissions as the
entry), the surface program and any assets. Paths inside the archive are
relative; absolute paths, `..` and links are rejected.

Point tking at another catalog with `extension-catalog = https://...` in the
config or `--extension-catalog=https://...` on the command line.
