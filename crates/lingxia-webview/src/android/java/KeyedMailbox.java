package com.lingxia.webview;

import java.io.ByteArrayInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.SequenceInputStream;
import java.net.MalformedURLException;
import java.net.URL;
import java.nio.charset.Charset;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.LinkedHashMap;
import java.util.LinkedList;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.UUID;

/**
 * The embed mailbox of a WebView without message listeners or document-start scripts. Its Java
 * object is in every frame and does not learn who calls, so a message counts only with the key of
 * its origin, which is told to a main-frame document of that origin and to no other.
 *
 * <p>A document can take its own key out of the script, so a key opens no more than {@link #heard}
 * lets through. What remains: a network document sandboxed without its origin that sets
 * {@code window.origin} before the script comes still speaks as its site.
 */
final class KeyedMailbox {
    private static final int MAX_ORIGINS = 64;
    private static final int HEAD_BYTES = 4096;
    /**
     * Bounds a flood only. Far over the 64 the View queues: it takes some away while the rest
     * arrive, and has to overrun to report the loss.
     */
    static final int MAX_BURST = 1024;

    private final String objectName;
    private final String install;
    private final Map<String, String> keys =
            new LinkedHashMap<String, String>(16, 0.75f, true) {
                @Override
                protected boolean removeEldestEntry(Map.Entry<String, String> eldest) {
                    return size() > MAX_ORIGINS;
                }
            };

    /** {@code install} makes the page's API from a {@code sendWire} function in its scope. */
    KeyedMailbox(String objectName, String install) {
        this.objectName = objectName;
        this.install = install;
    }

    /** The origin whose document sent {@code key}; null when nobody was told it. */
    synchronized String originOf(String key) {
        for (Map.Entry<String, String> entry : keys.entrySet()) {
            if (entry.getValue().equals(key)) {
                String origin = entry.getKey();
                keys.get(origin);
                return origin;
            }
        }
        return null;
    }

    /**
     * What counts of the wires a page posted at once: its messages, and nothing its box would do
     * for the host. A message that is not queued gives way to the next such one, and of more than
     * {@link #MAX_BURST} the newest stay, as the View has it.
     */
    static List<String> heard(String[] wires) {
        LinkedList<String> messages = new LinkedList<>();
        for (int i = wires != null ? wires.length - 1 : -1; i >= 0 && messages.size() < MAX_BURST; i--) {
            String wire = wires[i];
            boolean replaced = wire != null && wire.startsWith("0")
                    && !messages.isEmpty() && messages.getFirst().startsWith("0");
            if (wire != null && !replaced && (wire.startsWith("0") || wire.startsWith("1"))) {
                messages.addFirst(wire);
            }
        }
        return messages;
    }

    /**
     * The script for the main frame showing {@code url}; null where the mailbox is not offered. It
     * may find another document there, as one that is leaving, and then does nothing.
     */
    String script(String url) {
        String origin = origin(url);
        if (origin == null) {
            return null;
        }
        // The origin is asked first, and through nothing a page can replace: a document of another
        // origin that ran any code in here could read the key out of its caller.
        return "(function(){\n"
                + "  'use strict';\n"
                + "  if (location.protocol + '//' + location.host !== '" + origin + "') return;\n"
                + "  if (window.origin === 'null') return;\n"
                + "  var b = window." + objectName + ";\n"
                + "  if (window !== window.top || !b) return;\n"
                // A call into Java waits for its return: what a page posts at once goes as one call,
                // so that a burst arrives as the burst it is.
                + "  var wires = [];\n"
                + "  var flush = function() {\n"
                + "    var all = wires;\n"
                + "    wires = [];\n"
                + "    b.postMessages('" + keyFor(origin) + "', all);\n"
                + "  };\n"
                + "  var sendWire = function(wire) {\n"
                + "    if (wires.push(wire) === 1) Promise.resolve().then(flush);\n"
                + "  };\n"
                + install
                + "})();\n";
    }

    /** A document to serve, and how many bytes longer than the original it is. */
    static final class Served {
        final InputStream body;
        final int added;

        Served(InputStream body, int added) {
            this.body = body;
            this.added = added;
        }
    }

    /**
     * {@code document} with the script ahead of its own, for a page the host serves itself. It
     * stays as it is where the script could change how the rest is read.
     */
    Served withScript(String url, String encoding, InputStream document) throws IOException {
        String script = script(url);
        if (script == null) {
            return new Served(document, 0);
        }
        byte[] head = new byte[HEAD_BYTES];
        int length = 0;
        for (int read; length < head.length
                && (read = document.read(head, length, head.length - length)) > 0; ) {
            length += read;
        }
        int at = keepsAscii(encoding) ? placeForScript(head, length) : -1;
        if (at < 0) {
            return new Served(new Joined(new ByteArrayInputStream(head, 0, length), document), 0);
        }
        byte[] tag = ("<script>" + script + "document.currentScript.remove();</script>")
                .getBytes(StandardCharsets.US_ASCII);
        byte[] start = new byte[length + tag.length];
        System.arraycopy(head, 0, start, 0, at);
        System.arraycopy(tag, 0, start, at, tag.length);
        System.arraycopy(head, at, start, at + tag.length, length - at);
        return new Served(new Joined(new ByteArrayInputStream(start), document), tag.length);
    }

    /** Counts both parts as available, from which the engine takes the size of a body. */
    private static final class Joined extends SequenceInputStream {
        private final InputStream start;
        private final InputStream rest;

        Joined(InputStream start, InputStream rest) {
            super(start, rest);
            this.start = start;
            this.rest = rest;
        }

