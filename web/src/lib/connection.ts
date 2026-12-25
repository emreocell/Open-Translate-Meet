import type { PeerId, Quality } from './protocol'

/** How the connection to the server is doing. */
export interface Health {
  /** There and back, in seconds */
  rtt: number | null
  /** Share of packets that got lost, 0 to 1 */
  loss: number
  /** Bits per second */
  up: number
  down: number
  /** Over TCP, which is slower. It is the way out where a network blocks UDP */
  tcp: boolean
  /** The own video had to be cut down to almost nothing */
  reduced: boolean
}

/** Running totals, to tell what happened since the last look. */
export interface Totals {
  at: number
  sent: number
  received: number
  packets: number
  lost: number
}

/** Below this there is hardly enough for one small picture and a voice. */
const LITTLE = 250_000
/** With fewer packets a single lost one would look like a disaster. */
const ENOUGH = 30

/** Reads a browser's connection statistics. Null while there is no connection. */
export function read(
  stats: Iterable<any>,
  before: Totals | null,
  now: number,
): { health: Health; totals: Totals } | null {
  const all = [...stats]
  const pair = all
    .filter((s) => s.type === 'candidate-pair' && s.nominated && s.state === 'succeeded')
    .sort((a, b) => (b.bytesReceived ?? 0) - (a.bytesReceived ?? 0))[0]
  if (!pair) return null
  const totals: Totals = {
    at: now,
    sent: pair.bytesSent ?? 0,
    received: pair.bytesReceived ?? 0,
    packets: 0,
    lost: 0,
  }
  let rtt: number | null = pair.currentRoundTripTime ?? null
  let lossUp = 0
  let limited = false
  for (const s of all) {
    if (s.type === 'inbound-rtp') {
      totals.packets += s.packetsReceived ?? 0
      totals.lost += s.packetsLost ?? 0
    } else if (s.type === 'remote-inbound-rtp') {
      // Firefox only has the time here.
      rtt ??= s.roundTripTime ?? null
      lossUp = Math.max(lossUp, s.fractionLost ?? 0)
    } else if (s.type === 'outbound-rtp') {
      limited ||= s.qualityLimitationReason === 'bandwidth'
    }
  }
  // A new connection starts counting from zero.
  const same = before && totals.sent >= before.sent && totals.received >= before.received
  const seconds = same ? (now - before.at) / 1000 : 0
  const rate = (after: number, first: number) => (seconds > 0 ? ((after - first) * 8) / seconds : 0)
  const lost = same ? Math.max(0, totals.lost - before.lost) : 0
  const arrived = same ? Math.max(0, totals.packets - before.packets) : 0
  const lossDown = lost + arrived >= ENOUGH ? lost / (lost + arrived) : 0
  const room = pair.availableOutgoingBitrate
  return {
    health: {
      rtt,
      loss: Math.min(1, Math.max(lossUp, lossDown)),
      up: rate(totals.sent, before?.sent ?? 0),
      down: rate(totals.received, before?.received ?? 0),
      tcp: all.find((s) => s.id === pair.localCandidateId)?.protocol === 'tcp',
      reduced: limited && room !== undefined && room < LITTLE,
    },
    totals,
  }
}

export const isBad = ({ rtt, loss, reduced }: Health) => (rtt ?? 0) > 0.6 || loss > 0.08 || reduced

export interface Verdict {
  weak: boolean
  /** Since when the measurements say the opposite */
  since: number | null
  at: number
}
export const FINE: Verdict = { weak: false, since: null, at: 0 }

const WEAK_AFTER = 6000
/** Longer, so that a connection that comes and goes stays "weak" instead of blinking. */
const FINE_AFTER = 12_000
/** Browsers put background tabs to sleep. Nobody measured in between. */
const ASLEEP = 15_000

/** Turns single measurements into an opinion that does not flicker. */
export function judge(verdict: Verdict, bad: boolean, now: number): Verdict {
  if (bad === verdict.weak) return { weak: bad, since: null, at: now }
  const since = verdict.since === null || now - verdict.at > ASLEEP ? now : verdict.since
  if (now - since >= (bad ? WEAK_AFTER : FINE_AFTER)) return { weak: bad, since: null, at: now }
  return { ...verdict, since, at: now }
}

const ORDER: Quality[] = ['off', 'low', 'medium', 'high']

/** Saving data: small pictures of everybody, and a decent one of whoever is shown largest. */
export function economy(wants: ReadonlyMap<PeerId, Quality>): Map<PeerId, Quality> {
  const sizes = [...wants.values()].map((q) => ORDER.indexOf(q))
  const most = Math.max(0, ...sizes)
  const large = most > 1 && sizes.filter((s) => s === most).length === 1
  return new Map(
    [...wants].map(([id, quality]) => {
      if (quality === 'off') return [id, quality]
      return [id, large && ORDER.indexOf(quality) === most ? 'medium' : 'low']
    }),
  )
}

/** Simulcast: a small, a medium and a full picture, so the server can pick one per viewer. */
const LAYERS: Record<string, { scale: number; bitrate: number }> = {
  q: { scale: 4, bitrate: 150_000 },
  h: { scale: 2, bitrate: 500_000 },
  f: { scale: 1, bitrate: 1_700_000 },
}

/** How to send one layer of the own camera. Saving data leaves out the full picture. */
export function layer(rid: string | undefined, layers: number, saving: boolean) {
  const full = rid === undefined || rid === 'f' || !(rid in LAYERS)
  // Without simulcast there is one picture, which then becomes smaller.
  const { scale, bitrate } = LAYERS[saving && full && layers === 1 ? 'h' : full ? 'f' : rid]!
  return { active: !(saving && full && layers > 1), scale, bitrate }
}
