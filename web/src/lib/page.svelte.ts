/** Whether this tab is out of sight. */
export const page = $state({ hidden: document.hidden })

document.addEventListener('visibilitychange', () => (page.hidden = document.hidden))
