const HOST = /^(?:(?:[\p{L}\p{N}](?:[\p{L}\p{N}-]*[\p{L}\p{N}])?\.)+[\p{L}\p{N}-]{2,}|localhost|\d{1,3}(?:\.\d{1,3}){3}|\[[\da-f:.]+\])(?::\d{1,5})?(?=[/?#]|$)/iu;

/** Reads what a person typed as an address: `x.dev/a` gets `https://`, a mail address `mailto:`; null when it is none that can be opened. */
export function linkAddress(typed: string): string | null {
  const address = typed.trim().replace(/\s/g, '%20');
  const bare = address.replace(/^\/\//, '');
  if (HOST.test(bare)) return `${/^(?:localhost|127\.|\[)/i.test(bare) ? 'http' : 'https'}://${bare}`;
  if (/^[^\s@/:]+@[^\s@/:]+\.[^\s@/:]+$/.test(address)) return `mailto:${address}`;
  if (/^https?:\/\/[^/?#%]+/i.test(address) || /^(?:mailto|tel):[^?]/i.test(address)) return address;
  return null;
}
