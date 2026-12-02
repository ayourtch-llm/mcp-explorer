# mcp-explorer

A terminal UI for browsing and calling [Model Context Protocol](https://modelcontextprotocol.io) tools. Point it at any MCP server and it lists the tools, shows their parameters, lets you call them with typed values, and lets you browse the result tree — then copy any field into a named accumulator to fill future calls.

![mcp-explorer](assets/screenshot.png)

## Features

- Browse the tools of a running MCP server (live data, no pre-generated docs)
- Inspect each tool's description + input schema
- Call tools with typed values (string/integer/number/boolean/object/array, validated before sending)
- Browse results as an indented tree — navigate, scroll, copy any node's value
- Named accumulators for reuse — fill a parameter from a previous result
- Bearer-token auth, SSE and JSON transports, session-id propagation
- Fast, dark, focus-guided UI (Vim-ish keybindings)

## Install / build

Requires a recent stable Rust toolchain.

```sh
cargo install --path .
# or:
cargo run -- https://your-mcp-server.example.com/mcp
```

### Prebuilt binaries (macOS / Linux)

Download the archive for your platform from the latest release, extract, then:

```sh
# macOS only: clear the download quarantine flag (Gatekeeper blocks first run otherwise)
xattr -dr com.apple.quarantine mcp-explorer
# or: right-click the binary in Finder and choose Open

mv mcp-explorer ~/bin/   # any dir on your PATH
```

## Usage

```sh
mcp-explorer <URL>
mcp-explorer --bearer-token <TOKEN> <URL>   # Authorization: Bearer <TOKEN>
# or set MCP_EXPLORER_BEARER_TOKEN (flag wins)
```

Quick keys (full list in the built-in help via `?`):

| Key | Action |
|---|---|
| ↑/↓ or j/k | navigate methods / fields |
| Tab | cycle panes (tools → result) |
| Enter / c | open call form |
| Escape | back / close |
| `a` | accumulate selected node (result pane) |
| Ctrl+F | fill current parameter from an accumulator (call form) |
| PgUp/PgDn | scroll the result pane |
| Home / End | jump to first / last tool |
| ? | help overlay |
| q / Ctrl+C | quit |

## Development

```sh
cargo test          # unit + render tests
cargo mutants       # mutation testing (see .cargo/mutants.toml)
```

## License

Apache 2.0 — see [LICENSE](LICENSE).
