<script lang="ts">
  import { Pause, Play } from '@lucide/svelte'
  import { flagOf } from '../lib/flags'
  import { i18n } from '../lib/i18n.svelte'
  import { languageName, sameLanguage, shortCode } from '../lib/languages'
  import Wave from './Wave.svelte'

  // Four people who do not exist (see NOTICE) talk, each in their own language. The caption below
  // is in the language of whoever looks at the page, like in a real meeting.
  const faces = import.meta.glob<string>('../assets/people/*.webp', {
    eager: true,
    query: '?url',
    import: 'default',
  })
  const face = (id: string, mood: 'listening' | 'speaking') =>
    faces[`../assets/people/${id}-${mood}.webp`]
  const PEOPLE = [
    {
      id: 'maya',
      name: 'Maya',
      lang: 'en',
      said: 'The new version is ready. Shall we ship it on Monday?',
    },
    {
      id: 'kenji',
      name: 'Kenji',
      lang: 'ja',
      said: '月曜日で大丈夫です。リリースノートは私が書きます。',
    },
    {
      id: 'lucia',
      name: 'Lucía',
      lang: 'es',
      said: 'Perfecto. Yo aviso a los clientes por la mañana.',
    },
    {
      id: 'deniz',
      name: 'Deniz',
      lang: 'tr',
      said: 'Harika, o zaman anlaştık. Teşekkürler!',
    },
  ] as const

  let at = $state(0)
  let playing = $state(!matchMedia('(prefers-reduced-motion: reduce)').matches)

  $effect(() => {
    if (!playing) return
    const timer = setInterval(() => {
      if (!document.hidden) at = (at + 1) % PEOPLE.length
    }, 4800)
    return () => clearInterval(timer)
  })
</script>

