<script lang="ts">
  import { i18n } from '../lib/i18n.svelte'
  import { cap } from '../lib/keys'
  import Dialog from './Dialog.svelte'

  let { open = $bindable(false) }: { open: boolean } = $props()

  const groups = $derived.by(() => {
    const { shortcutGroups: title, shortcutNames: name, keyNames: key } = i18n.m
    return [
      {
        title: title.talk,
        rows: [
          { name: name.talk, keys: [key.space] },
          { name: name.mic, keys: [cap('Ctrl'), 'D'] },
          { name: name.camera, keys: [cap('Ctrl'), 'E'] },
        ],
      },
      {
        title: title.meeting,
        rows: [
          { name: name.hand, keys: [cap('Alt'), 'H'] },
          { name: name.chat, keys: [cap('Alt'), 'C'] },
          { name: name.people, keys: [cap('Alt'), 'P'] },
          { name: i18n.m.view, keys: ['V'] },
          { name: name.help, keys: ['?'] },
          { name: name.close, keys: [key.esc] },
        ],
      },
    ]
  })
</script>

<Dialog bind:open title={i18n.m.shortcuts}>
  {#each groups as { title, rows } (title)}
    <section>
      <h3>{title}</h3>
      <dl>
        {#each rows as { name, keys } (name)}
          <div>
            <dt>{name}</dt>
            <dd>
              {#each keys as key (key)}<kbd class={{ long: key.length > 4 }}>{key}</kbd>{/each}
            </dd>
          </div>
        {/each}
      </dl>
    </section>
  {/each}
</Dialog>

<style>
  section {
    display: grid;
    gap: 0.5rem;
  }
  h3 {
    color: var(--text-soft);
    font-size: 0.875rem;
    font-weight: 600;
    letter-spacing: 0;
  }
  dl {
    margin: 0;
    padding-inline: 1rem;
    border-radius: var(--radius);
    background: var(--fill);
  }
  dl > div {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
    min-block-size: 3.125rem;
    padding-block: 0.375rem;
  }
  dl > div + div {
    border-block-start: 1px solid var(--border);
  }
  dd {
    display: flex;
    flex: none;
    gap: 0.375rem;
    margin: 0;
  }
  kbd {
    display: grid;
    place-items: center;
    min-inline-size: 2rem;
    block-size: 2rem;
    padding-inline: 0.5rem;
    border: 1px solid var(--border);
    border-block-end-width: 3px;
    border-radius: 0.5625rem;
    background: light-dark(var(--paper-0), var(--coal-3));
    color: var(--text);
    font: inherit;
    font-size: 0.875rem;
    font-weight: 600;
    line-height: 1;
  }
  .long {
    min-inline-size: 5.5rem;
  }
</style>
