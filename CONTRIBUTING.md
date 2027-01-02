# Contributing

Bug reports, translations and pull requests are welcome. For a larger change, open an issue first, so nobody works in vain.

## Setup

You need a current stable Rust, Node 26, pnpm 12, and CMake with a C compiler for the Opus codec.

```sh
cd web && pnpm install && pnpm build && cd ..
cargo run
```

Open <http://localhost:8080> in two tabs. Meetings need no key. To work on the interpreter without one, start the stand-in that the tests use, `node web/tests/provider.mjs`, and then:

```sh
cargo run -- --speech bridge --speech-url ws://127.0.0.1:8191 --text-url http://127.0.0.1:8192
```

It repeats every voice and says one line in English and Turkish. After a change in `web/`, run `pnpm build` and reload. A debug server reads the files from disk.

## Where things are

| | |
| --- | --- |
| `src/net.rs` | The media port, and the way through home routers |
| `src/tunnel.rs`, `src/tailnet.rs` | Sharing through Cloudflare and Tailscale |
| `src/room/` | One task per meeting: who is in it, and which picture and voice goes to whom |
| `src/translate/` | Interpreting sessions, and one small file per provider |
| `src/pool.rs` | Which API key gets the next piece of work |
| `src/bot.rs`, `src/mcp.rs` | The doors for bots and AI assistants |
| `src/text.rs` | Chat translation, notes, and speech for agents |
| `web/src/lib/` | Connection, devices and state, without any markup |
| `web/src/ui/` | Svelte components |
| `web/src/locales/` | Text of the app |

**A new provider** implements the `Dialect` trait in `src/translate/mod.rs`. `bridge.rs` is the shortest example.

**A new language for the app** is a copy of `web/src/locales/en.ts`, named after the language code. TypeScript and `pnpm test` report every missing text.

**A new theme** is five colors in `web/src/lib/themes.ts`, two in `web/src/app.css`, a name in each language, and one line in `src/config.rs`. The tests check that white text stays readable on it.

## Before you push

```sh
cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test
cd web && pnpm exec prettier --write . && pnpm check && pnpm test && pnpm exec playwright test
```

`pnpm exec playwright install chromium firefox` downloads the browsers once. Tests start the real server and hold real calls.

When the interface changes, renew the pictures with `pnpm gallery && pnpm readme`. The people in them are not real, see `web/scripts/people`.