<figure class={['card', { playing }]}>
  <div class="people" aria-hidden="true">
    {#each PEOPLE as person, i (person.id)}
      {const foreign = $derived(!sameLanguage(person.lang, i18n.lang))}
      <div class={['person', { now: i === at }]}>
        <img src={face(person.id, 'listening')} alt="" width="800" height="450" />
        <img class="talk" src={face(person.id, 'speaking')} alt="" width="800" height="450" />
        <p class="tag">
          <img src={flagOf(person.lang)} alt="" width="20" height="20" />
          <span>{person.name}</span>
          {#if foreign}
            <small>{shortCode(person.lang)} → {shortCode(i18n.lang)}</small>
          {/if}
        </p>
        <span class="wave"><Wave bars={5} on={playing && i === at} /></span>
      </div>
    {/each}
  </div>
  <figcaption>
    <!-- All sentences lie on top of each other, so the box keeps its size. -->
    <div class="lines" aria-hidden="true">
      {#each PEOPLE as person, i (person.id)}
        {const foreign = $derived(!sameLanguage(person.lang, i18n.lang))}
        <div class={{ now: i === at }}>
          <p class="said" lang={person.lang} dir="ltr">
            <b>{person.name}</b>
            {foreign ? person.said : languageName(person.lang, i18n.lang)}
          </p>
          <p class="heard">{foreign ? i18n.m.demo[person.id] : person.said}</p>
        </div>
      {/each}
    </div>
    <button
      type="button"
      class="icon-button"
      aria-label={playing ? i18n.m.demo.pause : i18n.m.demo.play}
      data-tip={playing ? i18n.m.demo.pause : i18n.m.demo.play}
      onclick={() => (playing = !playing)}
    >
      {#if playing}<Pause size={18} />{:else}<Play size={18} />{/if}
    </button>
  </figcaption>
</figure>

<style>
  /* It sits in a container with a known size and takes the largest shape that fits in there. */
  figure {
    --caption: 5.75rem;
    --pad: 0.625rem;
    color-scheme: dark;
    display: grid;
    gap: var(--pad);
    inline-size: min(100cqi, (100cqb - var(--caption) - 3 * var(--pad)) * 1.36);
    padding: var(--pad);
    border-radius: var(--radius-l);
  }
  .people {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--pad);
  }
  .person {
    position: relative;
    aspect-ratio: 4 / 3;
    overflow: hidden;
    border-radius: calc(var(--radius-l) - var(--pad));
    background: var(--fill);
  }
  .person > img {
    position: absolute;
    inset: 0;
    inline-size: 100%;
    block-size: 100%;
    object-fit: cover;
  }
  .talk {
    opacity: 0;
  }
  .now .talk {
    opacity: 1;
  }
  .person::after {
    content: '';
    position: absolute;
    inset: 0;
    border: 3px solid var(--glow);
    border-radius: inherit;
    opacity: 0;
    transition: opacity 250ms;
  }
  .person.now::after {
    opacity: 1;
  }
  .tag {
    position: absolute;
    inset-block-start: 0.5rem;
    inset-inline-start: 0.5rem;
    display: flex;
    align-items: center;
    gap: 0.4375rem;
    max-inline-size: calc(100% - 1rem);
    padding: 0.25rem 0.625rem 0.25rem 0.3125rem;
    border-radius: var(--round);
    background: oklch(0.16 0.01 262 / 0.72);
    color: white;
    font-size: 0.875rem;
    font-weight: 600;
    line-height: 1.25rem;
    white-space: nowrap;
  }
  .tag img {
    flex: none;
  }
  .tag small {
    padding: 0.0625rem 0.4375rem;
    border-radius: var(--round);
    background: oklch(1 0 0 / 0.2);
    font-size: 0.75rem;
    transition:
      background 250ms,
      color 250ms;
  }
  .now .tag small {
    background: var(--glow);
    color: var(--on-glow);
  }
  .wave {
    position: absolute;
    inset-block-end: 0.625rem;
    inset-inline-end: 0.625rem;
    display: grid;
    place-items: center;
    inline-size: 2rem;
    aspect-ratio: 1;
    border-radius: 50%;
    background: var(--glow);
    color: var(--on-glow);
    font-size: 0.9375rem;
    opacity: 0;
    transition: opacity 250ms;
  }
  .now .wave {
    opacity: 1;
  }
  figcaption {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    block-size: var(--caption);
    padding-inline: 0.875rem 0.5rem;
  }
  .lines {
    flex: 1;
    display: grid;
    align-items: center;
    min-inline-size: 0;
  }
  .lines > div {
    grid-area: 1 / 1;
    display: grid;
    gap: 0.25rem;
    min-inline-size: 0;
    opacity: 0;
  }
  .lines > .now {
    opacity: 1;
  }
  .said {
    overflow: hidden;
    color: var(--text-soft);
    font-size: 0.875rem;
    text-align: start;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .said b {
    margin-inline-end: 0.375rem;
    color: var(--glow);
    font-weight: 650;
  }
  .heard {
    font-size: clamp(1.0625rem, 0.75rem + 1.1cqi, 1.4375rem);
    font-weight: 600;
    line-height: 1.3;
    letter-spacing: -0.01em;
    text-wrap: balance;
  }
  /* Wider than high, like under the form on a phone: everybody in one row. */
  @container (aspect-ratio > 1.45) or ((width < 30rem) and (aspect-ratio > 1.05)) {
    figure {
      --caption: 4.25rem;
      --pad: 0.4375rem;
      inline-size: min(100cqi, (100cqb - var(--caption) - 3 * var(--pad)) * 4);
    }
    .people {
      grid-template-columns: repeat(4, 1fr);
    }
    .person {
      aspect-ratio: 1;
    }
    .tag {
      inset: auto 0.25rem 0.25rem;
      justify-content: center;
      max-inline-size: none;
      padding: 0.1875rem 0.375rem 0.1875rem 0.1875rem;
      font-size: 0.75rem;
    }
    .tag img {
      inline-size: 1rem;
      block-size: 1rem;
    }
    .tag small {
      display: none;
    }
    /* Not "display: none": Chrome would then start the bars again with every frame that anything else
       on the page moves, even while this rule does not apply. */
    .wave {
      visibility: hidden;
    }
    .heard {
      font-size: 0.9375rem;
    }
    .said {
      font-size: 0.8125rem;
    }
  }
  @container (aspect-ratio > 1.45) and (height < 9.5rem) {
    figure {
      visibility: hidden;
      block-size: 0;
      padding: 0;
      border: 0;
      overflow: hidden;
    }
  }
  @media (prefers-reduced-motion: no-preference) {
    /* A mouth opens and closes, never in a steady beat. */
    .playing .now .talk {
      animation: talk 2.3s steps(1) infinite;
    }
    .lines > div {
      transition: opacity 200ms ease-in;
    }
    .lines > .now {
      transition: opacity 400ms 250ms ease-out;
    }
  }
  @keyframes talk {
    0%,
    22%,
    38%,
    66%,
    80% {
      opacity: 1;
    }
    14%,
    31%,
    56%,
    74%,
    95% {
      opacity: 0;
    }
  }
</style>
