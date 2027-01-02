# Configuration

Every setting is optional. Without any, `otm` serves meetings on <http://localhost:8080>, without translation.

A setting can come from three places. The first one that has it wins:

1. the command line: `otm --media-port 5000`
2. the environment: `OTM_MEDIA_PORT=5000`
3. the file `otm.env` in the current folder, or the file named by `OTM_CONFIG`

`otm setup` asks three or four questions and writes `otm.env`. `otm --help` lists everything below.

## Translation

| Setting | Default | |
| --- | --- | --- |
| `GEMINI_API_KEY` | | Key from [Google AI Studio](https://aistudio.google.com/apikey). Enough for everything. Several, separated by commas, [share the work](PROVIDERS.md#several-keys). |
| `GEMINI_PAID_API_KEY` | | Keys of Gemini projects with billing. They help out when the free ones are used up. See [Free and paid keys](PROVIDERS.md#free-and-paid-gemini-keys). |
| `OTM_PAID_ONLY_IN` | | Countries whose people never use a free key, such as `DE,FR`, or `EEA`. For public servers behind Cloudflare. |
| `OPENAI_API_KEY` | | Used without a Gemini key, and as a backup next to one. Can be several too. |
| `OTM_SPEECH` | from the keys | Who interprets speech: `gemini`, `openai`, `bridge` or `none`. In a list like `openai,gemini` the next one steps in when the first cannot. |
| `OTM_SPEECH_MODEL` | per provider | See [PROVIDERS.md](PROVIDERS.md). |
| `OTM_SPEECH_URL` | per provider | WebSocket address. Required for `bridge`. |
| `OTM_SPEECH_KEY` | the key above | Only when it differs. |
| `OTM_SPEECH_VOICE` | the speaker's own | A prebuilt Gemini voice for everyone instead. AI agents use it too, or else `Kore`. |
| `OTM_VOICE_MODEL` | `gemini-4-live` | The Gemini Live model that reads aloud what AI agents say. |
| `OTM_TEXT` | from the keys | Who translates chat and writes notes: `gemini`, `openai` or `none`, or a list. |
| `OTM_TEXT_MODEL` | per provider | |
| `OTM_TEXT_URL` | per provider | Any OpenAI-compatible address, such as `http://localhost:11434/v1` for Ollama. |
| `OTM_TEXT_KEY` | the key above | Only when it differs. |
| `OTM_GLOSSARY` | | [Names and terms](PROVIDERS.md#names-and-terms) for every meeting, separated by commas: `Webioo, sprint = tr: koşu`. |
| `OTM_GLOSSARY_FILE` | | A text file with more of them, one per line. Read when `otm` starts. |
| `OTM_MAX_SESSIONS` | `32` | Interpreters at work at the same time, over all rooms, [shared fairly](PROVIDERS.md#several-meetings-at-once). **This caps what you spend.** |

## Network

| Setting | Default | |
| --- | --- | --- |
| `OTM_LISTEN` | `0.0.0.0:8080` | Address of the web app. Not used with `OTM_DOMAIN`. |
| `OTM_MEDIA_PORT` | `3478` | Audio and video, UDP and TCP on the same number. |
| `OTM_PUBLIC_IP` | found | Address browsers reach the server on. Needed behind NAT when there is no domain. |
| `OTM_DOMAIN` | | Turns on HTTPS on port 443 with a certificate from Let's Encrypt. |
| `OTM_ACME_EMAIL` | | Contact address for Let's Encrypt. |
| `OTM_ACME_DIRECTORY` | Let's Encrypt | Another certificate authority that speaks ACME. |
| `OTM_ACME_ROOT` | | Its root certificate as a PEM file, when it is a private one. |
| `OTM_SELF_SIGNED` | `false` | HTTPS with a certificate made on the spot, for phones on your own network. |
| `OTM_TUNNEL` | `false` | `otm --tunnel` shares this server through a free Cloudflare Tunnel. See [Deployment](DEPLOYMENT.md#from-your-own-computer). |
| `OTM_TUNNEL_TOKEN` | | Token of your own Cloudflare Tunnel, for an address that stays the same. |
| `OTM_TAILSCALE` | `false` | `otm --tailscale` gives the server an HTTPS address in your own Tailscale network. See [Deployment](DEPLOYMENT.md#on-your-tailscale-network). |
| `OTM_STUN` | with a tunnel | STUN server that finds a way for audio and video through a home router, such as `stun.cloudflare.com:3478`. |
| `OTM_TRUST_PROXY` | `false` | Read visitor addresses from `X-Forwarded-For`. Only behind your own proxy, and needed there: without it all visitors share one address and [its limits](../SECURITY.md#limits). |

## Meetings and access

| Setting | Default | |
| --- | --- | --- |
| `OTM_CREATE_KEY` | | Passphrase for starting a meeting. Guests with a link never need it. |
| `OTM_API_KEY` | | Master key for the API, MCP and bots. Keys made inside a meeting work without it. |
| `OTM_ADMIN_KEY` | | Turns on [`/api/admin`](#keys-while-the-server-runs), which shows how busy the server is and changes its Gemini keys. |
| `OTM_BOOKING_URL` | | Page where people can book a meeting with you. Puts a button on the start page. |
| `OTM_EMBED_ORIGINS` | | Sites that may embed meetings, separated by commas. |
| `OTM_MAX_PARTICIPANTS` | `50` | People in one room. Hosts always get in, and people who wait at the door do not count. |
| `OTM_FILES_MB` | `200` | Memory for files that people send in chats, for all meetings together. `0` turns files off. See [below](#files-in-the-chat). |
| `OTM_ROOM_TTL_HOURS` | `72` | How long an empty room stays available. One that nobody ever entered goes after an hour, unless it was made with `OTM_CREATE_KEY` or `OTM_API_KEY`. |
| `OTM_BRAND` | `Open Translate Meet` | Name shown in the app. |
| `OTM_THEME` | `sky` | Colors for people who have not picked any: `sky`, `dusk`, `forest`, `ember`, `rose` or `graphite`. |
| `OTM_DATA_DIR` | `data` | Certificates and the list of rooms. |

`OTM_LOG` sets what is logged, for example `OTM_LOG=otm=debug`.

## Notes and transcript by mail

With a mail account, people can ask in a meeting to get its notes, transcript and chat by mail when it is over. Without one the app does not offer it.

| Variable | Default | |
| --- | --- | --- |
| `OTM_SMTP_URL` | | The account: `smtps://user:password@mail.example.com` (port 465) or `smtp://user:password@mail.example.com:587`, which has to offer STARTTLS. Special characters are written like in a web address: `%40` for `@`, `%23` for `#`, `%2F` for `/`. |
| `OTM_MAIL_FROM` | | Sender of the mails, such as `meet@example.com`. People see the name from `OTM_BRAND`. |
| `OTM_MAIL_PER_DAY` | `200` | Mails that may leave within 24 hours, codes included. Stay below what your mail account allows. It starts again when the server does. |

- Everybody proves with a code that the address is theirs, so nobody can send mail to others. [Security](../SECURITY.md#limits) lists the limits.
- The log says at the start whether the mail server answers, and later when a mail could not leave. It never shows addresses or what a mail says.
- A connection without encryption only works to a mail server on the same computer (`localhost`).
- Mails come from your domain. Set up SPF and DKIM there, or they end up in spam.
- Notes are written once per language, by the [text model](#translation) and within its limits. When that fails, the mail comes with the transcript and says so.
- Guests who leave early and do not come back get what was said until they left. Hosts get everything.
- A meeting is over when the host ends it, or a minute after the last person left. A mail that cannot leave is tried again three times within about five minutes, and is then lost.
- When the server stops, running meetings get their mail without notes. It has about seven seconds for that, so a slow mail server can lose some. After a crash none are left.

## Keys while the server runs

With `OTM_ADMIN_KEY` set, send it as `Authorization: Bearer ...`:

| Request | |
| --- | --- |
| `GET /api/admin` | How many people are in each meeting, and how each Gemini key does. Of a key you only see the last four characters. |
| `POST /api/admin/keys` | Adds a key: `{"key": "...", "paid": false}`. |
| `DELETE /api/admin/keys/{id}` | Removes the key with this `id` from the list above. |

Meetings go on, and the next words use the new keys. After the first change the keys live in `data/keys.json`, and those in the settings no longer count. Delete that file and restart to go back to them.

## Files in the chat

People can send pictures, PDFs, Office documents, text, and short sound or video files. A file is at most 10 MB and a meeting holds 50 MB. All of them together stay under `OTM_FILES_MB`. When it is full, people are told so, and the files that are there stay until somebody deletes a message or the meeting is over.

The files are in the memory of the server, so choose a limit it can spare. The default fits a server with 1 GB. With 512 MB, take `50`. Hosts can also turn files off for the guests of a meeting. What gets through and what does not is in [SECURITY.md](../SECURITY.md#files-in-the-chat).

Behind a web server of your own, it has to let [requests of 10 MB](DEPLOYMENT.md#behind-your-own-web-server) through.

## What is stored

`data/rooms.json` holds each room's name, settings, names and terms, and hashed keys, so links survive a restart. Chat, its files, captions and transcripts live in memory. They are gone a minute after the last person left, or when the server stops. So are mail addresses, which are forgotten once their mail has left. Audio and video are never written anywhere.

A recording is made by the browser of the host who starts it and stays on that computer. While it runs, it is kept in the storage that the browser gives this site, so that a crash does not lose it. What was not saved is offered again on the next visit. A visit after seven days deletes it.
