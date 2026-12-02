# Handoff — mcp-explorer (working session)

## What this project is

`mcp-explorer` is a Rust binary + ratatui TUI that connects to a remote MCP (Model Context Protocol) server over Streamable HTTP and gives an interactive browser for its tools: browse the methods, inspect their input schemas, call them with typed argument values, and browse/copy the JSON result. A live test server is `https://movahedi.ca/mcp` (14 tools, all read-only).

The working directory is `/Users/ayourtch/rust/mcp-explorer` and is a git repository. Everything below refers to that state; **the `handoff.md` file itself is the session handoff, not a product doc**.

## How to build / test / run

```sh
cargo build           # /Users/ayourtch/rust/mcp-explorer
cargo test            # 146 tests, all green (as of this handoff)
cargo run -- https://movahedi.ca/mcp                      # TUI against live server
cargo run -- --bearer-token <TOKEN> https://movahedi.ca/mcp   # authenticated variant
cargo mutants         # mutation testing (see .cargo/mutants.toml, see "Open items")
```

Environment notes: macOS (darwin), rustc/cargo 1.97.0, `cargo-mutants` 27.1.0 installed. A real TTY is required for the TUI; headless runs fail at `enable_raw_mode`. Interactive verification in this session was done via a pty driver in `/tmp/drive2.py` (a helper that forks the app under a pseudo-terminal and sends keys — may not survive a reboot). The example helper scripts `/tmp/mcp_mock.py` (a Python mock MCP server) and `/tmp/drive*.py` live in /tmp and are not in the repo.

## Project architecture (src/)

| File | Contents |
|---|---|
| `main.rs` | `#[tokio::main]`; parses CLI with `cli::parse_args`, resolves bearer token (flag wins, `MCP_EXPLORER_BEARER_TOKEN` env fallback), runs `session::run_session(client, tools, current_server_info)`. Thin; excluded from mutation testing. |
| `cli.rs` | `Cli` enum, `parse_args` (pure, iterator-based, no index arithmetic), `effective_bearer_token`, `USAGE`, `BEARER_TOKEN_ENV`. |
| `mcp.rs` | `McpClient` (Clone): `initialize()` (handshake + `notifications/initialized`), `list_tools()`, `call_tool(name, args)`. HTTP transport via reqwest: `application/json` or `text/event-stream` (SSE parsing with CRLF handling), JSON-RPC id matching, Mcp-Session-Id propagation, bearer header injection, 30s timeout. Errors: `McpError::{Http, Rpc, Protocol}`. `ServerInfo`/`ToolInfo`/`ContentBlock`/`CallToolResult` models. |
| `tui.rs` | Pure state machine (no terminal IO). Holds `App`: `tools`, `server_info`, `selected`, `form`, `focus` (`Focus::{Tools,Form,Result}`), `result`, `field_selected`, `result_scroll`, `methods_scroll`, `accumulators`, `prompt_name`, `picker_open/cursor`, `help_open`, `status`, `pending_call`. `ResultField` → now `TreeNode` + `tree_for_result()` (flattened JSON tree; depth = nesting level; `PathElem::{Key,Index}`). Field-to-accumulator flow (`open_accumulate_prompt`/`prompt_confirm` overwrites by name). `build_arguments()` parses typed values by schema. `move_field()` auto-follows the selection with scroll. `utc_timestamp_string()`. |
| `render.rs` | ratatui rendering. Layout (adaptive Result pane): `1` row header (no borders, `mcp-explorer · {server_name} · v{version} · {N} tool(s)`) + `Min(1)` body row (`Methods` pane 30% + `Details` pane 70%) + `result_pane_height(area)` (≈1/3 screen, clamp [7,14]) + 1 row footer + modals. Result pane renders tree rows (indented, JSON syntax highlighting via `json_view`, selected row black/yellow when focused, otherwise dark gray, + `Result · HH:MM:SS` title with UTC timestamp). |
| `session.rs` | `TerminalGuard` (alt screen + raw mode, Drop-restores), `run_session`, `event_loop` (redraw only on events; async pending-call branch via `tokio::select!` — UI stays responsive while a call is in flight), focus-key dispatch. `spawn_submit_task` clones the client, spawns the call, shows `calling <tool> …` status. `await_pending_call` consumes the reply and calls `set_result`. |
| `json_view.rs` | `tokenize`/`syntax_highlight`/`highlight_lines` for JSON syntax coloring (keys cyan, strings green, numbers yellow, booleans magenta, null red, punctuation/whitespace DarkGray). |
| `main.rs` | Slim CLI → session bootstrap. `src/render.rs` is pure render; `src/session.rs` holds the event loop. |

## Keyboard model

Focus dispatch order: prompt modal → picker modal → help modal → form (`Focus::Form`) → result focus (`Focus::Result`) → tool list (default `Focus::Tools`).

