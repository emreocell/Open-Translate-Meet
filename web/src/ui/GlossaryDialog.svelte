<script lang="ts">
  import { tooMuch } from '../lib/glossary'
  import { i18n } from '../lib/i18n.svelte'
  import Dialog from './Dialog.svelte'

  /** Names and terms, one per line, with the one thing people have to know about them. */
  let {
    value,
    onsave,
    open = $bindable(false),
  }: { value: string; onsave: (text: string) => void; open: boolean } = $props()

  const id = $props.id()
  /** What is written here and not saved. It is still there after a click next to the window */
  let draft = $state<string | null>(null)
  let error = $state(false)

  function save(event: SubmitEvent & { currentTarget: HTMLFormElement }) {
    event.preventDefault()
    const text = draft ?? value
    error = tooMuch(text)
    if (error) return event.currentTarget.querySelector('textarea')?.focus()
    if (draft !== null) onsave(text)
    draft = null
    open = false
  }
</script>

<Dialog bind:open title={i18n.m.glossary}>
  <form onsubmit={save}>
    <!-- svelte-ignore a11y_autofocus -->
    <textarea
      class="input"
      dir="auto"
      rows="5"
      autocomplete="off"
      autocapitalize="none"
      spellcheck="false"
      autofocus
      placeholder={i18n.m.glossaryExample}
      aria-label={i18n.m.glossary}
      aria-invalid={error}
      aria-describedby={error ? `${id}-error ${id}-hint` : `${id}-hint`}
      bind:value={
        () => draft ?? value,
        (text) => {
          draft = text === value ? null : text
          error &&= tooMuch(text)
        }
      }></textarea>
    {#if error}<p class="error" id="{id}-error" role="alert">{i18n.m.glossaryTooMuch}</p>{/if}
    <p class="hint" id="{id}-hint">{i18n.m.glossaryHint}</p>
    <button class="button primary">{i18n.m.save}</button>
  </form>
</Dialog>

<style>
  form {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.5rem;
  }
  textarea {
    /* Grows with the list. Browsers without it keep the rows and scroll. */
    field-sizing: content;
    min-block-size: calc(3lh + 1.25rem);
    max-block-size: min(14lh, 40dvb);
    padding-block: 0.625rem;
    overscroll-behavior: contain;
    resize: none;
  }
  .hint {
    color: var(--text-soft);
    font-size: 0.875rem;
  }
  button {
    margin-block-start: 0.5rem;
  }
</style>
