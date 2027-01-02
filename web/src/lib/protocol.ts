// Messages between the app and a room. The server side is src/room/protocol.rs.

export type PeerId = number
export type Track = 'mic' | 'camera' | 'screen' | 'screenAudio' | 'interpreter'
/** A host came with the meeting's key. A co-host was made one by a host, for this meeting */
export type Role = 'host' | 'cohost' | 'guest' | 'agent'
/** What guests need permission for */
export type Power = 'mic' | 'camera' | 'screen' | 'chat'
export type Allowed = Record<Power | 'files', boolean>
/** One picture: somebody's camera or their shared screen */
export interface Spot {
  id: PeerId
  screen: boolean
}
/** Someone who may not come back */
export interface Blocked {
  id: number
  name: string
}
export type Quality = 'off' | 'low' | 'medium' | 'high'
export type InterpreterState = 'connecting' | 'live' | 'failed' | 'busy' | 'unavailable'
export type Refusal =
  | 'notFound'
  | 'locked'
  | 'full'
  | 'password'
  | 'denied'
  | 'removed'
  | 'blocked'
  | 'ended'
  | 'elsewhere'
  | 'tooManyTries'
  | 'invalid'

export interface Person {
  id: PeerId
  name: string
  role: Role
  lang: string
  spoken: string
  mic: boolean
  camera: boolean
  screen: boolean
  /** This host is recording the meeting */
  recording: boolean
  hand: boolean
  /** When the hand went up */
  handAt: number | null
  /** A host silenced this AI */
  silenced: boolean
  /** This person's connection is bad */
  weak: boolean
  /** What this person may turn on right now */
  may: Allowed
  away: boolean
}

export interface Line {
  id: number
  speaker: PeerId
  name: string
  at: number
  until: number
  text: string
  lang: string | null
  translations: Record<string, string>
  done: boolean
}

export interface Chat {
  id: number
  from: PeerId
  name: string
  at: number
  text: string
  lang: string
  translations: Record<string, string>
  file?: SentFile
}

export interface SentFile {
  id: string
  name: string
  mime: string
  size: number
  /** Of a picture */
  width?: number
  height?: number
}

export interface Slot {
  mid: string
  id: PeerId | null
  track: Track | null
}

export interface RoomInfo {
  id: string
  name: string
  locked: boolean
  lobby: boolean
  hasPassword: boolean
  /** What guests may do. Hosts may do everything */
  allowed: Allowed
  /** The picture a host put in front for everybody */
  spotlight: Spot | null
  createdAt: number
}

export interface Features {
  speech: boolean
  transcripts: boolean
  text: boolean
  /** Whether this server can send mails */
  mail: boolean
  /** The largest file somebody can send, in bytes. 0 when this server takes none */
  files: number
}

/** Whether this person gets the meeting by mail. Nobody else sees it */
export interface MailState {
  /** `code` while a code is on its way to the address */
  state: 'off' | 'code' | 'on'
  address: string | null
  error: 'address' | 'busy' | 'full' | 'wrong' | 'expired' | null
}

export interface Knock {
  id: PeerId
  name: string
}

export type Uplink = Record<'mic' | 'camera' | 'screen' | 'screenAudio', string>

export type ServerMessage =
  /** `attended` says whether somebody who can open the door is there */
  | { type: 'waiting'; attended: boolean }
  | { type: 'refused'; reason: Refusal }
  | {
      type: 'welcome'
      id: PeerId
      resume: string
      /** Opens the files of this meeting */
      pass: string
      room: RoomInfo
      people: Person[]
      lines: Line[]
      chat: Chat[]
      features: Features
      mail: MailState
      knocking: Knock[]
      blocked: Blocked[]
      /** Names and terms, one per line. Empty for guests */
      glossary: string
    }
  | { type: 'offer'; sdp: string; uplink: Uplink }
  | { type: 'slots'; slots: Slot[] }
  | ({ type: 'person' } & Person)
  | { type: 'left'; id: PeerId }
  | ({ type: 'room' } & RoomInfo)
  | { type: 'speaking'; ids: PeerId[] }
  | { type: 'interpreter'; speaker: PeerId; state: InterpreterState | null; same: boolean }
  | ({ type: 'line' } & Line)
  | ({ type: 'chat' } & Chat)
  | { type: 'reaction'; id: PeerId; emoji: string }
  | { type: 'knocking'; people: Knock[] }
  /** A host turned this off for you, or asks you to turn it on */
  | { type: 'stopped' | 'asked'; what: Power; by: string }
  | { type: 'chatDeleted'; id: number }
  | { type: 'blockedList'; people: Blocked[] }
  | { type: 'glossary'; text: string }
  /** An AI asks to see one picture of your camera or your screen */
  | { type: 'look'; token: number; agent: PeerId; by: string; screen: boolean }
  /** The question of `look` is over: too late, or the AI is gone */
  | { type: 'lookOver'; token: number }
  /** An AI got one picture. Everybody hears about it */
  | { type: 'looked'; agent: PeerId; by: string; id: PeerId; screen: boolean }
  | { type: 'notes'; text: string | null; error: string | null }
  | ({ type: 'mail' } & MailState)
  /** Null when a host made all keys useless */
  | { type: 'agentKey'; key: string | null }
  | { type: 'pong' }
  | { type: 'removed'; reason: Refusal }

export interface Hello {
  name: string
  lang: string
  spoken?: string | undefined
  interpret: boolean
  captions: boolean
  hostKey?: string | undefined
  password?: string | undefined
  resume?: string | undefined
  /** A random name this browser gave itself, so that a host can block it */
  device?: string | undefined
}

export type ClientMessage =
  | ({ type: 'join' } & Hello)
  | { type: 'answer'; sdp: string }
  | { type: 'candidate'; candidate: string }
  | { type: 'media'; mic: boolean; camera: boolean; screen: boolean; recording: boolean }
  | { type: 'language'; lang: string; spoken?: string | undefined; interpret: boolean }
  | { type: 'captions'; on: boolean }
  | { type: 'view'; want: [PeerId, Quality][] }
  | { type: 'chat'; text: string; file?: string }
  | { type: 'react'; emoji: string }
  | { type: 'hand'; up: boolean }
  | { type: 'rename'; name: string }
  | { type: 'notes' }
  /** `zone` is how many minutes the clock here is ahead of UTC */
  | { type: 'mailCode'; address: string; ui: string; zone: number }
  | { type: 'mailProve'; code: string }
  | { type: 'mailStop' }
  | { type: 'agentKey' }
  | { type: 'weak'; on: boolean }
  | { type: 'deleteChat'; id: number }
  | { type: 'looked'; token: number; image?: string | undefined }
  | { type: 'ping' }
  /** The page closes or loads again. The seat stays free for its return for a moment */
  | { type: 'away' }
  | { type: 'leave' }
  | { type: 'admit'; id: PeerId; ok: boolean }
  /** Without an id it is for every guest */
  | { type: 'stop'; id?: PeerId | undefined; what: Power }
  | { type: 'ask'; id: PeerId; what: Power }
  | { type: 'unsilence'; id: PeerId }
  | { type: 'remove'; id: PeerId; block: boolean }
  | { type: 'unblock'; id: number }
  | { type: 'spotlight'; at: Spot | null }
  | { type: 'promote'; id: PeerId; on: boolean }
  | { type: 'lowerHand'; id?: PeerId | undefined }
  | { type: 'settings'; locked: boolean; lobby: boolean; allowed: Allowed }
  | { type: 'renameRoom'; name: string }
  | { type: 'password'; password: string | null }
  | { type: 'glossary'; text: string }
  | { type: 'end' }
