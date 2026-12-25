/** 100.64.0.0/10, where Tailscale puts its devices */
const TAILNET = /^100\.(6[4-9]|[7-9]\d|1[01]\d|12[0-7])\./

/**
 * Whether the server gets to know this address of ours. It opens its router and firewall for it.
 * Addresses inside a home or office stay here, since the server has no use for them.
 */
export function reachable({ type, address }: Pick<RTCIceCandidate, 'type' | 'address'>): boolean {
  return !!type && (type !== 'host' || TAILNET.test(address ?? ''))
}
