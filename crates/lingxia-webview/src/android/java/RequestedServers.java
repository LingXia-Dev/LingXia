package com.lingxia.webview;

import android.net.Uri;
import java.util.LinkedHashSet;
import java.util.Set;

/**
 * The servers a page's requests went to, as scheme, host and port, and the address on its way.
 * The engine names a server that asks for a password by its host alone. Any thread.
 */
final class RequestedServers {
    private static final int MOST = 256;

    private final Set<String> servers = new LinkedHashSet<>();
    private String loading;

    /** A request leaves; that of a new page begins anew. */
    synchronized void request(String url, boolean mainFrame) {
        if (mainFrame) {
            servers.clear();
            loading = url;
        }
        String server = server(url);
        if (server != null && servers.size() < MOST) {
            servers.add(server);
        }
    }

    /** The load arrived, failed or was given up. */
    synchronized void loaded() {
        loading = null;
    }

    /** The address that loads in place of the page, or null. */
    synchronized String loading() {
        return loading;
    }

    synchronized String[] all() {
        return servers.toArray(new String[0]);
    }

    private static String server(String url) {
        Uri uri = Uri.parse(url);
        String scheme = uri.getScheme();
        String authority = uri.getEncodedAuthority();
        if (authority == null
                || !("http".equalsIgnoreCase(scheme) || "https".equalsIgnoreCase(scheme))) {
            return null;
        }
        return scheme + "://" + authority.substring(authority.lastIndexOf('@') + 1);
    }
}
