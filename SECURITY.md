# Security

Please report problems in private, through [a security advisory](https://github.com/emreocell/Open-Translate-Meet/security/advisories/new). Do not open an issue. Fixes go into the newest release.

## What to know when you run a server

- **Media is encrypted on the way, not end to end.** Browsers and server use DTLS-SRTP. The server decrypts speech, because it has to pass it to the interpreter. Whoever runs the server could listen.
- **Speech goes to your provider.** With Gemini or OpenAI, what people say is sent to them while somebody listens to a translation or has captions on. So are the names of the people in the meeting and its list of names and terms. Tell your guests. With the bridge you can keep it on your own machines.
- **AI guests see no video.** They can ask for one picture of a camera or a shared screen. The person decides in their own browser, everybody is told, and the server does not keep the picture. It then goes to the company behind that AI.
- **A room link is an invitation.** Codes are random, and guessing is slowed down. Add a password or the lobby when that is not enough.
- **A host link is a key.** It sits behind the `#`, so browsers do not send it to servers or into logs. Do not share it.
- **Set `OTM_CREATE_KEY` on a public server.** Otherwise strangers can hold meetings on your bill.
- **A tunnel makes your computer a public server.** `otm --tunnel` is open to everyone who learns the address, until you stop it. Audio and video go straight to your router, so guests see your public address.
- **`otm --tailscale` is open to your Tailscale network.** Everyone in it, or everyone your access rules allow, can start meetings.
- **`OTM_API_KEY` opens every room.** Give agents a key made inside the meeting instead.

## Limits

They keep one visitor from taking the server away from the others. Normal meetings, also large ones, never notice them. An IPv6 network (`/64`) counts as one address.

- **Text models**: one address can have about 300 chat messages translated at once and then 2 per second, one meeting twice that, counted once per language. What is over that arrives untranslated. Notes count as well, and each person can ask three times and then once a minute.
- **Messages**: a connection that sends more than 200 at once and then 20 per second is closed. Reactions, raised hands and new names have smaller limits, and what is too much is dropped.
- **Passwords**: after 20 wrong ones, an address gets one more try every 10 seconds.
- **The door**: 100 people can wait at a time, and 20 from one address.
