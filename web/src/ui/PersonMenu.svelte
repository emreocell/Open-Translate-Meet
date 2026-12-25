<script lang="ts">
  import {
    ArrowDownToLine,
    EllipsisVertical,
    Mic,
    MicOff,
    MonitorOff,
    Pencil,
    ShieldMinus,
    ShieldPlus,
    Spotlight,
    UserMinus,
    Video,
    VideoOff,
    Volume2,
    VolumeX,
  } from '@lucide/svelte'
  import type { Call } from '../lib/call.svelte'
  import { actionsFor, type Action } from '../lib/hosting'
  import { i18n } from '../lib/i18n.svelte'
  import type { Person } from '../lib/protocol'
  import { canSetVolume } from '../lib/volume'
  import Menu, { menuKeys } from './Menu.svelte'
  import Slider from './Slider.svelte'

  /**
   * What one can do about somebody, with its button: for hosts, and for this browser only.
   * The people list leaves `screen` out. Tiles say which picture of the person they show.
   */
  let { call, person, screen }: { call: Call; person: Person; screen?: boolean } = $props()

  const ICONS: Record<Action, typeof Mic> = {
    mute: MicOff,
    askMic: Mic,
    stopCamera: VideoOff,
    askCamera: Video,
    stopScreen: MonitorOff,
    silence: MicOff,
    unsilence: Mic,
    spotlightCamera: Spotlight,
    spotlightScreen: Spotlight,
    spotlightOff: Spotlight,
    lowerHand: ArrowDownToLine,
    promote: ShieldPlus,
    demote: ShieldMinus,
    rename: Pencil,
    remove: UserMinus,
  }

  const id = $props.id()
  const groups = $derived(
    actionsFor({ me: call.self, person, spotlight: call.room?.spotlight ?? null, screen }),
  )
  const mine = $derived(person.id === call.me)
  const own = $derived(call.hearing.get(person.id) ?? { volume: 1, muted: false })
  const hear = (change: Partial<typeof own>) => call.hearing.set(person.id, { ...own, ...change })

  const focusFirst = (menu: HTMLElement) =>
    menu.querySelector<HTMLElement>('[role^="menuitem"]')?.focus()
</script>

{#if groups.length || !mine}
  <Menu label={i18n.m.actionsFor(person.name)} menu={false} below="end">
    {#snippet trigger()}<EllipsisVertical size={18} />{/snippet}
    {#snippet children(close)}
      <!-- The slider is no menu item, so the menu is only a part of what opens. -->
      <div
        class="items"
        role="menu"
        tabindex="-1"
        aria-label={i18n.m.actionsFor(person.name)}
        onkeydown={menuKeys}
        {@attach focusFirst}
      >
        {#each groups as group (group[0])}
          <div role="group" class={{ danger: group.includes('remove') }}>
            {#each group as action (action)}
              {const Icon = $derived(ICONS[action])}
              <button
                type="button"
                role="menuitem"
                onclick={() => {
                  close()
                  call.act(action, person)
                }}
              >
                <Icon />{i18n.m.actions[action]}
              </button>
            {/each}
          </div>
        {/each}
        {#if !mine}
          <div role="group" class="own" aria-labelledby="{id}-own">
            <p id="{id}-own">{i18n.m.onlyForYou}</p>
            <button
              type="button"
              role="menuitemcheckbox"
              aria-checked={own.muted}
              onclick={() => hear({ muted: !own.muted })}
            >
              {#if own.muted}<VolumeX />{:else}<Volume2 />{/if}{i18n.m.muteForMe}
            </button>
          </div>
        {/if}
      </div>
      {#if !mine && canSetVolume}
        <div class="volume">
          <label for="{id}-volume">{i18n.m.volumeForMe}</label>
          <Slider
            id="{id}-volume"
            min={0}
            max={1}
            step={0.05}
            disabled={own.muted}
            bind:value={() => own.volume, (volume) => hear({ volume })}
          />
        </div>
      {/if}
    {/snippet}
  </Menu>
{/if}

<style>
  .items {
    display: grid;
    min-inline-size: 15rem;
  }
  .items:focus-visible {
    outline: none;
  }
  .items > * + * {
    margin-block-start: 0.375rem;
    padding-block-start: 0.375rem;
    border-block-start: 1px solid var(--border);
  }
  /* What cannot be undone sits last, but above what is only for this browser. */
  .items .danger button,
  .items .danger button :global(svg) {
    color: var(--danger-text);
  }
  .danger button:is(:hover, :focus-visible) {
    background: color-mix(in oklab, var(--danger) 18%, transparent);
  }
  .own p,
  .volume label {
    padding: 0.25rem 0.75rem;
    color: var(--text-soft);
    font-size: 0.8125rem;
    font-weight: 560;
  }
  .volume {
    display: grid;
    padding-block-end: 0.375rem;
  }
  .volume :global(.slider) {
    padding-inline: 0.75rem;
  }
</style>
