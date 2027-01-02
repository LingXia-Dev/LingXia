package com.lingxia.webview;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNotEquals;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertSame;
import static org.junit.Assert.assertTrue;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import org.junit.Test;

public final class KeyedMailboxTest {
    private static final String PAGE = "https://embed-7.lx-local.invalid/doc#part";
    private static final String TAG_END = "</script>";

    private final KeyedMailbox mailbox = new KeyedMailbox("box", "INSTALL;\n");

    private String key(String url) {
        Matcher key = Pattern.compile("postMessages\\('([^']+)'").matcher(mailbox.script(url));
        assertTrue(key.find());
        return key.group(1);
    }

    private byte[] served(byte[] document, String encoding) throws IOException {
        KeyedMailbox.Served served =
                mailbox.withScript(PAGE, encoding, new ByteArrayInputStream(document));
        assertEquals(document.length + served.added, served.body.available());
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        for (int next; (next = served.body.read()) >= 0; ) {
            out.write(next);
        }
        assertEquals("the length told", document.length + served.added, out.size());
        return out.toByteArray();
    }

    private String served(String document) throws IOException {
        return new String(
                served(document.getBytes(StandardCharsets.UTF_8), "UTF-8"), StandardCharsets.UTF_8);
    }

    private void isLeftAlone(byte[] document, String encoding) throws IOException {
        assertArrayEquals(document, served(document, encoding));
    }

    @Test
    public void aMessageIsFromTheOriginWhoseDocumentWasToldItsKey() {
        String local = key(PAGE);
        String site = key("https://Site.example:443/a");
        assertNotEquals(local, site);
        assertEquals("https://embed-7.lx-local.invalid", mailbox.originOf(local));
        assertEquals("https://site.example", mailbox.originOf(site));
        assertEquals("a second look at a document keeps its key", local, key(PAGE));
    }

    @Test
    public void aFrameThatWasToldNoKeyIsNotHeard() {
        key(PAGE);
        assertNull(mailbox.originOf(null));
        assertNull(mailbox.originOf(""));
        assertNull(mailbox.originOf("https://embed-7.lx-local.invalid"));
    }

    @Test
    public void theScriptIsForADocumentOfItsOriginOnly() {
        assertTrue(mailbox.script("https://site.example:8443/a?b#c").contains("!== 'https://site.example:8443'"));
        for (String url : new String[] {null, "", "about:blank", "data:text/html,x", "file:///a", "https://a'b/"}) {
            assertNull(url, mailbox.script(url));
        }
    }

    @Test
    public void aKeyOpensNothingButThePagesMessages() {
        assertEquals(
                Arrays.asList("0{}", "1[1]", "0"),
                KeyedMailbox.heard(new String[] {"0{}", "f1", null, "1[1]", "f0", "", "x", " 1", "0"}));
        assertEquals(new ArrayList<String>(), KeyedMailbox.heard(null));
    }

    @Test
    public void ofAFloodTheNewestStayAndTheyOverrunTheView() {
        String[] flood = new String[100_000];
        for (int i = 0; i < flood.length; i++) {
            flood[i] = "1" + i;
        }
        assertEquals(
                Arrays.asList(flood).subList(flood.length - KeyedMailbox.MAX_BURST, flood.length),
                KeyedMailbox.heard(flood));
        flood[flood.length - 1] = "0last";
        List<String> heard = KeyedMailbox.heard(flood);
        assertEquals(KeyedMailbox.MAX_BURST, heard.size());
        assertEquals("0last", heard.get(heard.size() - 1));
    }

    @Test
    public void aBurstTheViewReportsAsOverrunReachesItWhole() {
        String[] burst = new String[400];
        Arrays.fill(burst, "1{}");
        assertEquals(Arrays.asList(burst), KeyedMailbox.heard(burst));
    }

    @Test
    public void aQueuedMessageIsNotLostToTheUnqueuedOnesAfterIt() {
        String[] drag = new String[1000];
        Arrays.fill(drag, "0move");
        drag[3] = "1start";
        drag[999] = "0end";
        assertEquals(Arrays.asList("0move", "1start", "0end"), KeyedMailbox.heard(drag));
    }

    @Test
    public void aSandboxedDocumentWithoutItsOriginIsNotTreatedAsItsSite() {
        String script = mailbox.script(PAGE);
        int asked = script.indexOf("if (window.origin === 'null') return;");
        assertTrue(asked > script.indexOf("if (location.protocol"));
        assertTrue(asked < script.indexOf(key(PAGE)));
        assertTrue(asked < script.indexOf("INSTALL"));
    }

    @Test
    public void whatAPagePostsAtOnceGoesAsOneCall() {
        String script = mailbox.script(PAGE);
        assertTrue(script.contains("if (wires.push(wire) === 1) Promise.resolve().then(flush);"));
        assertEquals(script.indexOf("b.post"), script.lastIndexOf("b.post"));
    }

