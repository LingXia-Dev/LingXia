/** What a URL surface may start with. Where it goes from there is the runtime's to answer. */
export function isSupportedUrl(value: string, urlCallback: boolean): boolean {
  const scheme = value.trim().split(':')[0].toLowerCase();
  return scheme === 'https' || scheme === 'http' || (scheme === 'file' && !urlCallback);
}
