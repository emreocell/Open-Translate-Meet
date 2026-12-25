// Applies a pinned light or dark mode before the first paint, so nobody sees a flash.
try {
  const { scheme } = JSON.parse(localStorage.getItem('otm:settings'))
  if (scheme) document.querySelector('meta[name="color-scheme"]').content = scheme
} catch {
  // Nothing saved, or storage is blocked: the system decides.
}
