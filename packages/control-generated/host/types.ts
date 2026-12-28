export type { EngineClient, UnikitError } from '@unikit-bridge/rustra/types';
export { UnikitCommandError } from '@unikit-bridge/rustra/types';

/**
 * The canonical H02 proof command: invoked through the real Rustra package invocation path, 20 + 22 must equal 42 (docs/08 H02 수용 기준).
 */
export type AddNumbersInput = {
  a: number | bigint;
  b: number | bigint;
};

export type AddNumbersOutput = {
  value: number | bigint;
};

export type CheckDiscoveredHostInput = {
  host: string;
  port: number;
};

export type CheckDiscoveredHostOutput = {
  nearby: boolean;
};

export type PairingCodeInput = {
  code: string;
};

export type PairingCodeOutput = {
  digits?: string | null;
};

