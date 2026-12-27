#if os(macOS)
import AppKit
import OSLog
import WebKit
import CLingXiaRustAPI

private func startBrowserTabDownloadBridge(
    _ tabId: String,
    _ url: String,
    _ userAgent: String,
    _ suggestedFilename: String,
    _ sourcePageUrl: String,
    _ cookie: String
) -> Bool {
    startBrowserTabDownload(
        tabId,
        url,
        userAgent,
        suggestedFilename,
        sourcePageUrl,
        cookie
    )
}

@objc(LingXiaBrowserContextMenuWebView)
final class BrowserContextMenuWebView: InputReportingWebView {
    private static let logger = Logger(subsystem: "LingXia", category: "BrowserContextMenu")

    struct DownloadCandidate: Decodable {
        let url: String
        let suggestedFilename: String?
        let kind: Kind

        enum Kind: String, Decodable {
            case image, media, link, pdf, file
        }

        var menuTitle: String {
            switch kind {
            case .image: L10n.string("lx_browser_download_image")
            case .media: L10n.string("lx_browser_download_media")
            case .link: L10n.string("lx_browser_download_linked_file")
            case .pdf: L10n.string("lx_browser_download_pdf")
            case .file: L10n.string("lx_browser_download_file")
            }
        }
    }

    private struct BrowserRequestContext {
        let userAgent: String
        let sourcePageURL: String
    }

    private var pendingDownloadCandidate: DownloadCandidate?

    /// Pull-to-refresh owns the scroll only while the page is at its top and a
    /// pull is under way; every other event goes to WebKit untouched. A browser
    /// surface never pulls.
    override func scrollWheel(with event: NSEvent) {
        if !isBrowserSurface,
           let controller = lxPullToRefreshController,
           controller.handleScrollWheel(event) {
            return
        }
        super.scrollWheel(with: event)
    }

