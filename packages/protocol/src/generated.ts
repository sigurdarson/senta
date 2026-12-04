// Generated from crates/protocol by `pnpm run generate`. Do not edit by hand.

export const PROTOCOL_VERSION = 1;

export type Token = string;

export type DaemonReady = { port: number, token: Token, };

export type ClientMessage = { "type": "hello", token: Token, protocolVersion: number, } | { "type": "stop" };

export type DaemonMessage = { "type": "welcome", protocolVersion: number, daemonVersion: string, } | { "type": "rejected", reason: RejectReason, };

export type RejectReason = { "type": "invalidToken" } | { "type": "unsupportedProtocolVersion", supported: number, } | { "type": "expectedHello" };
