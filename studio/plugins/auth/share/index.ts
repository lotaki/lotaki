/** The ways an account can sign in. */
export type WayKind = 'passkey' | 'password' | 'email' | 'service';
export const WAYS: Record<WayKind, { name: string; about: string }> = {
  passkey: { name: 'Passkey', about: 'A phone, a computer or a security key says who you are. Nothing to type, and nothing to steal.' },
  password: { name: 'Password', about: 'Something they know by heart. Studio never sees it.' },
  email: { name: 'Link by email', about: 'A link that works once, sent to the address of the account.' },
  service: { name: 'Another service', about: 'Somebody signs in there, and the service says who they are.' },
};
export const ALL_WAYS = Object.keys(WAYS) as WayKind[];
/** Who needs a second factor. The place in this list is what the server keeps. */
export const FACTORS = ['Nobody', 'Administrators', 'Everybody'];

/** Something an account signs in with, such as the passkey on a phone. */
export type Way = {
  id: string;
  kind: WayKind;
  name: string;
  /** The other service it goes through, by its id. */
  service?: string;
  added: string;
  last: string;
};
/** Somebody signed in, or tried to. */
export type SignIn = { id: string; when: string; what: string; from: string; ok: boolean };
/**
 * Somebody who can sign in and belongs to this tenant. The account itself belongs to the whole server, so
 * they can work for another tenant too. Whether they do is nothing you get to see.
 */
export type Account = {
  /** The same as on People. */
  id: string;
  name: string;
  email: string;
  since: string;
  ways: Way[];
  /** What they confirm with after signing in, if they have it. */
  factor?: string;
  /** The rules say they need one, and they have none yet. */
  owes?: boolean;
  signIns: SignIn[];
};

/** A device somebody is signed in on. */
export type Session = {
  id: string;
  who: string;
  name: string;
  device: string;
  /** The address it came from. */
  from: string;
  how: string;
  /** They confirmed with a second factor. */
  sure: boolean;
  last: string;
  until: string;
  /** The one you're in now. */
  yours?: boolean;
  /** Somebody else is signed in as them, to help, and the visit that belongs to. */
  helper?: string;
  visit?: string;
};

/** `lost` is one whose role was removed since, so it gives nothing. */
export type InviteState = 'lost' | 'waiting' | 'confirm' | 'joining' | 'joined' | 'ended' | 'withdrawn';
export type Invitation = {
  id: string;
  email: string;
  role: string;
  by: string;
  sent: string;
  until: string;
  state: InviteState;
};
/** `roles` are the ones you may give, and only those can be in an invitation of yours. */
export type Invitations = { all: Invitation[]; roles: string[] };
/** Good enough to send something to. */
export const isAddress = (text: string) => /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(text.trim());
/** How many days an invitation counts, unless you say otherwise. */
export const DAYS = 7;
/** And how many it can be. */
export const MOST_DAYS = 365;
/** An invitation with this id is the one you're writing, and a service the one you're adding. */
export const NEW = 'new';

/** Something a service says about somebody. A rule can only use it when your schema trusts it. */
export type Fact = { name: string; about: string; trusted: boolean };
/** A service people can sign in through. Its secret goes to the server and never comes back. */
export type OtherService = {
  id: string;
  name: string;
  address: string;
  client: string;
  on: boolean;
  /** How many accounts here use it, and how many have nothing else to sign in with. */
  used: number;
  only: number;
  facts: Fact[];
};

/** Whom a way to sign in is for: how many accounts here have it, and how many have nothing else. */
export type WayNow = { kind: WayKind; on: boolean; used: number; only: number };
export type Ways = { ways: WayNow[]; factor: number; accounts: number; withFactor: number };

/** Too many tries, on one account or from one place. */
export type Attempt = {
  id: string;
  on: string;
  /** The account, when it's one. */
  who?: string;
  tries: number;
  when: string;
  state: 'slowed' | 'stopped' | 'over';
  what: string;
};

/** Somebody from the server was signed in as one of your people. */
export type Help = {
  id: string;
  helper: string;
  who: string;
  name: string;
  why: string;
  when: string;
  /** It goes on until then, or it's over. */
  until?: string;
  did: string[];
};
export type Helping = { allowed: boolean; all: Help[] };

/** Who does something now: "Noor is", and "You're" when it's you. */
export const whoIs = (name: string) => (name === 'You' ? "You're" : `${name} is`);