    /// ⌘R refreshes an lxapp page that declared `pullToRefresh`, the
    /// same as its context-menu Refresh; elsewhere the key is left alone.
    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        if Self.isRefreshShortcut(event),
           !isBrowserSurface,
           ownsWindowKeyFocus,
           let controller = lxPullToRefreshController,
           controller.canRefresh {
            controller.startRefreshing()
            return true
        }
        if currentPath?.hasPrefix("/tabs/") == true, ownsWindowKeyFocus, let zoom = BrowserZoom(event) {
            // The page has the key first; WebKit sends it here again when it had no use for it.
            if !super.performKeyEquivalent(with: event) { BrowserTabZoom.apply(zoom, to: self) }
            return true
        }
        return super.performKeyEquivalent(with: event)
    }

    private static func isRefreshShortcut(_ event: NSEvent) -> Bool {
        event.type == .keyDown
            && event.modifierFlags.intersection(.deviceIndependentFlagsMask) == .command
            && event.charactersIgnoringModifiers?.lowercased() == "r"
    }

    /// Key equivalents walk every view in the key window, so only the page the
    /// user is in answers: the focused one, or any page when nothing has focus.
    private var ownsWindowKeyFocus: Bool {
        guard let window, window.isKeyWindow, !isHiddenOrHasHiddenAncestor else { return false }
        guard let focused = window.firstResponder as? NSView else { return true }
        return focused === self || focused.isDescendant(of: self)
    }

    override func rightMouseDown(with event: NSEvent) {
        guard offersDownloads else {
            super.rightMouseDown(with: event)
            return
        }
        resolveDownloadCandidate(for: event) { [weak self] candidate in
            guard let self else { return }
            guard let candidate else {
                self.showDefaultContextMenu(for: event)
                return
            }
            self.presentDownloadContextMenu(for: event, candidate: candidate)
        }
    }

    /// A browser tab's menu starts with a download. A sign-in, the one tab that keeps nothing,
    /// has none, and no address of it is looked up or logged.
    var offersDownloads: Bool {
        currentPath?.hasPrefix("/tabs/") == true && configuration.websiteDataStore.isPersistent
    }

    private func resolveDownloadCandidate(
        for event: NSEvent,
        completion: @escaping (DownloadCandidate?) -> Void
    ) {
        findDownloadCandidate(at: convert(event.locationInWindow, from: nil), completion: completion)
    }

    /// The link or the picture at `point` of this view, which counts from the top as the page does.
    func findDownloadCandidate(
        at point: NSPoint,
        completion: @escaping (DownloadCandidate?) -> Void
    ) {
        let js = """
        (function(viewX, viewY, zoom) {
          // The page counts in its own pixels, and a pinch shows a part of it.
          const shown = window.visualViewport;
          const x = viewX / zoom / shown.scale + shown.pageLeft - window.scrollX;
          const y = viewY / zoom / shown.scale + shown.pageTop - window.scrollY;
          const EXT_TO_MIME = {
            jpg: 'image/jpeg', jpeg: 'image/jpeg', png: 'image/png', gif: 'image/gif',
            webp: 'image/webp', svg: 'image/svg+xml', avif: 'image/avif', bmp: 'image/bmp',
            tiff: 'image/tiff', ico: 'image/x-icon', mp4: 'video/mp4', webm: 'video/webm',
            ogv: 'video/ogg', mov: 'video/quicktime', mp3: 'audio/mpeg', m4a: 'audio/mp4',
            ogg: 'audio/ogg', wav: 'audio/wav', pdf: 'application/pdf',
          };
          const MIME_TO_EXT = {
            'image/jpeg': 'jpg', 'image/png': 'png', 'image/gif': 'gif', 'image/webp': 'webp',
            'image/svg+xml': 'svg', 'image/avif': 'avif', 'image/bmp': 'bmp',
            'image/tiff': 'tiff', 'image/x-icon': 'ico', 'video/mp4': 'mp4',
            'video/webm': 'webm', 'video/ogg': 'ogv', 'video/quicktime': 'mov',
            'audio/mpeg': 'mp3', 'audio/mp4': 'm4a', 'audio/ogg': 'ogg',
            'audio/wav': 'wav', 'application/pdf': 'pdf',
          };
          const FORMAT_QUERY_KEYS = ['format', 'fmt', 'type', 'ext', 'fm', 'f', 'filetype', 'img_type'];
          function mimeFromUrl(url) {
            try {
              const parsed = new URL(url);
              for (const key of FORMAT_QUERY_KEYS) {
                const val = (parsed.searchParams.get(key) || '').toLowerCase();
                if (!val) continue;
                if (EXT_TO_MIME[val]) return EXT_TO_MIME[val];
                if (MIME_TO_EXT[val]) return val;
              }
              const ext = (parsed.pathname.split('/').pop() || '').split('.').pop().toLowerCase().split(/[?#]/)[0];
              if (ext && EXT_TO_MIME[ext]) return EXT_TO_MIME[ext];
            } catch (_) {}
            return null;
          }
          function mimeFromElement(node) {
            if (!node) return null;
            const typeAttr = node.getAttribute && node.getAttribute('type');
            if (typeAttr) {
              const lower = typeAttr.toLowerCase();
              if (MIME_TO_EXT[lower]) return lower;
            }
            return null;
          }
          function withExtension(filename, mime) {
            if (!filename || !mime) return filename;
            const expectedExt = MIME_TO_EXT[mime];
            if (!expectedExt) return filename;
            const dot = filename.lastIndexOf('.');
            if (dot >= 0) {
              const currentExt = filename.slice(dot + 1).toLowerCase();
              const normalised = currentExt === 'jpeg' ? 'jpg' : currentExt;
              if (normalised === expectedExt) return filename;
              return filename.slice(0, dot) + '.' + expectedExt;
            }
            return filename + '.' + expectedExt;
          }
          function normalizeUrl(raw) {
            if (typeof raw !== 'string') return null;
            const trimmed = raw.trim();
            if (!trimmed) return null;
            try {
              const resolved = new URL(trimmed, document.baseURI).href;
              return /^https?:\\/\\//i.test(resolved) ? resolved : null;
            } catch (_) {
              return null;
            }
          }
          function inferFilename(url, mime, fallback) {
            let base = null;
            try {
              const last = new URL(url).pathname.split('/').pop();
              if (last) base = decodeURIComponent(last).split(/[?#]/)[0] || null;
            } catch (_) {}
            const name = fallback || base || null;
            if (!name || !mime) return name;
            return withExtension(name, mime);
          }
          function backgroundImageUrl(node) {
            try {
              const style = window.getComputedStyle(node);
              const raw = style && typeof style.backgroundImage === 'string' ? style.backgroundImage : '';
              const match = /url\\((['"]?)(.*?)\\1\\)/i.exec(raw);
              return match ? normalizeUrl(match[2]) : null;
            } catch (_) {
              return null;
            }
          }
          function datasetUrl(node) {
            if (!node || !node.dataset) return null;
            for (const [key, value] of Object.entries(node.dataset)) {
              if (!value || typeof value !== 'string') continue;
              if (/(url|src|image|media|poster)/i.test(key)) {
                const normalized = normalizeUrl(value);
                if (normalized) return normalized;
              }
            }
            return null;
          }
          function parseJsonishUrl(raw) {
            if (typeof raw !== 'string' || !raw.trim()) return null;
            const normalizedDirect = normalizeUrl(raw);
            if (normalizedDirect) return normalizedDirect;
            const patterns = [
              /"(?:mediaurl|mediaUrl|murl|imgurl|imgUrl|sourceUrl|imageUrl)"\\s*:\\s*"([^"]+)"/i,
              /'(?:mediaurl|mediaUrl|murl|imgurl|imgUrl|sourceUrl|imageUrl)'\\s*:\\s*'([^']+)'/i
            ];
            for (const pattern of patterns) {
              const match = pattern.exec(raw);
              if (match) {
                const normalized = normalizeUrl(match[1]);
                if (normalized) return normalized;
              }
            }
            return null;
          }
          function attributeUrl(node, names) {
            for (const name of names) {
              const value = node.getAttribute && node.getAttribute(name);
              const normalized = normalizeUrl(value);
              if (normalized) return normalized;
              const jsonish = parseJsonishUrl(value);
              if (jsonish) return jsonish;
            }
            return null;
          }
          function candidate(url, kind, fallbackName, mimeOverride) {
            if (!url) return null;
            const mime = mimeOverride || mimeFromUrl(url) || null;
            return {
              url,
              suggestedFilename: inferFilename(url, mime, fallbackName || null),
              kind: /\\.pdf(?:$|[?#])/i.test(url) ? 'pdf' : kind
            };
          }
          function bingDetailMediaCandidate() {
            try {
              const pageUrl = new URL(window.location.href);
              if (!/bing\\.com$/i.test(pageUrl.hostname)) return null;
              if (!/\\/images\\/search/i.test(pageUrl.pathname)) return null;
              if (pageUrl.searchParams.get('view') !== 'detailV2' && pageUrl.searchParams.get('mode') !== 'overlay') {
                return null;
              }
              const mediaUrl = normalizeUrl(pageUrl.searchParams.get('mediaurl') || pageUrl.searchParams.get('imgurl'));
              return mediaUrl ? candidate(mediaUrl, 'image', null) : null;
            } catch (_) {
              return null;
            }
          }
          function extractCandidate(node) {
            if (!node || node.nodeType !== 1) return null;
            const tag = node.tagName;
            // The page's ground, and a document of its own that cannot be looked into.
            if (['HTML', 'BODY', 'IFRAME', 'FRAME'].includes(tag)) return null;
            if (tag === 'IMG') {
              const url = normalizeUrl(node.currentSrc || node.src || node.getAttribute('src') || node.getAttribute('data-src'));
              if (url) {
                const downloadName = node.getAttribute('download') || null;
                return candidate(url, 'image', downloadName);
              }
            }
            if (tag === 'VIDEO' || tag === 'AUDIO') {
              const mediaUrl = normalizeUrl(node.currentSrc || node.src || node.getAttribute('src'));
              if (mediaUrl) {
                return candidate(mediaUrl, 'media', null);
              }
              const posterUrl = normalizeUrl(node.getAttribute('poster'));
              if (posterUrl) {
                return candidate(posterUrl, 'image', null);
              }
            }
            if (tag === 'A') {
              const linkUrl = normalizeUrl(node.href || node.getAttribute('href'));
              if (linkUrl) {
                const downloadName = node.getAttribute('download') || null;
                return candidate(linkUrl, 'link', downloadName);
              }
            }
            if (tag === 'SOURCE') {
              const sourceUrl = normalizeUrl(node.src || node.getAttribute('src'));
              if (sourceUrl) {
                return candidate(sourceUrl, 'media', null, mimeFromElement(node));
              }
            }
            const attrUrl = attributeUrl(node, ['src', 'href', 'data-src', 'data-url', 'data-image-url', 'data-fullimage', 'data-media-url', 'poster']);
            if (attrUrl) {
              const inferredKind = /(jpg|jpeg|png|gif|webp|bmp|svg|avif)(?:$|[?#])/i.test(attrUrl) ? 'image' : 'file';
              return candidate(attrUrl, inferredKind, node.getAttribute && node.getAttribute('download'));
            }

            const bgUrl = backgroundImageUrl(node);
            if (bgUrl) {
              return candidate(bgUrl, 'image', null);
            }

            const dataUrl = datasetUrl(node);
            if (dataUrl) {
              const inferredKind = /(jpg|jpeg|png|gif|webp|bmp|svg|avif)(?:$|[?#])/i.test(dataUrl) ? 'image' : 'file';
              return candidate(dataUrl, inferredKind, null);
            }

            return null;
          }

          const stack = typeof document.elementsFromPoint === 'function'
            ? document.elementsFromPoint(x, y)
            : [document.elementFromPoint(x, y)].filter(Boolean);
          const visited = new Set();
          const bingDetailCandidate = bingDetailMediaCandidate();

          for (const originNode of stack) {
            let node = originNode;
            while (node && node.nodeType === 1) {
              if (!visited.has(node)) {
                visited.add(node);
                const found = extractCandidate(node);
                if (found) {
                  if (bingDetailCandidate) {
                    try {
                      const foundUrl = new URL(found.url);
                      if (/bing\\.com$/i.test(foundUrl.hostname) || /\\.svg(?:$|[?#])/i.test(found.url)) {
                        return JSON.stringify(bingDetailCandidate);
                      }
                    } catch (_) {}
                  }
                  return JSON.stringify(found);
                }
              }
              node = node.parentElement;
            }
          }

          if (bingDetailCandidate) {
            return JSON.stringify(bingDetailCandidate);
          }

          return null;
        })(\(point.x), \(point.y), \(pageZoom));
        """

        evaluateJavaScript(js) { result, error in
            guard error == nil else {
                Self.logger.error("Resolve download candidate JS failed path=\(self.currentPath ?? "-", privacy: .public)")
                completion(nil)
                return
            }

            let jsonString: String?
            if let string = result as? String {
                jsonString = string
            } else if result is NSNull || result == nil {
                jsonString = nil
            } else {
                jsonString = nil
            }

            guard let jsonString,
                  let data = jsonString.data(using: .utf8),
                  let candidate = try? JSONDecoder().decode(DownloadCandidate.self, from: data),
                  candidate.url.hasPrefix("http://") || candidate.url.hasPrefix("https://") else {
                Self.logger.debug("No custom download candidate for path=\(self.currentPath ?? "-", privacy: .public)")
                completion(nil)
                return
            }

            Self.logger.info("Resolved download candidate path=\(self.currentPath ?? "-", privacy: .public) kind=\(candidate.kind.rawValue, privacy: .public) url=\(LXLog.loggableURL(candidate.url), privacy: .public)")
            completion(candidate)
        }
    }

    private func showDefaultContextMenu(for event: NSEvent) {
        super.rightMouseDown(with: event)
    }

    private func presentDownloadContextMenu(for event: NSEvent, candidate: DownloadCandidate) {
        pendingDownloadCandidate = candidate
        Self.logger.info("Presenting custom browser download menu path=\(self.currentPath ?? "-", privacy: .public) kind=\(candidate.kind.rawValue, privacy: .public) url=\(LXLog.loggableURL(candidate.url), privacy: .public)")

        let menu = super.menu(for: event) ?? NSMenu()
        let item = NSMenuItem(
            title: candidate.menuTitle,
            action: #selector(handleDownloadResource(_:)),
            keyEquivalent: ""
        )
        item.target = self

        if menu.items.isEmpty {
            menu.addItem(item)
        } else {
            menu.insertItem(item, at: 0)
            menu.insertItem(NSMenuItem.separator(), at: 1)
        }

        NSMenu.popUpContextMenu(menu, with: event, for: self)
    }

    @objc private func handleDownloadResource(_ sender: Any?) {
        _ = sender
        guard let candidate = pendingDownloadCandidate,
              let currentPath,
              let tabId = currentPath.split(separator: "/").last.map(String.init),
              !tabId.isEmpty else {
            pendingDownloadCandidate = nil
            return
        }

        pendingDownloadCandidate = nil
        fetchBrowserRequestContext(for: candidate.url) { [weak self] context in
            guard self != nil else { return }
            let started = startBrowserTabDownloadBridge(
                tabId,
                candidate.url,
                context.userAgent,
                candidate.suggestedFilename ?? "",
                context.sourcePageURL,
                ""
            )
            if started {
                Self.logger.info("Browser download bridge accepted tab=\(tabId, privacy: .public) url=\(LXLog.loggableURL(candidate.url), privacy: .public)")
            } else {
                Self.logger.error("Browser download bridge rejected tab=\(tabId, privacy: .public) url=\(LXLog.loggableURL(candidate.url), privacy: .public)")
            }
        }
    }

    private func fetchBrowserRequestContext(
        for targetURLString: String,
        completion: @escaping (BrowserRequestContext) -> Void
    ) {
        let sourcePageURL = url?.absoluteString ?? ""
        let initialUserAgent = customUserAgent?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        let _ = targetURLString

        resolveUserAgent(fallback: initialUserAgent) { userAgent in
            completion(
                BrowserRequestContext(
                    userAgent: userAgent,
                    sourcePageURL: sourcePageURL
                )
            )
        }
    }

    private func resolveUserAgent(
        fallback: String,
        completion: @escaping (String) -> Void
    ) {
        if !fallback.isEmpty {
            completion(fallback)
            return
        }

        evaluateJavaScript("navigator.userAgent") { result, _ in
            if let userAgent = result as? String {
                completion(userAgent)
            } else {
                completion("")
            }
        }
    }

    // MARK: - lxapp page context menu

    /// Browser surfaces keep the full menu and always get a Reload entry: tab
    /// pages (`/tabs/...`), and the built-in browser app even when its page path
    /// isn't `/tabs/` (a docked/aside browser, or a file:// page).
    private var isBrowserSurface: Bool {
        guard let path = currentPath else { return true }
        if path.hasPrefix("/tabs/") { return true }
        return appId == getBuiltinBrowserAppId().toString()
    }

    /// WebKit's default context menu offers Reload/Back/Forward. In lxapp mode a full webview
    /// reload re-fetches the page bundle and drops runtime state, so it is wrong. Strip those
    /// navigation items and, only when the page opted into pull-down refresh, surface a "refresh"
    /// entry that routes through the pull-down refresh pipeline (firing onPullDownRefresh) instead.
    /// Text items such as Copy / Look Up are left intact.
    override func willOpenMenu(_ menu: NSMenu, with event: NSEvent) {
        if isBrowserSurface {
            super.willOpenMenu(menu, with: event)
            ensureReloadItem(in: menu)
            return
        }
        guard let path = currentPath else {
            super.willOpenMenu(menu, with: event)
            return
        }

        keepOnlyEditingItems(in: menu)
        localizeEditingTitles(in: menu)
        tidySeparators(in: menu)

        if let appId, !appId.isEmpty, isPullDownRefreshEnabled(appId, path) {
            let title = L10n.string("lx_menu_refresh")
            let item = NSMenuItem(
                title: title,
                action: #selector(handleLxAppPullDownRefresh(_:)),
                keyEquivalent: "r"
            )
            item.keyEquivalentModifierMask = [.command]
            item.target = self
            menu.insertItem(item, at: 0)
            if menu.items.count > 1 {
                menu.insertItem(NSMenuItem.separator(), at: 1)
            }
            Self.logger.info("lxapp context menu refresh offered path=\(path, privacy: .public)")
        }

        super.willOpenMenu(menu, with: event)
    }

    /// WKWebView only offers Reload on an empty-page right-click; a file:// page
    /// that fills the view never produces one, so guarantee a Reload entry.
    private func ensureReloadItem(in menu: NSMenu) {
        if menu.items.contains(where: { $0.action == Selector(("reload:")) }) { return }
        let item = NSMenuItem(
            title: L10n.string("lx_menu_refresh"),
            action: #selector(reloadFromMenu(_:)),
            keyEquivalent: ""
        )
        item.target = self
        menu.insertItem(item, at: 0)
        if menu.items.count > 1 {
            menu.insertItem(NSMenuItem.separator(), at: 1)
        }
    }

    @objc private func reloadFromMenu(_ sender: Any?) {
        _ = sender
        reload()
    }

    @objc private func handleLxAppPullDownRefresh(_ sender: Any?) {
        _ = sender
        lxPullToRefreshController?.startRefreshing()
    }

    /// AppKit appends a "Services" submenu to context menus after `willOpenMenu`, based on the
    /// selection's valid service requestors. Neither lxapp pages nor browser tabs want it, so
    /// decline to act as a service requestor for both.
    override func validRequestor(
        forSendType sendType: NSPasteboard.PasteboardType?,
        returnType: NSPasteboard.PasteboardType?
    ) -> Any? {
        return nil
    }

    /// lxapp pages are not a browser, so WebKit's default menu (Look Up, Translate, Search Web,
    /// Share, Speech, Services, Inspect Element, navigation…) is inappropriate. Keep only Copy and
    /// the standard editing commands; everything else is removed.
    private static let allowedEditingActions: Set<Selector> = [
        Selector(("copy:")),
        Selector(("cut:")),
        Selector(("paste:")),
        Selector(("selectAll:")),
        Selector(("delete:")),
    ]
    private static let allowedItemIdentifierSuffixes = ["Copy", "Cut", "Paste", "SelectAll"]

    private func keepOnlyEditingItems(in menu: NSMenu) {
        for item in menu.items where !item.isSeparatorItem {
            if let action = item.action, Self.allowedEditingActions.contains(action) {
                continue
            }
            if let identifier = item.identifier?.rawValue,
               Self.allowedItemIdentifierSuffixes.contains(where: { identifier.hasSuffix($0) }) {
                continue
            }
            menu.removeItem(item)
        }
    }

    /// Relabel the surviving editing items with our own localized titles so the trimmed menu
    /// follows the SDK i18n bundle rather than WebKit's built-in (OS-locale) strings.
    private func localizeEditingTitles(in menu: NSMenu) {
        for item in menu.items where !item.isSeparatorItem {
            guard let key = Self.editingTitleKey(for: item) else { continue }
            item.title = L10n.string(key)
        }
    }

    private static func editingTitleKey(for item: NSMenuItem) -> String? {
        let identifier = item.identifier?.rawValue ?? ""
        if item.action == Selector(("copy:")) || identifier.hasSuffix("Copy") { return "lx_menu_copy" }
        if item.action == Selector(("cut:")) || identifier.hasSuffix("Cut") { return "lx_menu_cut" }
        if item.action == Selector(("paste:")) || identifier.hasSuffix("Paste") { return "lx_menu_paste" }
        if item.action == Selector(("selectAll:")) || identifier.hasSuffix("SelectAll") {
            return "lx_menu_select_all"
        }
        return nil
    }

    /// Drop leading/trailing separators and collapse consecutive ones left behind after removal.
    private func tidySeparators(in menu: NSMenu) {
        while let first = menu.items.first, first.isSeparatorItem {
            menu.removeItem(first)
        }
        while let last = menu.items.last, last.isSeparatorItem {
            menu.removeItem(last)
        }
        var previousWasSeparator = false
        for item in menu.items {
            if item.isSeparatorItem {
                if previousWasSeparator { menu.removeItem(item) }
                previousWasSeparator = true
            } else {
                previousWasSeparator = false
            }
        }
    }
}
#endif
