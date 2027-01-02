// Timers of a hidden tab run once a second. Those of a worker keep their pace, so the page lets one
// of them wake it up.
onmessage = ({ data: { id, ms } }: MessageEvent<{ id: number; ms: number }>) =>
  setTimeout(() => postMessage(id), ms)
