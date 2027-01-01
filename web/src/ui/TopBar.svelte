<script lang="ts">
  import { Palette } from '@lucide/svelte'
  import type { Snippet } from 'svelte'
  import type { ServerConfig } from '../lib/api'
  import { flagOf } from '../lib/flags'
  import { i18n, setUiLanguage, UI_LANGUAGES } from '../lib/i18n.svelte'
  import { nativeName } from '../lib/languages'
  import { route } from '../lib/route.svelte'
  import Logo from './Logo.svelte'
  import Look from './Look.svelte'
  import Menu from './Menu.svelte'
  import Select from './Select.svelte'

  let {
    config,
    wide = false,
    children,
  }: { config: ServerConfig; wide?: boolean; children?: Snippet } = $props()

  function home(event: MouseEvent) {
    if (event.ctrlKey || event.metaKey || event.shiftKey) return
    event.preventDefault()
    route.go('/')
  }
</script>

<header class={['card', { wide }]}>
  <a href="/" onclick={home}><Logo /><span>{config.brand}</span></a>
  <div>
    {@render children?.()}
    <Select
      quiet
      label={i18n.m.appLanguage}
      value={i18n.lang}
      choices={UI_LANGUAGES.map((code) => ({
        value: code,
        label: nativeName(code),
        flag: flagOf(code),
      }))}
      onchange={setUiLanguage}
    />
    <Menu label={i18n.m.look} menu={false} below="end">
      {#snippet trigger()}<Palette />{/snippet}
      {#snippet children()}<div class="look"><Look /></div>{/snippet}
    </Menu>
  </div>
</header>

<style>
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
    inline-size: min(var(--page, 73rem), 100% - 2 * clamp(1rem, 4vw, 2.5rem));
    margin: clamp(0.5rem, 1.6vw, 1rem) auto 0;
    padding: 0.4375rem 0.5rem 0.4375rem 1.125rem;
    border-radius: var(--round);
  }
  .wide {
    --page: calc(min(max(92rem, 80vw), 112rem) - 5rem);
  }
  a,
  header > div {
    display: flex;
    align-items: center;
    gap: 0.625rem;
  }
  header > div {
    flex: none;
    gap: 0.25rem;
  }
  .look {
    inline-size: 17rem;
    max-inline-size: 100%;
    padding: 0.625rem;
  }
  a {
    font-weight: 700;
    font-size: 1.0625rem;
    letter-spacing: -0.03em;
    text-decoration: none;
    white-space: nowrap;
    overflow: hidden;
  }
  a span {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  @media (width < 30rem) {
    header {
      gap: 0.25rem;
      padding-inline: 0.75rem 0.25rem;
    }
    a {
      gap: 0.375rem;
      font-size: 0.9375rem;
    }
    header > div {
      gap: 0;
    }
  }
</style>
