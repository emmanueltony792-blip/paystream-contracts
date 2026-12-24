import { describe, expect, it } from 'vitest';
import { isWalletNetworkMismatch } from './network';

describe('isWalletNetworkMismatch', () => {
  const configured = 'Test SDF Network ; September 2015';

  it('returns false when wallet passphrase matches configured network', () => {
    expect(isWalletNetworkMismatch(configured, configured)).toBe(false);
  });

  it('returns true when wallet passphrase differs from configured network', () => {
    expect(
      isWalletNetworkMismatch('Public Global Stellar Network ; September 2015', configured),
    ).toBe(true);
  });

  it('returns true when wallet passphrase is empty', () => {
    expect(isWalletNetworkMismatch('', configured)).toBe(true);
  });

  it('returns true when wallet passphrase is undefined', () => {
    expect(isWalletNetworkMismatch(undefined, configured)).toBe(true);
  });

  it('returns true when wallet passphrase is null', () => {
    expect(isWalletNetworkMismatch(null, configured)).toBe(true);
  });

  it('normalizes surrounding whitespace before comparing', () => {
    expect(isWalletNetworkMismatch(`  ${configured}  `, configured)).toBe(false);
    expect(isWalletNetworkMismatch(configured, `\t${configured}\n`)).toBe(false);
  });

  it('treats whitespace-only wallet passphrase as a mismatch', () => {
    expect(isWalletNetworkMismatch('   ', configured)).toBe(true);
  });

  it('returns false when both passphrases are empty', () => {
    expect(isWalletNetworkMismatch('', '')).toBe(false);
  });
});