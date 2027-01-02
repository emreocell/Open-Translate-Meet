# Security

Please report problems in private, through [a security advisory](https://github.com/emreocell/Open-Translate-Meet/security/advisories/new). Do not open an issue. Fixes go into the newest release.

## What to know when you run a server

- **Media is encrypted on the way, not end to end.** Browsers and server use DTLS-SRTP. The server decrypts speech, because it has to pass it to the interpreter. Whoever runs the server could listen.
- **Speech goes to your provider.** With Gemini or OpenAI, what people say is sent to them while somebody listens to a translation or has captions on. So are the names of the people in the meeting and its list of names and terms. Tell your guests. With the bridge you can keep it on your own machines.
- **AI guests see no video.** They can ask for one picture of a camera or a shared screen. The person decides in their own browser, everybody is told, and the server does not keep the picture. It then goes to the company behind that AI.
- **A room link is an invitation.** Codes are random, and guessing is slowed down. Add a password or the lobby when that is not enough.
- **A host link is a key.** It sits behind the `#`, so browsers do not send it to servers or into logs. Do not share it.
- **Words leave by mail only when somebody asks.** With a [mail account](docs/CONFIGURATION.md#notes-and-transcript-by-mail), everybody in a meeting can have its notes, transcript and chat sent to an address they proved with a code. The others are not told, like when somebody saves the transcript. Guests who leave early get what was said until then, hosts get everything, and somebody a host removes gets no mail. Addresses are only in memory, are shown to nobody else and never reach a log. Your mail provider sees the mails.
- **Set `OTM_CREATE_KEY` on a public server.** Otherwise strangers can hold meetings on your bill.
- **A tunnel makes your computer a public server.** `otm --tunnel` is open to everyone who learns the address, until you stop it. Audio and video go straight to your router, so guests see your public address.
- **`otm --tailscale` is open to your Tailscale network.** Everyone in it, or everyone your access rules allow, can start meetings.
- **`OTM_API_KEY` opens every room.** Give agents a key made inside the meeting instead.

## Files in the chat

**There is no virus scanner.** What the server does instead:

- **Only some kinds get through**: PNG, JPEG, WebP and GIF pictures, PDF, plain text, CSV, Markdown, Word, Excel, PowerPoint and OpenDocument files, MP3, M4A, MP4 and WebM. The content decides, and the ending has to fit it. Programs, scripts, web pages, SVG, archives and disk images are refused, also under another name.
- **Office documents with macros** or embedded objects are refused. The server reads only the list of what is in the package and never unpacks it.
- **Names** lose folders, invisible characters, and characters that turn the direction of text, so none can pretend to be something else.
- **Only people in the meeting** can send and open files, with a key that the server gives them with their seat. Whoever is removed or leaves loses it at once, also in the middle of a transfer. People at the door have none.
- **Nothing runs in the browser.** Every file is sent for saving, never for showing. The app shows pictures from memory, and nothing else.
- **Nothing touches the disk.** A file is gone with its message, or with the meeting. Neither its name nor its content is logged, and AI providers and agents never get the content. Agents learn name, kind and size.
- **Browsers make pictures smaller before they send them.** That removes where and with which device they were taken. GIFs go out as they are, and so does whatever another program sends.

What is left: a PDF or an Office document can hold links that lead to harm, load something from the internet when it is opened, or use a mistake in the program that opens it. A list can hold formulas. So the app tells people to open only what they expect. Hosts can turn files off for guests, and `OTM_FILES_MB=0` does it for the whole server.

## Limits

They keep one visitor from taking the server away from the others. Normal meetings, also large ones, never notice them. An IPv6 network (`/64`) counts as one address.

- **Text models**: one address can have about 300 chat messages translated at once and then 2 per second, one meeting twice that, counted once per language. What is over that arrives untranslated. Notes count as well, and each person can ask three times and then once a minute.
- **Messages**: a connection that sends more than 200 at once and then 20 per second is closed. Reactions, raised hands and new names have smaller limits, and what is too much is dropped.
- **Files**: 10 MB each, 50 MB in one meeting, 50 MB from one address, and `OTM_FILES_MB` for the whole server. Each person can send 10 and then 10 a minute, 3 of them side by side, and one address 60 a minute. A transfer that stands still for 20 seconds ends, and so does one that takes longer than 30 seconds plus 1 second for each 32 KB. One address can fetch 600 files a minute, and 2 GB and then 1 MB per second.
- **Passwords**: after 20 wrong ones, an address gets one more try every 10 seconds.
- **Mail**: a code is valid for 10 minutes and 5 tries. One person gets 3 codes and then one every 2 minutes, one visitor 15 an hour, one address 3 an hour, one meeting 30 in all and mails for 10 addresses. The server sends at most `OTM_MAIL_PER_DAY` mails (200). Codes come in a mail that is the same for everybody, without a word that somebody in a meeting chose. The app never tells whether an address exists.
- **The door**: 100 people can wait at a time, and 20 from one address.