| Mode | Keys |
|---|---|
| **List (Tools)** | `↑/↓` or `j/k` navigate tools · `Home`/`End` first/last · `PgUp/PgDn` scroll Result pane · `a` accumulate selected field · `Enter`/`c` open call form · `?` toggle help · `Ctrl+C`/`q`/`Esc` quit |
| **Form** | `↑/↓` params · printable chars type · `Backspace` edit · `Enter` submit · `Esc` close form · `Ctrl+a` accumulate field · `Ctrl+f` open accumulator picker · `PgUp/PgDn` scroll Result pane · `Ctrl+C`/`Ctrl+Q` quit (Ctrl+Q/Ctrl+C caught at top) |
| **Result** | `↑/↓`/`j/k` navigate nodes · `PgUp/PgDn` scroll Result pane · `a` accumulate · `Enter`/`Esc` back to tools (closes form) · `?` help · `Ctrl+a` accumulate · `Ctrl+C`/`q` quit |
| **Accumulate prompt** | type to edit name · `Enter` confirm (overwrites same-named accumulator) · `Backspace` edit · `Esc` cancel |
| **Accumulator picker** | `↑/↓`/`j/k` move · `Enter` fill current param · `Esc` close |
| **Help modal** | `?`/`Esc`/`q` close (q does not quit) |

Global: `Ctrl+C` / `Ctrl+Q` quit from any mode. Pastiches: 'a' means "accumulate" in list/result focus (it types "a" in form mode — use Ctrl+A there).

## Data flow

1. `run()` → `initialize()` → `list_tools()` → `run_session(client, tools, Some(server_info))`.
2. `run_session` builds `App`, renders events; `set_result` (called by `await_pending_call`) sets focus=Result, resets field_selected/result_scroll, clears status.
3. Submit path — `spawn_submit_task` — builds args (typed parse/validation), spawns the HTTP call with a cloned `McpClient`, stores the receiver in `App.pending_call`, sets status `calling <tool> …`.
4. When the reply arrives (event loop's select branch), `await_pending_call` consumes it → `set_result` → result pane renders the tree with indentation + highlight.
5. Accumulation — 'a' (or Ctrl+A) opens prompt; `prompt_confirm` writes the **selected node's value** into `accumulators` (overwrite by name). Fill path — `Ctrl+F` opens the picker; `Enter` writes the selected accumulator's value into the current form param.

## Where things live (quick pointers)

- `App` state: `src/tui.rs` (~1143 lines) — the biggest file; `result_fields()` + tree building are there.
- Rendering: `src/render.rs` (~691 lines) — the `render()` layout, `render_result()` (tree pane + timestamp title), `render_tools()`, `render_details()` (call form), `render_footer()`, `render_modals()`.
- `App::new()`: creates state; `app.server_info` is set by `run_session` after construction.
- Tests live in-module (`#[cfg(test)] mod`), plus `src/render.rs` test module for TestBackend-based visual tests.

## Conventions in this repo

- **TDD by step**: every feature was built red → green → review → commit. Notable disciplines: exact-message assertions for errors; render tests with `TestBackend`; pty-driven smoke tests for the interactive flow (no TTY in headless — use the driver script pattern, not raw asserts).
- **No `Clone`/`PartialEq` derives on App** — it holds `Option<PendingCall>` (tokio receiver).
- `pending_call` tracks in-flight submits; the background-task path uses a **cloned** `McpClient` (reqwest clients are cheap). The original `client` stays in the event loop for session bookkeeping.
- Result rendering: plain-text results become one field per line (depth 0). JSON objects → nodes at depth 0 for top keys, deeper nodes for nested; arrays expand as `[i]`; scalars one root node.
- Build args parsing strips/drops empty optional params; validates required ones; rejects invalid `number`/`boolean`/`object`/`array` values.

## Known open items / debt

1. **Mutation testing is incomplete** — a `cargo mutants` run was interrupted mid-way: ~55 missed mutants remain in the newest code (tree/scroll logic in `move_field`, `selected_node_value`, `picker_move`, `collect_tree_nodes`, a few session-key-match arms). Next session: run `cargo mutants` from the repo root, triage the misses, write tests or tighten them, and re-run until clean. `.cargo/mutants.toml` excludes only untestable terminal glue (`src/main.rs`, `run_session`, `event_loop`, `TerminalGuard`); keep that boundary honest (don't add new exclusions without good reason).
2. `/tmp/drive*.py` helper scripts (pty drivers) are not in the repo — recreate them if the session machine loses /tmp state. `/tmp/mcp_mock.py` is the Python mock MCP server used for bearer-auth smoke tests.
3. No configuration file support, no `--list-tools`/`--json` offline mode; keyboard model is hard-coded. Don't add these unless asked.
4. `handoff.md` may drift — update it whenever the layout/API/commands change.

## Quick verification loop for a future session

1. `cargo test` — should be 146+ green.
2. `cargo build` — no errors, ideally no warnings.
3. `cargo run -- https://movahedi.ca/mcp` — let the TUI start; watch for the header to show `movahedi-ca-privacy`.
4. pty smoke test (see below) — call `privacy_search_enforcement_actions` with query `TikTok`; press Enter; expect `Result · HH:MM:SS` title and a few rows (`"results"`, `"total_count"`); press `?` for help; press `q` to quit.

### pty smoke test recipe (macOS/example)

```sh
# pty driver pattern (recreate from the session pattern):
# 1. fork with python os/pty + winsize 40x100
# 2. write keys with delays: c → "TikTok" → \r → wait 4s → a → "test-acc" → \r → esc → q
# 3. capture output with select(); grep for result strings
```
