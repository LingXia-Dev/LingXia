export interface ParsedBookmark {
  url: string;
  title: string;
  groupName?: string;
}

export interface ExportBookmarkGroup {
  id: string;
  name: string;
}

export interface ExportBookmarkEntry {
  url: string;
  title: string;
  groupId?: string;
}

function unescapeHtml(raw: string): string {
  return raw
    .replace(/&#x([0-9a-f]+);/gi, (_, hex) => String.fromCodePoint(Number.parseInt(hex, 16)))
    .replace(/&#(\d+);/g, (_, dec) => String.fromCodePoint(Number.parseInt(dec, 10)))
    .replace(/&amp;/gi, '&')
    .replace(/&lt;/gi, '<')
    .replace(/&gt;/gi, '>')
    .replace(/&quot;/gi, '"')
    .replace(/&apos;/gi, "'");
}

function escapeHtml(raw: string): string {
  return raw
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

function isWebUrl(url: string): boolean {
  return /^https?:\/\/[^\s/?#]+/i.test(url.trim());
}

/**
 * Parses Netscape Bookmark File Format HTML (Chrome, Firefox, Safari, Edge).
 * Flattens nested `<DL>` folders to the nearest enclosing `<H3>` group name
 * and ignores non-`http(s)` links.
 */
export function parseNetscapeBookmarksHtml(html: string): ParsedBookmark[] {
  const results: ParsedBookmark[] = [];
  const folderStack: Array<string | undefined> = [];
  let pendingFolder: string | undefined;

  const tokenRe = /<(\/?)(dl|h3|a)\b([^>]*)>([\s\S]*?)(?=<\/?(?:dl|h3|a|dt|dd|p)\b|$)/gi;
  let match: RegExpExecArray | null;
  while ((match = tokenRe.exec(html)) !== null) {
    const closing = match[1] === '/';
    const tag = match[2].toLowerCase();
    const attrs = match[3] ?? '';
    const text = unescapeHtml((match[4] ?? '').replace(/<[^>]*>/g, '')).trim();

    if (tag === 'dl') {
      if (closing) {
        folderStack.pop();
      } else {
        folderStack.push(pendingFolder);
        pendingFolder = undefined;
      }
      continue;
    }

    if (tag === 'h3' && !closing) {
      pendingFolder = text || undefined;
      continue;
    }

    if (tag === 'a' && !closing) {
      const hrefMatch = /\bhref\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))/i.exec(attrs);
      const rawUrl = unescapeHtml(hrefMatch?.[1] ?? hrefMatch?.[2] ?? hrefMatch?.[3] ?? '').trim();
      if (!isWebUrl(rawUrl)) continue;
      const groupName = [...folderStack].reverse().find((name) => Boolean(name));
      results.push({
        url: rawUrl,
        title: text || rawUrl,
        ...(groupName ? { groupName } : {}),
      });
    }
  }

  return results;
}

/** Serializes groups and entries into standard Netscape Bookmark File Format HTML. */
export function formatNetscapeBookmarksHtml(
  groups: readonly ExportBookmarkGroup[],
  entries: readonly ExportBookmarkEntry[],
): string {
  const lines: string[] = [
    '<!DOCTYPE NETSCAPE-Bookmark-file-1>',
    '<META HTTP-EQUIV="Content-Type" CONTENT="text/html; charset=UTF-8">',
    '<TITLE>Bookmarks</TITLE>',
    '<H1>Bookmarks</H1>',
    '<DL><p>',
  ];

  const ungrouped = entries.filter((entry) => !entry.groupId);
  for (const entry of ungrouped) {
    lines.push(`    <DT><A HREF="${escapeHtml(entry.url)}">${escapeHtml(entry.title || entry.url)}</A>`);
  }

  for (const group of groups) {
    const inGroup = entries.filter((entry) => entry.groupId === group.id);
    lines.push(`    <DT><H3>${escapeHtml(group.name)}</H3>`);
    lines.push('    <DL><p>');
    for (const entry of inGroup) {
      lines.push(`        <DT><A HREF="${escapeHtml(entry.url)}">${escapeHtml(entry.title || entry.url)}</A>`);
    }
    lines.push('    </DL><p>');
  }

  lines.push('</DL><p>', '');
  return lines.join('\n');
}
