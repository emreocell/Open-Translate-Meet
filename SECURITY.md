# Security

Please report problems in private, through [a security advisory](https://github.com/emreocell/Open-Translate-Meet/security/advisories/new). Do not open an issue. Fixes go into the newest release.

## What to know when you run a server

- **Media is encrypted on the way, not end to end.** Browsers and server use DTLS-SRTP. The server decrypts speech, because it has to pass it to the interpreter. Whoever runs the server could listen.
- **Speech goes to your provider.** With Gemini or OpenAI, what people say is sent to them while somebody listens to a translation or has captions on. Tell your guests. With the bridge you can keep it on your own machines.
- **AI guests see no video.** They can ask for one picture of a camera or a shared screen. The person decides in their own browser, everybody is told, and the server does not keep the picture. It then goes to the company behind that AI.
- **A room link is an invitation.** Codes are random, and guessing is slowed down. Add a password or the lobby when that is not enough.
- **A host link is a key.** It sits behind the `#`, so browsers do not send it to servers or into logs. Do not share it.
- **Words leave by mail only when somebody asks.** With a [mail account](docs/CONFIGURATION.md#notes-and-transcript-by-mail), everybody in a meeting can have its notes, transcript and chat sent to an address they proved with a code. The others are not told, like when somebody saves the transcript. Somebody a host removes gets no mail. Addresses are only in memory, are shown to nobody else and never reach a log. Your mail provider sees the mails.
- **Set `OTM_CREATE_KEY` on a public server.** Otherwise strangers can hold meetings on your bill.
- **A tunnel makes your computer a public server.** `otm --tunnel` is open to everyone who learns the address, until you stop it. Audio and video go straight to your router, so guests see your public address.
- **`otm --tailscale` is open to your Tailscale network.** Everyone in it, or everyone your access rules allow, can start meetings.
- **`OTM_API_KEY` opens every room.** Give agents a key made inside the meeting instead.

## Limits

They keep one visitor from taking the server away from the others. Normal meetings, also large ones, never notice them. An IPv6 network (`/64`) counts as one address.

- **Text models**: one address can have about 300 chat messages translated at once and then 2 per second, one meeting twice that, counted once per language. What is over that arrives untranslated. Notes count as well, and each person can ask three times and then once a minute.
- **Messages**: a connection that sends more than 200 at once and then 20 per second is closed. Reactions, raised hands and new names have smaller limits, and what is too much is dropped.
- **Passwords**: after 20 wrong ones, an address gets one more try every 10 seconds.
- **Mail**: a code is valid for 10 minutes and 5 tries. One person gets 3 codes and then one every 2 minutes, one visitor 15 an hour, one address 3 an hour, one meeting 30 in all and mails for 10 addresses. The server sends at most `OTM_MAIL_PER_DAY` mails (200). Codes come in a mail that is the same for everybody, without a word that somebody in a meeting chose. The app never tells whether an address exists.
- **The door**: 100 people can wait at a time, and 20 from one address.
