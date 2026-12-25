// Timers of a hidden tab run once a second. Those of a worker keep their pace.
setInterval(() => postMessage(null), 40)