    @Test
    public void noCodeOfAnotherOriginsDocumentRunsWhereTheKeyIs() {
        String script = mailbox.script(PAGE);
        int asked = script.indexOf("if (location.protocol");
        assertTrue(script.startsWith("(function(){\n  'use strict';\n  if (location.protocol"));
        assertTrue(asked < script.indexOf("window."));
    }

    @Test
    public void aServedDocumentRunsTheScriptFirstAndStaysInStandardsMode() throws IOException {
        String license = "<!--" + repeat(3000) + "-->";
        for (String doctype : new String[] {
            "<!doctype html>", "\ufeff\n<!-- note -->\n<!DOCTYPE html>", license + "<!doctype html>"
        }) {
            String rest = "<script>first()</script>\u9875" + repeat(5000);
            String served = served(doctype + rest);
            assertTrue(served.startsWith(doctype + "<script>"));
            assertTrue(served.endsWith(TAG_END + rest));
            assertTrue(served.indexOf("INSTALL") < served.indexOf("first()"));
        }
    }

    @Test
    public void theScriptGoesIntoTheHeadThePageWrites() throws IOException {
        String body = "<meta charset=\"utf-8\"><p>a";
        for (String ahead : new String[] {
            "<!doctype html><html lang=\"en\"><head data-theme='a>b'>",
            "<!doctype html>\n<!-- a -->\n<HTML\nlang=en>\n<!-- b --><HEAD>",
            "<!doctype html><html data-a=it's data-b = \"/>\" hidden/><head/>",
            "<!doctype html><html =\"><head>",
            "<!doctype html><head id=x>",
            "<html lang=en><head>",
            // Without a head of its own, at the start of the one the browser makes.
            "<!doctype html><html lang=\"en\">",
            "<html class=\"a\">",
        }) {
            String served = served(ahead + body);
            assertTrue(ahead, served.startsWith(ahead + "<script>"));
            assertTrue(ahead, served.endsWith(TAG_END + body));
        }
        String header = "<!doctype html><header>a</header>";
        assertTrue(served(header).startsWith("<!doctype html><script>"));
    }

    @Test
    public void aServedDocumentWithoutADoctypeIsGivenNone() throws IOException {
        for (String page : new String[] {"<p>a", "<!-- a --><p>a", "text"}) {
            assertTrue(served(page).startsWith("<script>"));
            assertTrue(served(page).endsWith(TAG_END + page));
        }
    }

    @Test
    public void aDocumentWhoseDoctypeIsNotSeenIsLeftAlone() throws IOException {
        for (String page : new String[] {
            "<!--" + repeat(5000) + "--><!doctype html><p>a",
            repeatOf(" ", 5000) + "<!doctype html><p>a",
            "<!-- a --!><!doctype html><!-- b --><p>a",
            "<!--><!doctype html><!-- b --><p>a",
            "<?xml version=\"1.0\"?><!doctype html><p>a",
            "<!doctype html" + repeat(5000) + "><p>a",
            "<!doctype html><html lang=\"" + repeat(5000) + "\"><head>",
            "<!doctype html><html><!--" + repeat(5000) + "--><head>",
            "<!doctype html><html>" + repeatOf(" ", 4096 - 21 - 3) + "<head>",
            "",
        }) {
            isLeftAlone(page.getBytes(StandardCharsets.UTF_8), "UTF-8");
        }
    }

    @Test
    public void aDocumentThatIsNotAsciiCompatibleIsLeftAlone() throws IOException {
        String page = "<!doctype html><p>a";
        // The host names UTF-8 where a file says nothing; a byte order mark overrules it.
        isLeftAlone(("\ufeff" + page).getBytes(StandardCharsets.UTF_16LE), "UTF-8");
        isLeftAlone(("\ufeff" + page).getBytes(StandardCharsets.UTF_16BE), "UTF-8");
        isLeftAlone(page.getBytes(StandardCharsets.UTF_16LE), "UTF-16LE");
        isLeftAlone(page.getBytes(StandardCharsets.UTF_16LE), "UTF-8");
        isLeftAlone(page.getBytes(StandardCharsets.UTF_8), "no-such-encoding");
        isLeftAlone(page.getBytes(StandardCharsets.UTF_8), null);
    }

    @Test
    public void theLengthHeaderCountsTheScript() {
        Map<String, String> headers = new HashMap<>();
        headers.put("content-length", "100");
        headers.put("cache-control", "no-store");
        Map<String, String> longer = KeyedMailbox.lengthened(headers, 20);
        assertEquals("120", longer.get("content-length"));
        assertEquals("no-store", longer.get("cache-control"));
        assertSame(headers, KeyedMailbox.lengthened(headers, 0));
    }

    private static String repeat(int count) {
        return repeatOf("x", count);
    }

    private static String repeatOf(String value, int count) {
        StringBuilder out = new StringBuilder(count);
        for (int i = 0; i < count; i++) {
            out.append(value);
        }
        return out.toString();
    }
}
