import type { Account, Attempt, Helping, Invitations, OtherService, Session, WayKind, Ways } from './share';

export type AuthService = {
  /** Everybody who can sign in and belongs to this tenant. */
  accounts: () => Promise<Account[]>;
  sessions: () => Promise<Session[]>;
  /** The next request from that device is refused. */
  endSession: (id: string) => Promise<void>;
  /** Every session of an account, except the one you're in. */
  endAll: (who: string) => Promise<void>;

  invitations: () => Promise<Invitations>;
  /** It gives a role in your name, so you have to be allowed to give it, now and when they accept. */
  invite: (email: string, role: string, days: number) => Promise<void>;
  withdraw: (id: string) => Promise<void>;
  /** Whoever invited them left before they accepted, so an administrator says yes instead. */
  confirm: (id: string) => Promise<void>;

  /** How everybody on this server signs in. Changing it takes the right for the whole server. */
  ways: () => Promise<Ways>;
  setWay: (kind: WayKind, on: boolean) => Promise<void>;
  setFactor: (who: number) => Promise<void>;
  services: () => Promise<OtherService[]>;
  /** Adds one, or changes it, and answers with its id. Without a secret it keeps the one it has. */
  saveService: (service: Pick<OtherService, 'name' | 'address' | 'client'> & { id?: string; secret?: string }) => Promise<string>;
  /** At least one way to sign in has to stay, so the last one can't be turned off. */
  setService: (id: string, on: boolean) => Promise<void>;

  attempts: () => Promise<Attempt[]>;

  helping: () => Promise<Helping>;
  /** Whether somebody from the server may sign in as one of your people. Turning it off ends what's going on. */
  allowHelp: (on: boolean) => Promise<void>;
  /** Signs you in as somebody, for an hour. It takes the right for the whole server, and a reason. */
  help: (who: string, why: string) => Promise<void>;
  endHelp: (id: string) => Promise<void>;
};

declare module '@lotaki/studio' {
  interface Services {
    auth: AuthService;
  }
}
