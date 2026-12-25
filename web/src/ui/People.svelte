<script lang="ts">
  import {
    Ban,
    Hand,
    Languages,
    Mic,
    MicOff,
    MonitorUp,
    Sparkles,
    UserPlus,
    Video,
    VideoOff,
    VolumeX,
  } from '@lucide/svelte'
  import type { Call } from '../lib/call.svelte'
  import { inOrder, manages, places } from '../lib/hosting'
  import { i18n } from '../lib/i18n.svelte'
  import { nativeName } from '../lib/languages'
  import Avatar from './Avatar.svelte'
  import HostControls from './HostControls.svelte'
  import PersonMenu from './PersonMenu.svelte'
  import ShareLink from './ShareLink.svelte'

  let { call, invite }: { call: Call; invite: () => void } = $props()

  const sorted = $derived(inOrder(call.people))
  const place = $derived(places(call.people))
  const inside = $derived(call.people.filter((p) => manages(p) && !p.away))
  const hosts = $derived(inside.filter((p) => p.role === 'host'))
  const inCharge = $derived((hosts.length ? hosts : inside).map((p) => p.name).join(', '))
</script>

<div class="scroll">
  {#if call.knocking.length}
    <h3>{i18n.m.atTheDoor}</h3>
    <ul>
      {#each call.knocking as guest (guest.id)}
        <li>
          <Avatar name={guest.name} seed={guest.id} />
          <span class="name">{guest.name}</span>
          <button
            class="button quiet small"
            onclick={() => call.send({ type: 'admit', id: guest.id, ok: false })}
          >
            {i18n.m.deny}
          </button>
          <button
            class="icon-button"
            aria-label={i18n.m.denyAndBlock(guest.name)}
            data-tip={i18n.m.denyAndBlock(guest.name)}
            onclick={() => call.send({ type: 'remove', id: guest.id, block: true })}
          >
            <Ban size={18} />
          </button>
          <button
            class="button primary small"
            onclick={() => call.send({ type: 'admit', id: guest.id, ok: true })}
          >
            {i18n.m.admit}
          </button>
        </li>
      {/each}
    </ul>
  {/if}

  {#if call.others.length}
    <button class="button invite" onclick={invite}><UserPlus size={18} />{i18n.m.invite}</button>
  {:else}
    <!-- Alone there is one thing to do: get the others in. -->
    <div class="first">
      <p>{i18n.m.alone}</p>
      <ShareLink id={call.room?.id ?? ''} />
      {#if call.isHost}
        <button class="button quiet" onclick={invite}>
          <Sparkles size={18} />{i18n.m.inviteAi}
        </button>
      {/if}
    </div>
  {/if}

  {#if call.isHost}<HostControls {call} />{/if}

  <h3>{i18n.m.inMeeting(call.people.length)}</h3>
  {#if !call.isHost}
    <p class="in-charge">{inCharge ? i18n.m.hostIs(inCharge) : i18n.m.noHostHere}</p>
  {/if}
  <ul>
    {#each sorted as person (person.id)}
      <li>
        <Avatar name={person.name} seed={person.id} ai={person.role === 'agent'} />
        <span class="name">
          {person.name}
          <small>
            {#if person.role === 'host'}<b>{i18n.m.host}</b>
            {:else if person.role === 'cohost'}<b>{i18n.m.cohost}</b>
            {:else if person.role === 'agent'}<b>{i18n.m.aiAgent}</b>{/if}
            {#if person.id === call.me}<span>{i18n.m.you}</span>{/if}
            <span>{nativeName(person.spoken)}</span>
          </small>
        </span>
        <span class="state">
          {#if place.has(person.id)}
            <span class="hand" role="img" aria-label={i18n.m.handPlace(place.get(person.id)!)}>
              <Hand size={15} />{place.get(person.id)}
            </span>
          {/if}
          {#if call.hearing.get(person.id)?.muted}
            <VolumeX size={17} role="img" aria-label={i18n.m.mutedForMe} />
          {/if}
          {#if person.screen}
            <MonitorUp size={17} role="img" aria-label={i18n.m.sharesScreen} />
          {/if}
          {#if person.role !== 'agent'}
            {#if person.camera}<Video size={17} role="img" aria-label={i18n.m.personCameraOn} />
            {:else}
              <VideoOff size={17} class="off" role="img" aria-label={i18n.m.cameraIsOff} />
            {/if}
            {#if person.mic}<Mic size={17} role="img" aria-label={i18n.m.micOn} />
            {:else}<MicOff size={17} class="off" role="img" aria-label={i18n.m.muted} />{/if}
          {:else if person.silenced}
            <MicOff size={17} class="off" role="img" aria-label={i18n.m.silenced} />
          {/if}
        </span>
        <PersonMenu {call} {person} />
      </li>
    {/each}
  </ul>

  {#if call.features.speech}
    <p class="note"><Languages size={16} />{i18n.m.costNote}</p>
  {/if}
</div>

<style>
  .scroll {
    display: grid;
    align-content: start;
    gap: 0.375rem;
    padding: 0 1rem 1rem;
    overflow: auto;
  }
  .first {
    display: grid;
    gap: 0.75rem;
    padding: 1rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--fill);
  }
  .first > p {
    font-weight: 560;
  }
  h3 {
    margin-block: 1rem 0.25rem;
    color: var(--text-soft);
    font-family: var(--font-body);
    font-size: 0.875rem;
    font-weight: 560;
    letter-spacing: 0;
  }
  li {
    display: flex;
    align-items: center;
    gap: 0.625rem;
    min-block-size: 3.25rem;
    color: var(--text-soft);
  }
  .name {
    flex: 1;
    min-inline-size: 0;
    color: var(--text);
    overflow-wrap: anywhere;
    line-height: 1.3;
  }
  small {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    column-gap: 0.375rem;
    color: var(--text-soft);
    font-size: 0.8125rem;
  }
  small span + span::before {
    content: '·';
    margin-inline-end: 0.375rem;
  }
  b {
    padding: 0 0.4375rem;
    border-radius: var(--round);
    background: var(--fill-hover);
    color: var(--text);
    font-size: 0.75rem;
    font-weight: 600;
  }
  .state {
    display: flex;
    flex: none;
    align-items: center;
    gap: 0.4375rem;
  }
  .state :global(.off) {
    opacity: 0.6;
  }
  .hand {
    display: flex;
    align-items: center;
    gap: 0.125rem;
    padding: 0.0625rem 0.4375rem;
    border-radius: var(--round);
    background: var(--accent);
    color: var(--on-accent);
    font-size: 0.8125rem;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  .in-charge {
    margin-block-end: 0.25rem;
    color: var(--text-soft);
    font-size: 0.875rem;
  }
  .note {
    display: flex;
    gap: 0.5rem;
    margin-block-start: 1rem;
    color: var(--text-soft);
    font-size: 0.8125rem;
  }
  .note :global(svg) {
    flex: none;
    margin-block-start: 0.125rem;
  }
</style>