        @Override
        public int available() throws IOException {
            int ahead = start.available();
            return ahead > 0 ? ahead + rest.available() : super.available();
        }
    }

    /** {@code headers} of a body that is {@code added} bytes longer than they say. */
    static Map<String, String> lengthened(Map<String, String> headers, int added) {
        if (added == 0 || headers == null) {
            return headers;
        }
        Map<String, String> out = new LinkedHashMap<>();
        for (Map.Entry<String, String> header : headers.entrySet()) {
            String value = header.getValue();
            if ("content-length".equalsIgnoreCase(header.getKey())) {
                try {
                    value = String.valueOf(Long.parseLong(value.trim()) + added);
                } catch (NumberFormatException e) {
                    continue;
                }
            }
            out.put(header.getKey(), value);
        }
        return out;
    }

    private static boolean keepsAscii(String encoding) {
        try {
            return encoding != null
                    && Arrays.equals(
                            "<script>".getBytes(Charset.forName(encoding)),
                            "<script>".getBytes(StandardCharsets.US_ASCII));
        } catch (IllegalArgumentException e) {
            return false;
        }
    }

    /**
     * In the page's own head, before all else there: a script further up would open a head of its
     * own, and the attributes the page writes on its html and head would be lost. Never ahead of
     * the doctype, which would put the page in quirks mode. -1 when {@code head} does not tell, or
     * is in UTF-16.
     */
    static int placeForScript(byte[] head, int length) {
        String text = new String(head, 0, length, StandardCharsets.ISO_8859_1);
        if (text.startsWith("\u00fe\u00ff") || text.startsWith("\u00ff\u00fe")) {
            return -1;
        }
        boolean cut = length == head.length;
        int place = text.startsWith("\u00ef\u00bb\u00bf") ? 3 : 0;
        int at = pastComments(text, place);
        if (at < 0) {
            return -1;
        }
        if (text.regionMatches(true, at, "<!doctype", 0, 9)) {
            place = text.indexOf('>', at) + 1;
            at = place > 0 ? pastComments(text, place) : -1;
        } else if (at + 1 >= length || text.charAt(at) == 0 || text.charAt(at + 1) == 0
                || text.startsWith("<!", at) || text.startsWith("<?", at)) {
            return -1;
        }
        for (String name : new String[] {"<html", "<head"}) {
            if (at < 0 || (cut && length - at <= name.length())) {
                return -1;
            }
            if (isTag(text, at, name)) {
                place = pastTag(text, at + name.length());
                at = place > 0 ? pastComments(text, place) : -1;
                if (place < 0 || "<head".equals(name)) {
                    return place;
                }
            }
        }
        return place;
    }

    private static boolean isSpace(char c) {
        return " \t\n\f\r".indexOf(c) >= 0;
    }

    private static boolean isTag(String text, int at, String name) {
        int end = at + name.length();
        return text.regionMatches(true, at, name, 0, name.length())
                && end < text.length()
                && (isSpace(text.charAt(end)) || text.charAt(end) == '>' || text.charAt(end) == '/');
    }

    /** The first character from {@code at} on in neither space nor a comment; -1 when unsure. */
    private static int pastComments(String text, int at) {
        while (true) {
            while (at < text.length() && isSpace(text.charAt(at))) {
                at++;
            }
            if (!text.startsWith("<!--", at)) {
                return at;
            }
            int end = text.indexOf("-->", at + 4);
            // Forms a browser ends elsewhere than at the first "-->".
            int early = text.indexOf("--!>", at + 4);
            if (end < 0 || (early >= 0 && early < end)
                    || text.startsWith(">", at + 4) || text.startsWith("->", at + 4)) {
                return -1;
            }
            at = end + 3;
        }
    }

    /** Behind the tag whose attributes begin at {@code at}; -1 when it does not end. */
    private static int pastTag(String text, int at) {
        // Only a value is quoted: a quote in a name or in the middle of a value is a character.
        boolean named = false;
        while (at < text.length()) {
            char c = text.charAt(at++);
            if (c == '>') {
                return at;
            }
            if (c != '=' || !named) {
                named = c != '/' && (named || !isSpace(c));
                continue;
            }
            while (at < text.length() && isSpace(text.charAt(at))) {
                at++;
            }
            char quote = at < text.length() ? text.charAt(at) : 0;
            if (quote == '"' || quote == '\'') {
                at = text.indexOf(quote, at + 1) + 1;
                if (at == 0) {
                    return -1;
                }
            } else {
                while (at < text.length() && !isSpace(text.charAt(at)) && text.charAt(at) != '>') {
                    at++;
                }
            }
            named = false;
        }
        return -1;
    }

    private synchronized String keyFor(String origin) {
        String key = keys.get(origin);
        if (key == null) {
            key = UUID.randomUUID().toString();
            keys.put(origin, key);
        }
        return key;
    }

    /** As {@code location} spells it: lower case, and a port only where it is not the usual one. */
    static String origin(String url) {
        try {
            URL parsed = new URL(url);
            String scheme = parsed.getProtocol().toLowerCase(Locale.ROOT);
            String host = parsed.getHost().toLowerCase(Locale.ROOT);
            if (!("https".equals(scheme) || "http".equals(scheme)) || !host.matches("[a-z0-9._:\\[\\]-]+")) {
                return null;
            }
            int port = parsed.getPort();
            return scheme + "://" + host
                    + (port < 0 || port == parsed.getDefaultPort() ? "" : ":" + port);
        } catch (MalformedURLException e) {
            return null;
        }
    }
}
