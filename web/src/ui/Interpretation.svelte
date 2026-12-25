<script lang="ts">
  import { nativeName } from '../lib/languages'
  import Wave from './Wave.svelte'

  // One person speaks, everyone hears their own language. Real sentences, checked by hand.
  const TALKS = [
    {
      en: 'Shall we start with the numbers?',
      tr: 'Rakamlarla başlayalım mı?',
      ja: '数字から始めましょうか？',
      es: '¿Empezamos con los números?',
    },
    {
      en: 'The new version is ready to ship.',
      tr: 'Yeni sürüm yayına hazır.',
      ja: '新しいバージョンはリリースできます。',
      es: 'La nueva versión está lista para salir.',
    },
    {
      en: 'Thank you, see you on Monday!',
      tr: 'Teşekkürler, pazartesi görüşürüz!',
      ja: 'ありがとうございます。月曜日に会いましょう！',
      es: '¡Gracias, nos vemos el lunes!',
    },
  ] as const
  const HEARD = ['tr', 'ja', 'es'] as const

  let at = $state(0)

  $effect(() => {
    if (matchMedia('(prefers-reduced-motion: reduce)').matches) return
    const timer = setInterval(() => {
      if (!document.hidden) at = (at + 1) % TALKS.length
    }, 7000)
    return () => clearInterval(timer)
  })
</script>

<!-- All sentences lie on top of each other, so the boxes keep their size and only words change. -->
{#snippet words(lang: 'en' | (typeof HEARD)[number], order: number)}
  <span class="words" {lang} style:--i={order}>
    {#each TALKS as talk, i (i)}
      <span class={{ now: i === at }}>{talk[lang]}</span>
    {/each}
  </span>
{/snippet}

<figure aria-hidden="true">
  <div class="said card">
    <p class="who">
      <span class="face">A</span>
      Ada
      <span class="lang">{nativeName('en')}</span>
      <span class="wave"><Wave bars={5} /></span>
    </p>
    {@render words('en', 0)}
  </div>
  {#each HEARD as lang, i (lang)}
    <p class="heard card">
      <span class="lang">{nativeName(lang)}</span>
      {@render words(lang, i + 1)}
    </p>
  {/each}
</figure>

<style>
  /* It fills the room that is left, and shows as many lines as fit: the others wrap into a second
     column, out of sight. So it never makes a page scroll. Container queries could hide them too,
     but in Chrome they restart the animations inside whenever anything on the page changes. */
  figure {
    display: flex;
    flex-flow: column wrap;
    gap: 0.5rem 2rem;
    justify-content: center;
    block-size: 100%;
    contain: size;
    overflow-x: clip;
  }
  /* The first thing in a column never wraps. This is that thing, so that the speaker can. */
  figure::before {
    content: '';
    inline-size: 100%;
    margin-block-end: -0.5rem;
  }
  figure > * {
    flex: none;
    inline-size: 100%;
  }
  .said {
    margin-block-end: 0.25rem;
    padding: 1.5rem 1.625rem 1.75rem;
    border-radius: var(--radius-l) var(--radius-l) var(--radius-l) 0.375rem;
  }
  .who {
    display: flex;
    align-items: center;
    gap: 0.625rem;
    font-weight: 560;
    font-size: 0.9375rem;
  }
  .lang {
    color: var(--text-soft);
    font-weight: 440;
  }
  .face {
    display: grid;
    place-items: center;
    inline-size: 1.875rem;
    aspect-ratio: 1;
    border-radius: 50%;
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 700;
    font-size: 0.875rem;
  }
  .wave {
    display: flex;
    margin-inline-start: auto;
    color: var(--accent-text);
    font-size: 1.375rem;
  }
  .words {
    display: grid;
  }
  .words > span {
    grid-area: 1 / 1;
    opacity: 0;
  }
  .words > .now {
    opacity: 1;
  }
  .said .words {
    margin-block-start: 0.875rem;
    font-size: clamp(1.375rem, 1.1rem + 1vw, 1.75rem);
    font-weight: 560;
    line-height: 1.22;
    letter-spacing: -0.01em;
    text-wrap: balance;
  }
  .heard {
    display: grid;
    grid-template-columns: 5.25rem 1fr;
    align-items: baseline;
    gap: 0.75rem;
    inline-size: calc(100% - 1.75rem);
    margin-inline-start: 1.75rem;
    padding: 0.8125rem 1.125rem;
    border-radius: var(--radius);
  }
  .heard .lang {
    font-size: 0.875rem;
  }
  @media (width < 34rem) {
    .said {
      padding: 1.125rem 1.25rem 1.25rem;
    }
    .said .words {
      margin-block-start: 0.625rem;
      font-size: 1.25rem;
    }
    .heard {
      grid-template-columns: 4rem 1fr;
      gap: 0.5rem;
      padding: 0.6875rem 1rem;
      font-size: 0.9375rem;
    }
  }
  /* The old sentence leaves before the new one comes, first the speaker's, then the others. */
  @media (prefers-reduced-motion: no-preference) {
    .words > span {
      transition: opacity 300ms ease-in;
    }
    .words > .now {
      transition: opacity 500ms calc(350ms + var(--i) * 180ms) ease-out;
    }
  }
</style>
