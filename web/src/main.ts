import { mount } from 'svelte'
import App from './App.svelte'
import './app.css'
import { startUiLanguage } from './lib/i18n.svelte'

// Wait for the texts, so nobody sees them switch languages.
await startUiLanguage()
mount(App, { target: document.getElementById('app')! })
