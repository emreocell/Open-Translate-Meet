# Meetings inside your own site

First allow your site on the server. Nobody else can embed it:

```sh
OTM_EMBED_ORIGINS=https://www.example.com
```

Then add two lines to your page:

```html
<script src="https://meet.example.com/embed.js" async></script>
<translate-meeting room="abc-defg-hij" name="Ada" lang="en"></translate-meeting>
```

| Attribute | |
| --- | --- |
| `room` | A room code, or a whole link. A host link makes this visitor the host. |
| `name` | Fills in the visitor's name. They can change it. |
| `lang` | The language they speak and want to hear, such as `tr`. |
| `theme` | `sky`, `dusk`, `forest`, `ember`, `rose` or `graphite`. A visitor can still pick another. |
| `title` | Describes the frame to screen readers. |

Size it like any other element:

```css
translate-meeting { block-size: 80vh; border-radius: 12px; }
```

It tells your page what happens:

```js
const meeting = document.querySelector('translate-meeting')
meeting.addEventListener('joined', () => {})
meeting.addEventListener('left', () => location.assign('/thanks'))
```

Whoever reloads your page is back in the meeting at once, and `joined` comes again.

Create rooms from your backend with the [REST API](BOTS.md#rest). Your page must use HTTPS, because browsers only allow cameras there. If it sends a `Permissions-Policy` header, that has to allow `camera` and `microphone` for the meeting server.

Prefer a plain frame? Add `?embed=1` to the link and set the permissions yourself:

```html
<iframe src="https://meet.example.com/r/abc-defg-hij?embed=1" title="Team meeting"
        allow="camera; microphone; display-capture; autoplay; fullscreen"></iframe>
```
