// Puts a meeting into any page:
//
//   <script src="https://meet.example.com/embed.js" async></script>
//   <translate-meeting room="abc-defg-hij" name="Ada" lang="en"></translate-meeting>
//
// The server has to allow your site first: OTM_EMBED_ORIGINS=https://your-site.example
// Events on the element: "joined" and "left". See docs/EMBEDDING.md.
;(() => {
  const server = new URL(document.currentScript.src).origin

  class TranslateMeeting extends HTMLElement {
    static observedAttributes = ['room', 'name', 'lang', 'theme']
    #frame = null
    #listen = (event) => {
      if (event.source !== this.#frame?.contentWindow || event.origin !== server) return
      const { source, event: name, ...detail } = event.data ?? {}
      if (source !== 'open-translate-meet') return
      this.dispatchEvent(new CustomEvent(name, { detail, bubbles: true }))
    }

    connectedCallback() {
      addEventListener('message', this.#listen)
      const root = this.shadowRoot ?? this.attachShadow({ mode: 'open' })
      root.innerHTML = `<style>
        :host { display: block; block-size: 40rem; }
        :host([hidden]) { display: none; }
        iframe { display: block; inline-size: 100%; block-size: 100%; border: 0; border-radius: inherit; }
      </style>`
      this.#frame = document.createElement('iframe')
      this.#frame.title = this.getAttribute('title') ?? 'Meeting'
      this.#frame.allow = [
        'camera',
        'microphone',
        'display-capture',
        'autoplay',
        'fullscreen',
        'screen-wake-lock',
        'clipboard-write',
        'speaker-selection',
      ]
        .map((feature) => `${feature} ${server}`)
        .join('; ')
      this.#load()
      root.append(this.#frame)
    }

    disconnectedCallback() {
      removeEventListener('message', this.#listen)
      this.#frame?.remove()
      this.#frame = null
    }

    attributeChangedCallback(_, before, after) {
      if (this.#frame && before !== after) this.#load()
    }

    #load() {
      const room = this.getAttribute('room')
      if (!room) return this.#frame.removeAttribute('src')
      // A code, or a whole link. A host link keeps its key, which sits behind the #.
      const url = new URL(room.includes('/') ? room : `/r/${encodeURIComponent(room)}`, server)
      if (url.origin !== server)
        return console.error('translate-meeting: that link is not from', server)
      url.searchParams.set('embed', '1')
      for (const key of ['name', 'lang', 'theme']) {
        const value = this.getAttribute(key)
        if (value) url.searchParams.set(key, value)
      }
      this.#frame.src = url
    }
  }

  if (!customElements.get('translate-meeting')) {
    customElements.define('translate-meeting', TranslateMeeting)
  }
})()
