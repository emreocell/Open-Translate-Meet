# Changelog

## Unreleased

- A new start page: an example meeting with four people, in the language of whoever looks at it.
- The app speaks 13 languages. New are Arabic, Bengali, Chinese, French, German, Hindi, Indonesian, Japanese, Portuguese, Russian and Spanish.
- Lists of languages show flags.
- Meetings share the interpreters. When none is left, the meeting that holds the most gives one to a meeting that needs it.
- A key that breaks under too much work gets less of it afterwards.
- `GEMINI_PAID_API_KEY` holds paid keys, which step in after the free ones, and `OTM_PAID_ONLY_IN=EEA` keeps free keys away from countries where Google does not allow them.
- Gemini keys can be added and removed while meetings run, over `/api/admin` with `OTM_ADMIN_KEY`.
- `OTM_BOOKING_URL` puts a button on the start page that leads to your booking page.
- A long name of a microphone or speaker no longer makes the sound settings wider than a phone.

New in meetings:

- Hosts can list names and terms that the interpreter, the chat and the notes should get right. `OTM_GLOSSARY` and `OTM_GLOSSARY_FILE` set a list for every meeting, and the API and MCP take one too. Adapters get `glossary` and `names`.
- Blur your background, or replace it with a still, an animated scene or your own picture. It all happens on your device. If a background stops working, the camera turns off instead of showing your room.
- Send pictures and files in the chat: with the button, by pasting or by dropping them. They stay in memory and go with their message or the meeting. Hosts can turn files off for guests, and `OTM_FILES_MB` sets the limit of the server.
- Get the notes, the transcript and the chat of a meeting by mail, after you proved with a code that the address is yours. Needs a mail account in `OTM_SMTP_URL` and `OTM_MAIL_FROM`. Guests who leave early only get what was said until then.
- Recordings lie on the disk while they run, so they survive a crash, a reload and a full disk, and players can jump in them.
- The last page has everything to take along: transcript, notes, chat and recording.
- Reloading the page brings you straight back to the meeting, with the same name, language, microphone and camera. A second tab still joins as another person.
- The mini window works on phones and in Safari too, and is offered where the browser does not open it by itself.
- Links to a server show a picture and a description. `robots.txt`, `sitemap.xml` and `llms.txt` tell search engines and AIs what it is. Meeting pages stay out of search engines, and unknown addresses answer 404.

Safer and steadier:

- One visitor can no longer use up translations, flood a meeting, fill the door or lock others out with wrong passwords.
- An AI that a host removes or blocks is disconnected and hears nothing more.
- Hosts always get into their own meeting, also when it is full.
- Rooms nobody entered go after an hour, unless they were made with a key. `OTM_API_KEY` can now create rooms over REST.
- After somebody who needs paid keys was in a meeting, free keys stay out of it until it is over.
- Interpreters recover when all keys had trouble, translate short push-to-talk sentences at once and survive a change of provider. Two that start at the same moment no longer take the same key.
- People who join later see which interpreters already work.
- Others see at once when somebody closes the page.
- Transcript and chat survive lost connections and stay out of the next meeting. Messages that could not be sent stay in the box.
- A password that was set at the last moment is asked for.
- New notes open where you can read them, and notices about messages leave when you open the chat.
- Recordings respect whom you muted or turned down, and begin with people instead of initials.
- Opening a panel or a menu takes the keyboard there, and closing it brings it back. The arrow key opens a menu also right after it closed. Small text in the Sky theme is easier to read.

## 1.0.0

A new program under the old name. Nothing of the PHP version is left in it.

- One Rust binary with the web app inside. LiveKit, PHP, Composer and FFmpeg are no longer needed.
- Its own media server, with simulcast, screen sharing, and TCP for networks that block UDP.
- Speech is interpreted on the server, once per language instead of once per listener.
- Gemini, OpenAI, any OpenAI-compatible text model, and a bridge for your own speech model.
- Several API keys share the work. When one is used up or slow, the next one or another provider takes over.
- An MCP server and a WebSocket for AI agents and voice bots. Agents hear a sentence about a second after it ends, keep listening while they speak, stop when somebody talks over them, and write in the chat when no voice is available.
- An AI can look at a camera or a shared screen: one picture, when somebody asks for it and the person allows it.
- `otm --tunnel` shares a meeting from your own computer, through a free Cloudflare Tunnel, and `otm --tailscale` with your own devices.
- A mini window shows who speaks, or the shared screen, while you work in another tab.
- Hosts can record a meeting as a video file, with the shared screen, captions and the interpreter's voice. It is made in their browser and stays on their computer.
- Hosts can mute, stop cameras and shared screens, remove and block people, choose co-hosts, and decide what guests may use.
- Any picture gets large with one tap, on your own screen only. A host can put one in front for everybody. Automatic, grid and speaker view, full screen, and a corner picture that goes where you drag it.
- Phones change between the front and the back camera, also in the middle of a meeting.
- A weak connection is noticed and explained, with a switch that saves data. Whoever talks while muted gets a hint.
- Push to talk and other keyboard shortcuts. Press `?` to see them.
- A QR code brings a phone into the very meeting that is on the screen.
- A new interface, in English and Turkish, with six themes, light and dark.
- HTTPS with a certificate from Let's Encrypt, by naming a domain.

Not carried over: booking with calendars and email, attachments in the chat, the administration panel, transcripts kept on the server, and ten of the twelve interface languages. The old code stays on the branch `legacy-php`.
