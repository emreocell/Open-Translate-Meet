<script lang="ts">
  import { flagOf } from '../lib/flags'
  import { i18n } from '../lib/i18n.svelte'
  import { languageName, nativeName, sameLanguage } from '../lib/languages'
  import Select from './Select.svelte'

  let {
    value = $bindable(),
    languages,
    id,
    onchange,
  }: {
    value: string
    languages: readonly string[]
    id?: string
    onchange?: (value: string) => void
  } = $props()

  const suggested = $derived(
    languages.filter(
      (l) => l === value || l === 'en' || navigator.languages.some((n) => sameLanguage(n, l)),
    ),
  )
  const sorted = $derived(
    languages.toSorted((a, b) => nativeName(a).localeCompare(nativeName(b), i18n.lang)),
  )

  function choice(code: string, group: string) {
    const label = nativeName(code)
    const here = languageName(code, i18n.lang)
    const same = label.toLocaleLowerCase() === here.toLocaleLowerCase()
    return { value: code, label, group, flag: flagOf(code), ...(!same && { detail: here }) }
  }
  const choices = $derived([
    ...suggested.map((code) => choice(code, i18n.m.suggested)),
    ...sorted
      .filter((l) => !suggested.includes(l))
      .map((code) => choice(code, i18n.m.allLanguages)),
  ])
</script>

<Select {id} {choices} searchable bind:value {onchange} />
